# tools/test-development-pipeline.ps1
# Verify check/build command routing and failure propagation with a fake Cargo.
# No Rust build, SDK download, application process or working library is used.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$taskRoot = Split-Path -Parent $PSScriptRoot
$taskArtifacts = Join-Path $taskRoot ('.rust-validation/development-pipeline-tests/' + [guid]::NewGuid().ToString('N'))
$taskTools = Join-Path $taskArtifacts 'tools'
New-Item -ItemType Directory -Path $taskTools -Force | Out-Null
foreach ($taskScript in @('check-local.ps1', 'build-release.ps1','build-server-release.ps1','build-cache.ps1','server-release-flags.ps1')) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $taskScript) -Destination $taskTools
}
@'
$taskState.Prepared++
$env:CPAL_ASIO_DIR = 'synthetic-sdk'
$env:LIBCLANG_PATH = 'synthetic-clang'
if ($taskState.FailPreparation) { throw 'Synthetic SDK preparation failed.' }
'@ | Set-Content -LiteralPath (Join-Path $taskTools 'prepare-asio.ps1') -Encoding UTF8

$taskCalls = [Collections.Generic.List[object]]::new()
$taskState = @{ Prepared=0; FailPreparation=$false; FailAt=0; TestOutput='test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;' }
@'
param($Action,$Mode,$MaxGiB,$Root,$TargetDirectory)
. (Join-Path $PSScriptRoot 'build-cache.ps1')
$probe = Enter-AudioLibBuildLease (Split-Path -Parent $PSScriptRoot) -Exclusive
try {
    if ($Action -ne 'Run' -or $Mode -ne 'Intermediate' -or $MaxGiB -ne 0) { throw 'Unexpected post-check cleanup selection.' }
    if (!$TargetDirectory -or (Get-AudioLibCanonicalPath $TargetDirectory) -cne $taskExpectedTarget) { throw 'Cleanup selected another target directory.' }
    $taskState.Cleaned++
    $global:LASTEXITCODE=0
} finally { $probe.Dispose() }
'@ | Set-Content -LiteralPath (Join-Path $taskTools 'clean-build-artifacts.ps1') -Encoding UTF8
$taskState.Cleaned = 0
$taskEnvironmentKeys = @('CPAL_ASIO_DIR', 'LIBCLANG_PATH', 'CARGO_ENCODED_RUSTFLAGS', 'CXXFLAGS_x86_64_pc_windows_msvc', 'CXXFLAGS_x86_64-pc-windows-msvc', 'CC_SHELL_ESCAPED_FLAGS', 'CARGO_BUILD_TARGET', 'CARGO_TARGET_DIR', 'TEMP', 'TMP', 'AUDIOLIB_DEFER_BUILD_CLEANUP')
$taskOriginalEnvironment = @{}
foreach ($taskKey in $taskEnvironmentKeys) {
    $taskOriginalEnvironment[$taskKey] = [Environment]::GetEnvironmentVariable($taskKey, 'Process')
}
$taskOriginalExitCode = $global:LASTEXITCODE

# Functions shadow executables only in this test and scripts invoked beneath it.
function cargo {
    $taskCalls.Add([pscustomobject]@{
        Arguments=@($args)
        Prepared=$taskState.Prepared
        Flags=$env:CARGO_ENCODED_RUSTFLAGS
        TargetDirectory=$env:CARGO_TARGET_DIR
        TempDirectory=$env:TEMP
        TmpDirectory=$env:TMP
    })
    $global:LASTEXITCODE = if ($taskState.FailAt -eq $taskCalls.Count) { 17 } else { 0 }
    if ($args[0] -eq 'test') { Write-Output $taskState.TestOutput }
}
function rustc {
    if (($args -join ' ') -cne '-vV') { throw 'Unexpected synthetic Rust compiler invocation.' }
    $global:LASTEXITCODE = 0
    'rustc synthetic-test-toolchain'
    'host: x86_64-pc-windows-msvc'
}
if ((Get-Command cargo).CommandType -ne 'Function') { throw 'Synthetic Cargo is not active.' }

