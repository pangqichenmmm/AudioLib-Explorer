# tools/run-release-container.ps1
# Run one Linux release job with Docker-managed lifetime and mounted evidence.
#Requires -Version 7.3
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('linux/amd64','linux/arm64')][string]$Platform,
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9][a-zA-Z0-9_.:/@-]*$')][string]$Image,
    [Parameter(Mandatory)][ValidatePattern('^/')][string]$WorkDirectory,
    [Parameter(Mandatory)][ValidateNotNullOrEmpty()][string[]]$Mount,
    [Parameter(Mandatory)][ValidateNotNullOrEmpty()][string[]]$Command,
    [ValidatePattern('^sha256:[a-f0-9]{64}$')][string]$ExpectedImageId,
    [string]$HostName,
    [string]$User,
    [ValidateRange('Positive')][double]$Cpus,
    [string[]]$Environment,
    [string]$DockerCommand = 'docker'
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
Set-StrictMode -Version Latest

$docker = (Get-Command -Name $DockerCommand -CommandType Application,ExternalScript | Select-Object -First 1).Source
$imageIdentityVariable = 'AUDIOLIB_RELEASE_BUILDER_IMAGE_ID'
if (@($Environment | Where-Object { ($_ -split '=', 2)[0] -ceq $imageIdentityVariable }).Count) {
    throw 'The release builder image ID is reserved for the Docker host inspection.'
}
$imageToRun = $Image
if ($ExpectedImageId) {
    $proof = @(& $docker image inspect --platform $Platform --format '{{.Id}} {{.Os}}/{{.Architecture}}' $Image)
    if ($LASTEXITCODE -ne 0 -or $proof.Count -ne 1 -or $proof[0] -cne "$ExpectedImageId $Platform") {
        throw 'The local release builder image ID or platform differs from the pinned image.'
    }
    # Run the inspected immutable config ID so changing the named tag between
    # inspection and launch cannot change the actual input to the pipeline.
    $imageToRun = $ExpectedImageId
}
$runId = [guid]::NewGuid().ToString('N')
$label = "io.audiolib.release.run=$runId"
$arch = $Platform.Split('/')[1]
$arguments = @('run', '--rm', '--init', '--sig-proxy=true', '--platform', $Platform,
    '--name', "audiolib-release-$arch-$runId", '--label', $label,
    '--workdir', $WorkDirectory, '--entrypoint', $Command[0])
if ($HostName) { $arguments += @('--hostname', $HostName) }
if ($User) { $arguments += @('--user', $User) }
if ($PSBoundParameters.ContainsKey('Cpus')) {
    $arguments += @('--cpus', $Cpus.ToString([Globalization.CultureInfo]::InvariantCulture))
}
if ($ExpectedImageId) {
    $arguments += @('--pull=never', '--env', "$imageIdentityVariable=$ExpectedImageId")
}
foreach ($mountSpec in $Mount) { $arguments += @('--mount', $mountSpec) }
foreach ($entry in $Environment) { $arguments += @('--env', $entry) }
$arguments += $imageToRun
$arguments += @($Command | Select-Object -Skip 1)

function Find-ReleaseContainer {
    $ids = @(& $docker container ls --all --no-trunc --filter "label=$label" --format '{{.ID}}' 2>&1)
    if ($LASTEXITCODE -ne 0 -or $ids.Count -gt 1 -or
        ($ids.Count -eq 1 -and $ids[0] -cnotmatch '^[a-f0-9]{64}$')) {
        throw "Could not verify cleanup of release container with label $label."
    }
    if ($ids.Count -eq 1) { return $ids[0] }
}

$runExitCode = $null
try {
    & $docker @arguments
    $runExitCode = $LASTEXITCODE
} finally {
    try {
        $container = Find-ReleaseContainer
        if ($container) {
            # A failed or interrupted start can leave a container even with --rm.
            # The daemon may also be removing it concurrently after an ordinary exit.
            $null = & $docker container rm --force --volumes $container 2>&1
            $remaining = Find-ReleaseContainer
            for ($retry = 0; $remaining -and $retry -lt 3; $retry++) {
                Start-Sleep -Milliseconds 250
                $remaining = Find-ReleaseContainer
            }
            if ($remaining) {
                throw "Release container cleanup incomplete for label $label."
            }
        }
    } catch {
        if ($runExitCode -eq 0) { throw }
        Write-Warning $_.Exception.Message
    }
}
exit $runExitCode
