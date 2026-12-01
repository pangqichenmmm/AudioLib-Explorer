# tools/release-linux-amd64.ps1
# Select the persistent x86_64 Linux lane and delegate to the native release plan.
#Requires -Version 7.3
[CmdletBinding()]
param(
    [ValidateSet('Plan','Register','Run')][string]$Action = 'Plan',
    [ValidatePattern('^v\d+\.\d+\.\d+(?:-(?:beta|rc)\.(?:0|[1-9]\d*))?$')][string]$Tag,
    [Parameter(Mandatory)][string]$CacheRoot,
    [Parameter(Mandatory)][string]$ExpectedHostName,
    [ValidateRange('Positive')][double]$BuildCacheLimitGiB = 8,
    [string]$BaselineReceipt,
    [string]$ChecksFile
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
Set-StrictMode -Version Latest

if ((& uname -s) -cne 'Linux' -or (& uname -m) -cne 'x86_64') {
    throw 'Use the Linux AMD64 host or its Linux/AMD64 builder container.'
}
if ([Environment]::MachineName -cne $ExpectedHostName) {
    throw 'Use the fixed Linux AMD64 host name registered for this cache.'
}
if (!$Tag -and $Action -ne 'Register') { throw 'Supply the release -Tag for Plan or Run.' }
if (![double]::IsFinite($BuildCacheLimitGiB) -or $BuildCacheLimitGiB -gt 100000) {
    throw 'BuildCacheLimitGiB must be finite and no greater than 100000.'
}

. (Join-Path $PSScriptRoot 'build-cache.ps1')
. (Join-Path $PSScriptRoot 'server-release-flags.ps1')
. (Join-Path $PSScriptRoot 'release-cargo-compiler.ps1')
$root = Get-AudioLibCanonicalPath (Split-Path -Parent $PSScriptRoot)
if (![IO.Path]::IsPathFullyQualified($CacheRoot)) { throw 'CacheRoot must be an absolute mounted directory.' }
$cache = Get-AudioLibCanonicalPath $CacheRoot
Assert-AudioLibUnlinkedPath $cache
if (!(Test-Path -LiteralPath $cache -PathType Container) -or $cache -eq [IO.Path]::GetPathRoot($cache)) {
    throw 'Mount the dedicated persistent Linux AMD64 cache directory first.'
}
$separator = [IO.Path]::DirectorySeparatorChar
$protected = @($root, $env:CARGO_HOME, $env:RUSTUP_HOME, $env:AUDIOLIB_DATA_DIR, $env:AUDIOLIB_BETA_DATA_DIR)
$userProfile = [Environment]::GetFolderPath('UserProfile')
if ($userProfile) {
    $protected += @((Join-Path $userProfile '.cargo'), (Join-Path $userProfile '.rustup'))
}
foreach ($path in $protected) {
    if (!$path) { continue }
    $canonical = Get-AudioLibCanonicalPath $path
    if ($cache -ceq $canonical -or $cache.StartsWith($canonical + $separator,[StringComparison]::Ordinal) -or
        $canonical.StartsWith($cache + $separator,[StringComparison]::Ordinal)) {
        throw 'CacheRoot must be separate from the checkout, toolchain, Cargo registry and application data.'
    }
}
$target = Join-Path $cache 'target-linux-amd64'
$ownerPath = Join-Path $target '.audiolib-build-owner.json'
Assert-AudioLibUnlinkedPath $ownerPath
if ((Test-Path -LiteralPath $target) -and !(Test-Path -LiteralPath $target -PathType Container)) {
    throw 'Linux AMD64 target must be a directory.'
}
$checkout = & git -C $root rev-parse --show-toplevel
if ($LASTEXITCODE -ne 0 -or (Get-AudioLibCanonicalPath $checkout) -cne $root) {
    throw 'Use the fixed AudioLib release checkout as the source.'
}
$triple = 'x86_64-unknown-linux-gnu'
if ($Action -ne 'Register') {
    if ($env:CARGO_HOME -cne '/cache/audiolib-cargo') {
        throw 'Linux AMD64 CARGO_HOME must be the persistent registry mount /cache/audiolib-cargo.'
    }
    Push-Location -LiteralPath $root
    try {
        Assert-AudioLibCargoCompilerPolicy
        $rustcPaths = @(& rustup which rustc)
        if ($LASTEXITCODE -ne 0 -or $rustcPaths.Count -ne 1 -or
            ![IO.Path]::IsPathFullyQualified($rustcPaths[0]) -or !(Test-Path -LiteralPath $rustcPaths[0] -PathType Leaf)) {
            throw 'Could not resolve the pinned Rust compiler with rustup in the release checkout.'
        }
        $rustcPath = $rustcPaths[0]
        $compiler = & $rustcPath -vV
        if ($LASTEXITCODE -ne 0 -or $compiler -cnotcontains "host: $triple") {
            throw "Select the pinned native $triple Rust toolchain before using this lane."
        }
        $cargoVersion = @(& cargo --version)
        if ($LASTEXITCODE -ne 0 -or $cargoVersion.Count -ne 1 -or $cargoVersion[0] -cnotmatch '^cargo \d+\.\d+\.\d+ ') {
            throw 'Could not determine the pinned Cargo version.'
        }
    } finally { Pop-Location }
}

$stageLockPath = Join-Path $cache '.audiolib-linux-amd64-stage.lock'
$lease = $null
$owner = $null
$savedTarget = $env:CARGO_TARGET_DIR
$savedBuildTarget = $env:CARGO_BUILD_TARGET
$savedBuildInputsKey = $env:AUDIOLIB_RELEASE_AMD64_BUILD_INPUTS_SHA256
$savedCargoVerbose = $env:CARGO_TERM_VERBOSE
try {
    if ($Action -ne 'Plan') {
        # Different container work volumes can have the same checkout path but
        # different Git lock files. Hold this shared-volume lock through cleanup.
        $lockPath = Join-Path $cache '.audiolib-linux-amd64-release.lock'
        Assert-AudioLibUnlinkedPath $lockPath
        try {
            $lease = [IO.File]::Open($lockPath,[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
        } catch [IO.IOException] {
            throw 'The Linux AMD64 cache is busy or its lease cannot be opened. Check the existing runner first.'
        }
        # An interrupted supervisor releases its lock before its child necessarily exits.
        Assert-AudioLibUnlinkedPath $stageLockPath
        try {
            $stageProbe = [IO.File]::Open($stageLockPath,[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
            $stageProbe.Dispose()
        } catch [IO.IOException] {
            throw 'A previous Linux AMD64 release stage is still active or its shared cache lease cannot be opened.'
        }
        Assert-AudioLibUnlinkedPath $ownerPath
        if (Test-Path -LiteralPath $ownerPath) {
            $ownerEntry = Get-Item -LiteralPath $ownerPath -Force
            if ($ownerEntry.PSIsContainer -or $ownerEntry.Length -gt 16384) { throw 'Invalid build cache owner marker.' }
            $owner = Get-Content -LiteralPath $ownerPath -Raw | ConvertFrom-Json -AsHashtable
            $identity = Get-AudioLibBuildPathHash (Get-AudioLibBuildCommonDirectory $root)
            if ($owner.schema_version -ne 1 -or $owner.owner_id -cne $identity -or $owner.host -cne $ExpectedHostName) {
                throw 'Linux AMD64 cache belongs to a different checkout path or host.'
            }
        } elseif ($Action -eq 'Run') {
            throw 'Register the empty dedicated Linux AMD64 target before Run.'
        }
        if ($Action -eq 'Register') {
            if ($owner) {
                @{status='registered'; reused=$true; target=$target} | ConvertTo-Json -Compress
                exit 0
            }
            & (Join-Path $PSScriptRoot 'clean-build-artifacts.ps1') -Action Register -Root $root -TargetDirectory $target
            exit $LASTEXITCODE
        }
    }

    $env:CARGO_TARGET_DIR = $target
    $env:CARGO_BUILD_TARGET = $triple
    if ($env:AUDIOLIB_RELEASE_BUILDER_IMAGE_ID -cnotmatch '^sha256:[a-f0-9]{64}$') {
        throw 'Launch the AMD64 build with run-release-container.ps1 and its pinned -ExpectedImageId.'
    }
    if (!$BaselineReceipt -or ![IO.Path]::IsPathFullyQualified($BaselineReceipt)) {
        throw 'Supply -BaselineReceipt with the absolute path to the previous accepted AMD64 build input receipt.'
    }
    Assert-AudioLibUnlinkedPath $BaselineReceipt
    $baselineFile = Get-Item -LiteralPath $BaselineReceipt -Force
    if ($baselineFile.PSIsContainer -or $baselineFile.Length -gt 65536) { throw 'Invalid AMD64 baseline receipt file.' }
    $baseline = Get-Content -LiteralPath $BaselineReceipt -Raw | ConvertFrom-Json -AsHashtable
    if ($baseline.schema_version -notin @(1, 2) -or $baseline.status -cne 'passed' -or
        $baseline.tag -cnotmatch '^v\d+\.\d+\.\d+(?:-(?:beta|rc)\.\d+)?$' -or $baseline.commit -cnotmatch '^[a-f0-9]{40}$' -or
        $baseline.archive_sha256 -cnotmatch '^[a-f0-9]{64}$' -or $baseline.inputs -isnot [Collections.IDictionary]) {
        throw 'Invalid AMD64 baseline receipt identity.'
    }
    $flags = Get-AudioLibServerReleaseFlags $root $triple
    $inputs = [ordered]@{
        builder_image_id=$env:AUDIOLIB_RELEASE_BUILDER_IMAGE_ID
        rustc=@($compiler)
        cargo=$cargoVersion[0]
        cargo_home=$env:CARGO_HOME
        rust_flags=$flags.rust_flags
        native_flags=$flags.native_flags
    }
    $differences = @(foreach ($name in $inputs.Keys) {
        if ((ConvertTo-Json -InputObject $inputs[$name] -Compress) -cne (ConvertTo-Json -InputObject $baseline.inputs[$name] -Compress)) { $name }
    })
    $compilerSelection = [ordered]@{rustc_path=$rustcPath; rustc_wrapper=''; rustc_workspace_wrapper=''}
    if ($baseline.schema_version -eq 2) {
        if ($baseline.compiler_selection -isnot [Collections.IDictionary]) {
            throw 'Invalid AMD64 baseline compiler selection.'
        }
        foreach ($name in $compilerSelection.Keys) {
            if (!$baseline.compiler_selection.Contains($name) -or $baseline.compiler_selection[$name] -isnot [string] -or
                $baseline.compiler_selection[$name] -cne $compilerSelection[$name]) { $differences += $name }
        }
    }
    if ($differences.Count) {
        throw "AMD64 build input drift against $($baseline.tag): $($differences -join ', '). Inspect the previous receipt before building."
    }
    $inputBytes = [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject ([ordered]@{
        inputs=$inputs; compiler_selection=$compilerSelection
    }) -Compress -Depth 5))
    $env:AUDIOLIB_RELEASE_AMD64_BUILD_INPUTS_SHA256 = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($inputBytes)).ToLowerInvariant()
    $env:CARGO_TERM_VERBOSE = 'true'
    if ($Action -eq 'Run') {
        $commit = & git -C $root rev-parse HEAD
        if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Could not freeze the AMD64 release commit.' }
    }
    $runDirectory = ".rust-validation/release-pipeline/$Tag/linux-x64-server"
    $arguments = @{
        Action=$Action; Tag=$Tag; Root=$root
        PlanFile='tools/release-plans/server-unix.json'
        RunDirectory=$runDirectory
        BuildCacheLimitGiB=$BuildCacheLimitGiB
        SharedStageLockPath=$stageLockPath
        PinnedRustc=$rustcPath
    }
    if ($ChecksFile) { $arguments.ChecksFile = $ChecksFile }
    & (Join-Path $PSScriptRoot 'release-pipeline.ps1') @arguments
    $pipelineExit = $LASTEXITCODE
    if (!$pipelineExit -and $Action -eq 'Run') {
        $runPath = Join-Path $root $runDirectory
        $reportPath = Join-Path $runPath 'server-validation.json'
        Assert-AudioLibUnlinkedPath $reportPath
        $report = Get-Content -LiteralPath $reportPath -Raw | ConvertFrom-Json -AsHashtable
        if ($report.success -ne $true -or $report.tag -cne $Tag -or $report.target -cne $triple -or
            $report.commit -cne $commit -or $report.archive_sha256 -cnotmatch '^[a-f0-9A-F]{64}$') {
            throw 'The successful AMD64 pipeline did not produce a matching native acceptance receipt.'
        }
        $receiptPath = Join-Path $runPath 'amd64-build-inputs.json'
        Assert-AudioLibUnlinkedPath $receiptPath
        $temporaryReceipt = $receiptPath + '.' + [guid]::NewGuid().ToString('N') + '.tmp'
        $receipt = [ordered]@{
            schema_version=2; status='passed'; tag=$Tag; commit=$report.commit
            archive_sha256=$report.archive_sha256.ToLowerInvariant()
            image_provenance='host-verified-for-this-build'; inputs=$inputs; compiler_selection=$compilerSelection
        }
        [IO.File]::WriteAllText($temporaryReceipt, (ConvertTo-Json -InputObject $receipt -Depth 5))
        [IO.File]::Move($temporaryReceipt, $receiptPath, $true)
    }
    exit $pipelineExit
} finally {
    $env:CARGO_TARGET_DIR = $savedTarget
    $env:CARGO_BUILD_TARGET = $savedBuildTarget
    $env:AUDIOLIB_RELEASE_AMD64_BUILD_INPUTS_SHA256 = $savedBuildInputsKey
    $env:CARGO_TERM_VERBOSE = $savedCargoVerbose
    if ($lease) { $lease.Dispose() }
}