function Invoke-PipelineCase([string]$Script, [hashtable]$Parameters, [string]$Failure = '') {
    $taskCalls.Clear()
    $taskState.Prepared = 0
    $taskCleanedBefore = $taskState.Cleaned
    $taskExpectedTarget = Get-AudioLibCanonicalPath (Join-Path $taskArtifacts 'target')
    if ($Parameters.SeparateDebugTarget) { $taskExpectedTarget += '-debug' }
    if ($PSVersionTable.PSVersion -lt [version]'7.3' -and !$Parameters.ContainsKey('CleanBuildArtifacts')) { $Parameters.CleanBuildArtifacts = $false }
    $taskBeforeLocation = (Get-Location).Path
    $taskBeforeEnvironment = @{}
    foreach ($taskKey in $taskEnvironmentKeys) {
        $taskBeforeEnvironment[$taskKey] = [Environment]::GetEnvironmentVariable($taskKey, 'Process')
    }
    $taskCaught = $null
    $taskCaseLog = Join-Path $taskArtifacts ([guid]::NewGuid().ToString('N') + '.log')
    try { & (Join-Path $taskTools $Script) @Parameters *> $taskCaseLog } catch { $taskCaught = $_ }
    $taskState.LastOutput = Get-Content -LiteralPath $taskCaseLog -Raw
    if (!$Failure -and $taskCaught) { throw "Unexpected $Script failure: $taskCaught. Log: $taskCaseLog" }
    if ($Failure -and (!$taskCaught -or ($taskCaught.ToString() + ' ' + $taskCaught.FullyQualifiedErrorId) -notmatch $Failure)) { throw "Expected $Script failure ($Failure), got: $taskCaught. Log: $taskCaseLog" }
    if ($Failure -and $taskState.Cleaned -ne $taskCleanedBefore) { throw "$Script cleaned build diagnostics after failure." }
    if ((Get-Location).Path -cne $taskBeforeLocation) { throw "$Script did not restore the working directory." }
    foreach ($taskKey in $taskEnvironmentKeys) {
        if ([string][Environment]::GetEnvironmentVariable($taskKey, 'Process') -cne [string]$taskBeforeEnvironment[$taskKey]) { throw "$Script did not restore $taskKey." }
    }
    foreach ($taskCall in $taskCalls) {
        if ($taskCall.TargetDirectory -cne $taskExpectedTarget) { throw "$Script did not route Cargo to the selected absolute build directory." }
        if ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT -and
            ($taskCall.TempDirectory -cne (Join-Path $taskExpectedTarget 'tmp') -or $taskCall.TmpDirectory -cne $taskCall.TempDirectory)) { throw "$Script did not isolate compiler TEMP/TMP beside its Cargo output." }
    }
}

function Get-SelectedPackages($Call) {
    for ($taskIndex = 0; $taskIndex -lt $Call.Arguments.Count; $taskIndex++) {
        if ($Call.Arguments[$taskIndex] -eq '-p') { $Call.Arguments[$taskIndex + 1] }
    }
}
function Assert-SingleWorkspacePass([bool]$Asio = $false) {
    if ($taskCalls.Count -ne 3 -or $taskCalls[0].Arguments[0] -ne 'fmt' -or
        $taskCalls[1].Arguments[0] -ne 'clippy' -or $taskCalls[2].Arguments[0] -ne 'test') { throw 'Validation must run exactly one format/Clippy/test pass.' }
    foreach ($taskCall in @($taskCalls[1], $taskCalls[2])) {
        if ($taskCall.Arguments -notcontains '--workspace' -or $taskCall.Arguments -notcontains '--all-targets' -or
            $taskCall.Arguments -notcontains '--locked') { throw 'Workspace coverage changed.' }
        if (($taskCall.Arguments -contains '--features') -ne $Asio -or
            ($Asio -and $taskCall.Arguments -notcontains 'audiolib-desktop/asio,audiolib-cli/asio') -or
            $taskCall.Prepared -ne [int]$Asio) { throw 'Checks did not use the selected feature configuration and SDK preparation.' }
    }
    if (($taskCalls[1].Arguments -join ' ') -notmatch '-- -D warnings$') { throw 'Clippy must remain strict.' }
}

