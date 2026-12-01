# tools/build-server-release.ps1
# Build the headless server on its native release host (Unix or Windows MSVC). Packaging and
# dependency installation belong to the caller; this script never installs a SDK.
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu', 'aarch64-apple-darwin')]
    [string]$Target,
    [switch]$CleanBuildArtifacts = $true,
    [switch]$BuildValidationFixture
)
$ErrorActionPreference = 'Stop'
$taskRoot = [IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
. (Join-Path $PSScriptRoot 'build-cache.ps1')
$buildLease = $null
$buildEnvironment = $null
if ($CleanBuildArtifacts -and !$env:AUDIOLIB_DEFER_BUILD_CLEANUP -and $PSVersionTable.PSVersion -lt [version]'7.3') { throw 'Use pwsh 7.3+ for automatic build cleanup, or -CleanBuildArtifacts:$false.' }
$isWindowsTarget = $Target -ceq 'x86_64-pc-windows-msvc'
if ($isWindowsTarget -ne [bool]$IsWindows) { throw 'The server release target must be built on its native OS.' }
$compilerDetails = & rustc -vV
if ($LASTEXITCODE -ne 0) { throw 'Could not determine the installed Rust host.' }
$hostLine = @($compilerDetails | Where-Object { $_ -match '^host: ' })
if ($hostLine.Count -ne 1 -or $hostLine[0].Substring(6) -cne $Target) {
    throw 'The server release target must match the installed native Rust host.'
}

$encodedFlagKey = 'CARGO_ENCODED_RUSTFLAGS'
$nativeFlagKey = 'CXXFLAGS_' + $Target
$shellFlagKey = 'CC_SHELL_ESCAPED_FLAGS'
$savedEnvironment = @{}
foreach ($key in @($encodedFlagKey, $nativeFlagKey, $shellFlagKey)) {
    $savedEnvironment[$key] = [Environment]::GetEnvironmentVariable($key)
}
. (Join-Path $PSScriptRoot 'server-release-flags.ps1')
$flags = Get-AudioLibServerReleaseFlags $taskRoot $Target
$flagSeparator = [char]31
$enteredWorkspace = $false
try {
    $buildLease = Enter-AudioLibBuildLease $taskRoot
    $buildEnvironment = Enter-AudioLibBuildEnvironment $taskRoot
    Push-Location -LiteralPath $taskRoot
    $enteredWorkspace = $true
    [Environment]::SetEnvironmentVariable($encodedFlagKey, ($flags.rust_flags -join $flagSeparator))
    # Headless server features currently exclude SoundTouch. Keep native release
    # mode and __FILE__ remapping explicit if a dependency later enables it;
    # cc-rs retains caller global/target flags and appends these target flags last.
    [Environment]::SetEnvironmentVariable($nativeFlagKey, $flags.native_flags)
    [Environment]::SetEnvironmentVariable($shellFlagKey, '1')
    $buildArguments = @('build', '-p', 'audiolib-server', '-p', 'audiolib-db', '--bin', 'audiolib-server', '--bin', 'audiolib-migrate', '--release', '--locked', '--no-default-features', '--target', $Target)
    if ($BuildValidationFixture) { $buildArguments += @('--bin', 'search-benchmark') }
    cargo @buildArguments
    if ($LASTEXITCODE -ne 0) { throw 'Rust server release build failed.' }
} finally {
    if ($buildLease) { $buildLease.Dispose() }
    if ($buildEnvironment) { Exit-AudioLibBuildEnvironment $buildEnvironment }
    foreach ($key in $savedEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($key, $savedEnvironment[$key])
    }
    if ($enteredWorkspace) { Pop-Location }
}
if ($CleanBuildArtifacts -and !$env:AUDIOLIB_DEFER_BUILD_CLEANUP) {
    Invoke-AudioLibPostBuildCleanup $taskRoot $buildEnvironment.TargetDirectory
}