try {
    # Keep shared/exclusive lease tests inside the fixture, even while the real
    # repository is building. Without a nested Git root, rev-parse finds its lock.
    & git -C $taskArtifacts init --quiet
    if ($LASTEXITCODE -ne 0) { throw 'Could not initialize the isolated pipeline fixture.' }
    . (Join-Path $taskTools 'build-cache.ps1')
    # Git may reject NAS ownership; the lease helper then uses the owned fallback.
    $taskOwnedLeaseDirectories = @(
        (Get-AudioLibCanonicalPath (Join-Path $taskArtifacts '.git')),
        (Get-AudioLibCanonicalPath (Join-Path $taskArtifacts '.rust-validation'))
    )
    if ((Get-AudioLibBuildCommonDirectory $taskArtifacts) -notin $taskOwnedLeaseDirectories) {
        throw 'Pipeline fixture did not isolate its build lease.'
    }
    $env:CARGO_BUILD_TARGET = 'x86_64-pc-windows-msvc'
    $env:CARGO_TARGET_DIR = Join-Path $taskArtifacts 'target'
    $env:AUDIOLIB_DEFER_BUILD_CLEANUP = $null
    Invoke-PipelineCase 'check-local.ps1' @{} 'Select -Package'
    if ($taskCalls.Count -or $taskState.Prepared) { throw 'Missing scope started workspace checks.' }
    Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-db');Workspace=$true} 'Select -Package'
    if ($taskCalls.Count -or $taskState.Prepared) { throw 'Conflicting scope started checks.' }
    Write-Host 'PASS: omitted or conflicting scope fails before Cargo or SDK work.'

    Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true}
    Assert-SingleWorkspacePass
    if ($taskState.LastOutput -notmatch 'format=passed; clippy=passed; tests=passed') { throw 'Default check summary lost its executed scope.' }
    if ($taskCalls.Count -ne 3 -or $taskState.Prepared -ne 0) { throw 'Default checks unexpectedly add ASIO work.' }
    if ($PSVersionTable.PSVersion -ge [version]'7.3' -and $taskState.Cleaned -ne 1) { throw 'Default successful development checks did not clean intermediate files.' }
    Write-Host 'PASS: explicit workspace checks run once without SDK preparation.'

    Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;Asio=$true; Target='x86_64-pc-windows-msvc'}
    Assert-SingleWorkspacePass $true
    if ($taskState.Prepared -ne 1) { throw 'ASIO SDK preparation was repeated.' }
    foreach ($taskCall in @($taskCalls | Select-Object -Skip 1)) {
        $taskTargetIndex = [array]::IndexOf($taskCall.Arguments, '--target')
        if ($taskTargetIndex -lt 0 -or $taskCall.Arguments[$taskTargetIndex + 1] -cne 'x86_64-pc-windows-msvc') { throw 'Explicit target was not forwarded.' }
    }
    Write-Host 'PASS: ASIO selects one workspace pass and forwards the selected target.'

    foreach ($taskSelection in @(
        @{Package=@('audiolib-db','audiolib-core','audiolib-db')},
        @{Package=@('audiolib-desktop');Asio=$true},
        @{Package=@('audiolib-server');NoDefaultFeatures=$true;Target='x86_64-unknown-linux-gnu'}
    )) {
        Invoke-PipelineCase 'check-local.ps1' $taskSelection
        if ($taskCalls.Count -ne 3 -or $taskCalls[0].Arguments[0] -ne 'fmt') { throw 'Scoped checks repeated or omitted a stage.' }
        foreach ($taskCall in @($taskCalls[1], $taskCalls[2])) {
            if ($taskCall.Arguments -contains '--workspace' -or
                (@(Get-SelectedPackages $taskCall | Sort-Object) -join ',') -cne (@($taskSelection.Package | Sort-Object -Unique) -join ',') -or
                $taskCall.Arguments -notcontains '--all-targets' -or $taskCall.Arguments -notcontains '--locked') { throw 'Scoped checks expanded beyond the selected packages.' }
            if (($taskCall.Arguments -contains '--no-default-features') -ne [bool]$taskSelection.NoDefaultFeatures -or
                ($taskCall.Arguments -contains '--features') -ne [bool]$taskSelection.Asio -or
                $taskCall.Prepared -ne [int][bool]$taskSelection.Asio) { throw 'Scoped checks did not match the selected release features.' }
            if ($taskSelection.Asio -and $taskCall.Arguments -notcontains 'audiolib-desktop/asio') { throw 'Scoped ASIO features include an unselected package.' }
        }
        if ($taskCalls[1].Arguments[0] -ne 'clippy' -or ($taskCalls[1].Arguments -join ' ') -notmatch '-- -D warnings$' -or
            $taskCalls[2].Arguments[0] -ne 'test') { throw 'Scoped strict Clippy/tests changed.' }
    }
    Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-server');Asio=$true} 'ASIO-capable package'
    if ($taskCalls.Count -or $taskState.Prepared) { throw 'Headless server checks prepared an irrelevant ASIO SDK.' }
    Write-Host 'PASS: scoped client/database/server checks run once with their selected features.'

    foreach ($taskSelection in @(
        @{Package=@('audiolib-db');Test='search_fragments'},
        @{Package=@('audiolib-core');Lib=$true;TestFilter='batch_'},
        @{Package=@('audiolib-desktop');Bin='AudioLibExplorer';TestFilter='controller::search_tasks::tests::';Asio=$true},
        @{Package=@('audiolib-server');Lib=$true;NoDefaultFeatures=$true;Target='x86_64-unknown-linux-gnu'}
    )) {
        Invoke-PipelineCase 'check-local.ps1' $taskSelection
        if ($taskCalls.Count -ne 3 -or $taskCalls[0].Arguments[0] -ne 'fmt' -or
            $taskCalls[1].Arguments[0] -ne 'clippy' -or $taskCalls[1].Arguments -notcontains '--all-targets' -or
            ($taskCalls[1].Arguments -join ' ') -notmatch '-- -D warnings$') { throw 'Targeted tests lost format or strict package Clippy.' }
        $taskTestArguments = $taskCalls[2].Arguments
        if ($taskTestArguments[0] -ne 'test' -or $taskTestArguments -contains '--all-targets' -or
            $taskTestArguments -contains '--workspace' -or $taskTestArguments -notcontains '--locked') { throw 'Targeted tests expanded to unrelated targets.' }
        foreach ($taskCall in @($taskCalls[1], $taskCalls[2])) {
            if ((@(Get-SelectedPackages $taskCall) -join ',') -cne ($taskSelection.Package -join ',') -or
                ($taskCall.Arguments -contains '--features') -ne [bool]$taskSelection.Asio -or
                ($taskCall.Arguments -contains '--no-default-features') -ne [bool]$taskSelection.NoDefaultFeatures -or
                $taskCall.Prepared -ne [int][bool]$taskSelection.Asio) { throw 'Targeted checks changed package or feature selection.' }
            if ($taskSelection.Target) {
                $taskTargetIndex = [array]::IndexOf($taskCall.Arguments, '--target')
                if ($taskTargetIndex -lt 0 -or $taskCall.Arguments[$taskTargetIndex + 1] -cne $taskSelection.Target) { throw 'Targeted checks lost the native target.' }
            }
        }
        [string[]]$taskExpectedTarget = if ($taskSelection.Lib) { @('--lib') } elseif ($taskSelection.Bin) { @('--bin', $taskSelection.Bin) } else { @('--test', $taskSelection.Test) }
        $taskExpectedSuffix = $taskExpectedTarget
        if ($taskSelection.TestFilter) { $taskExpectedSuffix += @('--', $taskSelection.TestFilter) }
        if (($taskTestArguments[($taskTestArguments.Count - $taskExpectedSuffix.Count)..($taskTestArguments.Count - 1)] -join '|') -cne ($taskExpectedSuffix -join '|')) { throw 'Target/filter was not forwarded literally.' }
    }
    Write-Host 'PASS: integration, library and binary tests stay targeted with matching features and strict Clippy.'

    foreach ($taskStage in @('Clippy','Tests')) {
        foreach ($taskSelection in @(
            @{Package=@('audiolib-db');Stage=$taskStage},
            @{Package=@('audiolib-desktop');Stage=$taskStage;Asio=$true},
            @{Package=@('audiolib-server');Stage=$taskStage;NoDefaultFeatures=$true;Target='x86_64-unknown-linux-gnu'}
        )) {
            if ($taskStage -eq 'Tests') {
                if ($taskSelection.Asio) { $taskSelection.Bin = 'AudioLibExplorer' }
                elseif ($taskSelection.NoDefaultFeatures) { $taskSelection.Lib = $true }
                else { $taskSelection.Test = 'search_fragments' }
                $taskSelection.TestFilter = 'selected_behavior'
            }
            Invoke-PipelineCase 'check-local.ps1' $taskSelection
            $taskExpectedCommand = if ($taskStage -eq 'Tests') { 'test' } else { 'clippy' }
            if ($taskCalls.Count -ne 1 -or $taskCalls[0].Arguments[0] -ne $taskExpectedCommand) { throw 'A single-stage check repeated or added another Cargo stage.' }
            $taskCall = $taskCalls[0]
            if ((@(Get-SelectedPackages $taskCall) -join ',') -cne ($taskSelection.Package -join ',') -or
                $taskCall.Arguments -contains '--workspace' -or $taskCall.Arguments -notcontains '--locked' -or
                ($taskCall.Arguments -contains '--no-default-features') -ne [bool]$taskSelection.NoDefaultFeatures -or
                ($taskCall.Arguments -contains '--features') -ne [bool]$taskSelection.Asio -or
                $taskCall.Prepared -ne [int][bool]$taskSelection.Asio) { throw 'A single-stage check changed package, features or SDK preparation.' }
            if ($taskSelection.Asio -and $taskCall.Arguments -notcontains 'audiolib-desktop/asio') { throw 'Single-stage ASIO selected unrequested packages.' }
            if ($taskSelection.Target) {
                $taskTargetIndex = [array]::IndexOf($taskCall.Arguments, '--target')
                if ($taskTargetIndex -lt 0 -or $taskCall.Arguments[$taskTargetIndex + 1] -cne $taskSelection.Target) { throw 'A single-stage check lost its target.' }
            }
            if ($taskStage -eq 'Clippy') {
                if ($taskCall.Arguments -notcontains '--all-targets' -or ($taskCall.Arguments -join ' ') -notmatch '-- -D warnings$' -or
                    $taskState.LastOutput -notmatch 'format=not-requested; clippy=passed; tests=not-requested') { throw 'Clippy-only checks lost strictness or misreported skipped stages.' }
            } else {
                [string[]]$taskSuffix = if ($taskSelection.Bin) { '--bin'; 'AudioLibExplorer' } elseif ($taskSelection.Lib) { '--lib' } else { '--test'; 'search_fragments' }
                $taskSuffix += @('--', 'selected_behavior')
                if ($taskCall.Arguments -contains '--all-targets' -or
                    ($taskCall.Arguments[($taskCall.Arguments.Count - $taskSuffix.Count)..($taskCall.Arguments.Count - 1)] -join '|') -cne ($taskSuffix -join '|') -or
                    $taskState.LastOutput -notmatch 'format=not-requested; clippy=not-requested; tests=passed') { throw 'Tests-only checks expanded target/filter or misreported skipped stages.' }
            }
        }
        $taskState.FailAt = 1
        Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-desktop');Stage=$taskStage;Asio=$true} 'cargo exited with code 17'
        if ($taskCalls.Count -ne 1) { throw 'A failed single stage started another Cargo command.' }
        $taskState.FailAt = 0
        $taskState.FailPreparation = $true
        Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-desktop');Stage=$taskStage;Asio=$true} 'Synthetic SDK preparation failed'
        if ($taskCalls.Count) { throw 'A single-stage check continued after SDK preparation failed.' }
        $taskState.FailPreparation = $false
    }
    Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-db');Stage='Clippy';Test='search_fragments'} 'does not run tests'
    if ($taskCalls.Count -or $taskState.Prepared) { throw 'Clippy-only checks silently ignored a test selector.' }
    Write-Host 'PASS: individual stages preserve scope, reject irrelevant selectors, report skipped work and propagate failures.'

    foreach ($taskInvalidSelection in @(
        @{Package=@('audiolib-db');Lib=$true;Test='search_fragments'},
        @{Workspace=$true;Lib=$true},
        @{Package=@('audiolib-db','audiolib-core');Lib=$true},
        @{Package=@('audiolib-db');TestFilter='search'},
        @{Package=@('audiolib-db');Lib=$true;TestFilter='--ignored'},
        @{Package=@('audiolib-db');Lib=$true;TestFilter='   '},
        @{Package=@('audiolib-*');Lib=$true},
        @{Package=@('audiolib-db');Test='search_*'},
        @{Package=@('audiolib-desktop');Bin='AudioLibExplore?'},
        @{Package=@('audiolib-db');Test='search_[abc]'}
    )) {
        Invoke-PipelineCase 'check-local.ps1' $taskInvalidSelection 'Select only one|exactly one -Package|requires -Lib|nonblank names|literal package and target names'
        if ($taskCalls.Count -or $taskState.Prepared) { throw 'Invalid test selection started work.' }
    }
    $taskPassedOutput = $taskState.TestOutput
    $taskState.Cleaned = 0
    foreach ($taskEmptyOutput in @('', 'test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out;', 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 30 filtered out;')) {
        $taskState.TestOutput = $taskEmptyOutput
        Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-db');Test='search_fragments';TestFilter='missing'} 'did not report any passed tests'
        if ($taskCalls.Count -ne 3 -or $taskState.Cleaned) { throw 'Empty targeted results were accepted or repeated.' }
    }
    $taskState.TestOutput = 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 30 filtered out;'
    Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-db');Stage='Tests';Test='search_fragments';TestFilter='missing'} 'did not report any passed tests'
    if ($taskCalls.Count -ne 1) { throw 'Tests-only empty results repeated other stages.' }
    $taskState.TestOutput = $taskPassedOutput
    Write-Host 'PASS: ambiguous scopes, wildcard targets, option-like filters, missing summaries and zero executed tests are rejected.'

    Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;Target='aarch64-apple-darwin'}
    Assert-SingleWorkspacePass
    if ($taskCalls.Count -ne 3 -or $taskCalls[2].Arguments -notcontains 'aarch64-apple-darwin') { throw 'Native non-Windows routing changed.' }
    Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;Asio=$true; Target='aarch64-apple-darwin'} 'Windows MSVC'
    if ($taskCalls.Count -or $taskState.Prepared) { throw 'Invalid ASIO target started work.' }
    $env:CARGO_BUILD_TARGET = 'aarch64-apple-darwin'
    Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;Asio=$true} 'Windows MSVC'
    if ($taskCalls.Count -or $taskState.Prepared) { throw 'An incompatible environment target started ASIO work.' }
    $env:CARGO_BUILD_TARGET = 'x86_64-pc-windows-msvc'
    Write-Host 'PASS: native target checks work and incompatible ASIO targets fail before starting.'

    foreach ($taskFailAt in 1..3) {
        $taskState.FailAt = $taskFailAt
        Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;Asio=$true} 'cargo exited with code 17'
        if ($taskCalls.Count -ne $taskFailAt) { throw 'Validation continued after a failed stage.' }
    }
    $taskState.FailAt = 0
    $taskState.FailPreparation = $true
    Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;Asio=$true} 'Synthetic SDK preparation failed'
    if ($taskCalls.Count -ne 1) { throw 'ASIO checks continued after SDK preparation failed.' }
    Invoke-PipelineCase 'build-release.ps1' @{} 'Synthetic SDK preparation failed'
    if ($taskCalls.Count) { throw 'Build continued after SDK preparation failed.' }
    $taskState.FailPreparation = $false
    Write-Host 'PASS: every failed check or SDK preparation stops later stages and restores the environment.'

    if ($PSVersionTable.PSVersion -ge [version]'7.3') {
        $taskState.Cleaned = 0
        $taskState.TestOutput = 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 30 filtered out;'
        Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-db');Test='search_fragments';TestFilter='missing';CleanBuildArtifacts=$true} 'did not report any passed tests'
        if ($taskState.Cleaned) { throw 'Empty targeted results cleaned their diagnostic cache.' }
        $taskState.TestOutput = $taskPassedOutput
        Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;CleanBuildArtifacts=$true}
        Assert-SingleWorkspacePass
        if ($taskState.Cleaned -ne 1) { throw 'Successful checks did not run post-check maintenance.' }
        $taskState.FailAt = 2
        Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;CleanBuildArtifacts=$true} 'cargo exited with code 17'
        if ($taskState.Cleaned -ne 1) { throw 'Failed checks cleaned their build/diagnostic cache.' }
        $taskState.FailAt = 0
        foreach ($taskStage in @('Clippy','Tests')) {
            $taskCleanedBefore = $taskState.Cleaned
            Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-db');Stage=$taskStage;CleanBuildArtifacts=$true}
            if ($taskCalls.Count -ne 1 -or $taskState.Cleaned -ne ($taskCleanedBefore + 1)) { throw 'A successful single stage did not release its lease before cleanup.' }
            $taskState.FailAt = 1
            Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-db');Stage=$taskStage;CleanBuildArtifacts=$true} 'cargo exited with code 17'
            if ($taskState.Cleaned -ne ($taskCleanedBefore + 1)) { throw 'A failed single stage cleaned its diagnostic cache.' }
            $taskState.FailAt = 0
        }
        $taskCleanedBefore = $taskState.Cleaned
        Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;CleanBuildArtifacts=$false}
        if ($taskState.Cleaned -ne $taskCleanedBefore) { throw 'Explicit development cleanup opt-out was ignored.' }
        $env:AUDIOLIB_DEFER_BUILD_CLEANUP = '1'
        try {
            Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true}
            Invoke-PipelineCase 'build-release.ps1' @{WithoutAsio=$true}
            if ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT) { Invoke-PipelineCase 'build-server-release.ps1' @{Target='x86_64-pc-windows-msvc'} }
            if ($taskState.Cleaned -ne $taskCleanedBefore) { throw 'Nested checks/build pruned the active release pipeline cache.' }
        } finally { $env:AUDIOLIB_DEFER_BUILD_CLEANUP = $null }
        $env:CARGO_TARGET_DIR = 'target'
        try { Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;CleanBuildArtifacts=$false} }
        finally { $env:CARGO_TARGET_DIR = Join-Path $taskArtifacts 'target' }
    } else {
        Invoke-PipelineCase 'check-local.ps1' @{Workspace=$true;CleanBuildArtifacts=$true} 'pwsh 7.3'
        if ($taskCalls.Count -or $taskState.Cleaned) { throw 'Unsupported cleanup started work.' }
    }
    Write-Host 'PASS: default cleanup follows successful checks, releases its lease, honors opt-out/defer and retains failed diagnostics; Cargo target and TEMP/TMP are restored.'

    $taskReleaseArtifact = Join-Path $taskArtifacts 'target/release/deps/keep.rlib'
    $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($taskReleaseArtifact))
    [IO.File]::WriteAllText($taskReleaseArtifact,'release fixture')
    $taskCleanedBefore = $taskState.Cleaned
    $taskExpectedCleanups = if ($PSVersionTable.PSVersion -ge [version]'7.3') { 1 } else { 0 }
    $taskDebugMarker = Join-Path $taskArtifacts 'target-debug/.audiolib-build-owner.json'
    Invoke-PipelineCase 'check-local.ps1' @{Package=@('audiolib-db');Test='fixture';Stage='Tests';SeparateDebugTarget=$true}
    if ($taskCalls.Count -ne 1 -or $taskCalls[0].Arguments[0] -cne 'test' -or
        $taskState.Cleaned -ne ($taskCleanedBefore + $taskExpectedCleanups) -or !(Test-Path -LiteralPath $taskDebugMarker) -or
        [IO.File]::ReadAllText($taskReleaseArtifact) -cne 'release fixture') {
        throw 'Independent Debug checks did not use and clean an owned cache without touching Release.'
    }
    Write-Host 'PASS: pre-release Debug tests use an independently owned target for Cargo and post-check cleanup.'

    $env:CARGO_BUILD_TARGET = 'aarch64-apple-darwin'
    foreach ($taskWithoutAsio in @($true, $false)) {
        $taskCleanedBefore = $taskState.Cleaned
        Invoke-PipelineCase 'build-release.ps1' @{WithoutAsio=$taskWithoutAsio}
        if ($PSVersionTable.PSVersion -ge [version]'7.3' -and $taskState.Cleaned -ne ($taskCleanedBefore + 1)) { throw 'A successful standalone release build did not clean intermediate files.' }
        $taskBuild = $taskCalls[0]
        if ($taskCalls.Count -ne 1 -or $taskBuild.Arguments[0] -ne 'build' -or
            (@(Get-SelectedPackages $taskBuild | Sort-Object) -join ',') -cne 'audiolib-cli,audiolib-desktop' -or
            $taskBuild.Arguments -contains '--workspace' -or $taskBuild.Arguments -notcontains '--bins' -or
            $taskBuild.Arguments -notcontains '--release' -or $taskBuild.Arguments -notcontains '--locked') { throw 'Client release must build only its two executable packages.' }
        $taskTargetIndex = [array]::IndexOf($taskBuild.Arguments, '--target')
        if ($taskTargetIndex -lt 0 -or $taskBuild.Arguments[$taskTargetIndex + 1] -cne 'x86_64-pc-windows-msvc') { throw 'Build must match the portable packager target regardless of caller overrides.' }
        if (($taskBuild.Arguments -contains '--features') -eq $taskWithoutAsio -or
            $taskState.Prepared -ne [int](!$taskWithoutAsio) -or
            (!$taskWithoutAsio -and $taskBuild.Arguments -notcontains 'audiolib-desktop/asio,audiolib-cli/asio')) { throw 'Build and SDK feature selection differ.' }
        if ($taskBuild.Flags -notmatch 'target-feature=\+crt-static' -or $taskBuild.Flags -notmatch '--remap-path-prefix=') { throw 'Release privacy/static CRT flags were lost.' }
    }
    $taskState.FailAt = 1
    foreach ($taskWithoutAsio in @($true, $false)) {
        Invoke-PipelineCase 'build-release.ps1' @{WithoutAsio=$taskWithoutAsio} 'Rust release build failed'
    }
    Write-Host 'PASS: client-only builds preserve ASIO selection, release flags and build failures.'
    $taskState.FailAt = 0
    if ($PSVersionTable.PSVersion -ge [version]'7.3' -and [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT) {
        $taskCleanedBefore = $taskState.Cleaned
        Invoke-PipelineCase 'build-server-release.ps1' @{Target='x86_64-pc-windows-msvc'}
        $taskBuild = $taskCalls[0]
        $taskSelectedBins = @(for ($taskIndex = 0; $taskIndex -lt $taskBuild.Arguments.Count; $taskIndex++) {
            if ($taskBuild.Arguments[$taskIndex] -eq '--bin') { $taskBuild.Arguments[$taskIndex + 1] }
        })
        $taskTargetIndex = [array]::IndexOf($taskBuild.Arguments, '--target')
        if ($taskCalls.Count -ne 1 -or $taskBuild.Arguments[0] -ne 'build' -or
            (@(Get-SelectedPackages $taskBuild | Sort-Object) -join ',') -cne 'audiolib-db,audiolib-server' -or
            (@($taskSelectedBins | Sort-Object) -join ',') -cne 'audiolib-migrate,audiolib-server' -or
            $taskBuild.Arguments -contains '--workspace' -or $taskBuild.Arguments -contains '--features' -or
            $taskBuild.Arguments -notcontains '--release' -or $taskBuild.Arguments -notcontains '--locked' -or
            $taskBuild.Arguments -notcontains '--no-default-features' -or
            $taskTargetIndex -lt 0 -or $taskBuild.Arguments[$taskTargetIndex + 1] -cne 'x86_64-pc-windows-msvc' -or
            $taskState.Prepared -or $taskState.Cleaned -ne ($taskCleanedBefore + 1)) { throw 'Native server build changed its selected binaries/features or did not clean after success.' }
        if ($taskBuild.Flags -notmatch 'target-feature=\+crt-static' -or $taskBuild.Flags -notmatch '--remap-path-prefix=') { throw 'Native server build lost release privacy/static CRT flags.' }
        $taskCleanedBefore = $taskState.Cleaned
        $taskOrdinaryArguments = $taskBuild.Arguments
        $taskOrdinaryFlags = $taskBuild.Flags
        Invoke-PipelineCase 'build-server-release.ps1' @{Target='x86_64-pc-windows-msvc';BuildValidationFixture=$true;CleanBuildArtifacts=$false}
        if ($taskState.Cleaned -ne $taskCleanedBefore) { throw 'Server cleanup opt-out was ignored.' }
        $taskExpectedArguments = $taskOrdinaryArguments + @('--bin','search-benchmark')
        if ($taskCalls.Count -ne 1 -or ($taskCalls[0].Arguments -join [char]31) -cne ($taskExpectedArguments -join [char]31) -or
            $taskCalls[0].Flags -cne $taskOrdinaryFlags) { throw 'The validation fixture must share the native server release Cargo invocation and flags.' }
        $taskState.FailAt = 1
        Invoke-PipelineCase 'build-server-release.ps1' @{Target='x86_64-pc-windows-msvc'} 'Rust server release build failed'
        $taskState.FailAt = 0
        Invoke-PipelineCase 'build-server-release.ps1' @{Target='x86_64-unknown-linux-gnu'} 'native OS'
        if ($taskCalls.Count) { throw 'A non-native server target started Cargo.' }
        Write-Host 'PASS: native server builds select only server/migrator, clean after success, retain failures and restore target/TEMP/flags; non-native targets are rejected.'
    }
    Write-Host "Development pipeline routing passed. Synthetic artifacts: $taskArtifacts"
} finally {
    foreach ($taskKey in $taskEnvironmentKeys) {
        [Environment]::SetEnvironmentVariable($taskKey, $taskOriginalEnvironment[$taskKey], 'Process')
    }
    $global:LASTEXITCODE = $taskOriginalExitCode
}
