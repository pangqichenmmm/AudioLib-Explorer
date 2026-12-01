# tools/test-release-pipeline.ps1
# Synthetic end-to-end runner tests: real isolated Git, typed child PowerShell,
# artifact tampering, failure/resume, environment invalidation and compact output.
#Requires -Version 7.3
param([ValidateSet('All','Profiles')][string]$Scope='All')
$ErrorActionPreference='Stop'
$taskRepository=Split-Path -Parent $PSScriptRoot
$taskRoot=Join-Path $taskRepository ('.rust-validation/release-pipeline-tests/' + [guid]::NewGuid().ToString('N') + '/repo with spaces')
New-Item -ItemType Directory -Path $taskRoot -Force | Out-Null
$taskSavedGitCount=$env:GIT_CONFIG_COUNT
$taskGitIndex=if($env:GIT_CONFIG_COUNT){[int]$env:GIT_CONFIG_COUNT}else{0}
[Environment]::SetEnvironmentVariable(('GIT_CONFIG_KEY_'+$taskGitIndex),'safe.directory')
[Environment]::SetEnvironmentVariable(('GIT_CONFIG_VALUE_'+$taskGitIndex),$taskRoot.Replace('\','/'))
$env:GIT_CONFIG_COUNT=($taskGitIndex+1).ToString()
function Invoke-FixtureGit([string[]]$Arguments) {
    & git -C $taskRoot @Arguments *> $null
    if ($LASTEXITCODE -ne 0) { throw "Fixture Git failed: $($Arguments[0])" }
}
Invoke-FixtureGit @('init','-q')
Invoke-FixtureGit @('config','user.name','Pipeline Test')
Invoke-FixtureGit @('config','user.email','pipeline@example.invalid')
[IO.File]::WriteAllText((Join-Path $taskRoot '.gitignore'), "target/`ndist/`nlocal_release/`n.rust-validation/`n")
[IO.File]::WriteAllText((Join-Path $taskRoot 'source.txt'), 'source 1')
$taskWorker=@'
param([string]$Name,[bool]$Selected,[string[]]$Packages)
$ErrorActionPreference='Stop'
if ($Selected -or ($Packages -join ',') -cne 'one,two') { throw 'Typed parameters were lost.' }
New-Item -ItemType Directory -Path target -Force | Out-Null
Add-Content -LiteralPath target/calls.txt -Value $Name
if (Test-Path -LiteralPath ('target/fail-' + $Name)) { throw 'Expected synthetic failure.' }
[IO.File]::WriteAllText((Join-Path (Get-Location) ('target/' + $Name + '.bin')), $Name)
1..1000 | ForEach-Object { "Verbose fixture log $_" }
'@
[IO.File]::WriteAllText((Join-Path $taskRoot 'worker.ps1'),$taskWorker)
$taskPlan=@{schema_version=1;name='fixture';host='any';variables=@{Selected=$false;Packages=@('one','two')};environment_variables=@('AUDIOLIB_PIPELINE_TEST');stages=@(
    @{id='checks';script='worker.ps1';parameters=@{Name='checks';Selected='${Selected}';Packages='${Packages}'};reuse='inputs';input_paths=@('source.txt','worker.ps1');outputs=@('target/checks.bin')},
    @{id='payload';script='worker.ps1';parameters=@{Name='payload';Selected='${Selected}';Packages='${Packages}'};needs=@('checks');outputs=@('target/payload.bin')}
)}
$taskPlanPath=Join-Path $taskRoot 'plan.json'
$taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
Invoke-FixtureGit @('add','.')
Invoke-FixtureGit @('commit','-qm','fixture')
$taskRun=Join-Path $taskRoot '.rust-validation/release-pipeline/test'
$taskRunner=Join-Path $PSScriptRoot 'release-pipeline.ps1'
$taskPwsh=Join-Path $PSHOME ('pwsh'+$(if($IsWindows){'.exe'}else{''}))
function Invoke-Pipeline([string]$Action='Run',[int]$ExpectedExit=0,[string[]]$ExtraArguments=@(),[switch]$WithCleanup) {
    # These routing fixtures contain synthetic call logs in target, not a real
    # Cargo cache. Actual default cleanup/resume is covered by test-build-artifacts.
    $taskCleanupArguments=@(if(!$WithCleanup){'-CleanBuildArtifacts:$false'})
    $taskOutput=& $taskPwsh -NoProfile -File $taskRunner -Root $taskRoot -PlanFile $taskPlanPath -RunDirectory $taskRun -Tag v0.0.1 -Action $Action @taskCleanupArguments @ExtraArguments 2>&1
    if($LASTEXITCODE -ne $ExpectedExit){throw "Unexpected pipeline exit: $($taskOutput -join ' ')"}
    if(@($taskOutput).Count -gt (($taskPlan.stages.Count+2)*2+1)){throw ('Runner leaked stage output: ' + (($taskOutput | Select-Object -First 12) -join ' '))}
    return $taskOutput
}
function Read-State {Get-Content -LiteralPath (Join-Path $taskRun 'state.json') -Raw | ConvertFrom-Json -AsHashtable}
function Count-Calls {@(Get-Content -LiteralPath (Join-Path $taskRoot 'target/calls.txt')).Count}
$taskSaved=[Environment]::GetEnvironmentVariable('AUDIOLIB_PIPELINE_TEST')
$taskSavedGhToken=$env:GH_TOKEN
$taskSavedNativeFlags=[Environment]::GetEnvironmentVariable('CXXFLAGS_x86_64_pc_windows_msvc')
$taskSavedSlint=$env:SLINT_EMIT_DEBUG_INFO
$taskSavedTarget=$env:CARGO_TARGET_DIR
try {
    # Real profile output declarations must stay inside this owned fixture,
    # even when the caller uses an external build cache for actual releases.
    $env:CARGO_TARGET_DIR=Join-Path $taskRoot 'target'
    if($Scope -eq 'All') {
    # A custom non-Rust plan must stay read-only even with automatic cleanup's
    # default enabled. Resolving a default local target must not create it.
    . (Join-Path $PSScriptRoot 'build-cache.ps1')
    $taskExplicitTarget=$env:CARGO_TARGET_DIR
    try {
        $env:CARGO_TARGET_DIR=$null
        $taskManagedTarget=Get-AudioLibTargetDirectory $taskRoot
        $taskManagedTargetExisted=Test-Path -LiteralPath $taskManagedTarget
        $taskDefaultPlanOutput=& $taskPwsh -NoProfile -File $taskRunner -Root $taskRoot -PlanFile $taskPlanPath -RunDirectory $taskRun -Tag v0.0.1 -Action Plan 2>&1
        if($LASTEXITCODE -ne 0){throw 'Default non-Rust plan preview failed.'}
        $taskDefaultPlan=($taskDefaultPlanOutput -join [Environment]::NewLine)|ConvertFrom-Json
        if($taskDefaultPlan.stages.Count -ne $taskPlan.stages.Count -or @($taskDefaultPlan.stages|Where-Object id -eq 'build-cache-cleanup').Count -or
            (Test-Path -LiteralPath $taskManagedTarget) -ne $taskManagedTargetExisted -or (Test-Path -LiteralPath $taskRun)){throw 'Non-Rust plan preview enabled cleanup or created managed cache/state.'}
    } finally {$env:CARGO_TARGET_DIR=$taskExplicitTarget}
    $null=Invoke-Pipeline 'Plan'
    if(Test-Path -LiteralPath $taskRun){throw 'Plan created run state.'}
    $null=Invoke-Pipeline
    if((Count-Calls) -ne 2 -or (Read-State).status -ne 'passed'){throw 'Initial run failed.'}
    $null=Invoke-Pipeline
    if((Count-Calls) -ne 2 -or (Read-State).stages.payload.status -ne 'reused'){throw 'Unchanged run was repeated.'}
    Write-Host 'PASS: typed child commands, private verbose logs and unchanged reuse.'
    [IO.File]::WriteAllText((Join-Path $taskRoot 'README.md'),'docs only')
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','docs')
    $null=Invoke-Pipeline
    if((Count-Calls) -ne 3 -or (Read-State).stages.checks.status -ne 'reused'){throw 'Documentation invalidated source checks or failed to rebuild exact-commit payload.'}
    [IO.File]::WriteAllText((Join-Path $taskRoot 'target/payload.bin'),'tampered')
    $null=Invoke-Pipeline
    if((Count-Calls) -ne 4){throw 'Tampered artifact was accepted.'}
    Write-Host 'PASS: scoped source evidence survives docs; final payload and tampered artifacts are revalidated.'
    [IO.File]::WriteAllText((Join-Path $taskRoot 'source.txt'),'source 2')
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','source')
    [IO.File]::WriteAllText((Join-Path $taskRoot 'target/fail-checks'),'fail')
    $null=Invoke-Pipeline 'Run' 1
    if((Read-State).stages.Contains('payload')){throw 'Pipeline continued past failure.'}
    $taskFailedDirectory=(Read-State).stages.checks.log_directory
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/fail-checks')
    $null=Invoke-Pipeline
    if((Read-State).status -ne 'passed'){throw 'Failure did not resume.'}
    $taskOldFailure=Get-Content -LiteralPath (Join-Path $taskFailedDirectory 'receipt.json') -Raw | ConvertFrom-Json
    if($taskOldFailure.status -ne 'failed' -or !(Select-String -LiteralPath (Join-Path $taskFailedDirectory 'stderr.log') -Pattern 'Expected synthetic failure' -Quiet)){throw 'Retry erased original failure evidence.'}
    $taskCount=Count-Calls
    $env:AUDIOLIB_PIPELINE_TEST='environment changed'
    $null=Invoke-Pipeline
    if((Count-Calls) -ne ($taskCount+2)){throw 'Environment change reused stale evidence.'}
    Write-Host 'PASS: failure stops dependents; retry and environment invalidation work.'
    [IO.File]::WriteAllText((Join-Path $taskRoot 'source.txt'),'dirty')
    $taskCount=Count-Calls
    $null=Invoke-Pipeline 'Run' 1
    $null=Invoke-Pipeline 'Status'
    if((Count-Calls) -ne $taskCount){throw 'Dirty run or Status executed work.'}
    Write-Host 'PASS: dirty sources rejected; Status is a bounded snapshot without execution.'
    [IO.File]::WriteAllText((Join-Path $taskRoot 'source.txt'),'source 2')
    $taskCount=Count-Calls
    $taskLock=[IO.File]::Open((Join-Path $taskRun '.lock'),[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    try {$null=Invoke-Pipeline 'Run' 1} finally {$taskLock.Dispose()}
    if((Count-Calls) -ne $taskCount -or (Read-State).status -ne 'passed'){throw 'Concurrent run changed accepted state.'}
    $taskLock=[IO.File]::Open((Join-Path $taskRun '.child.lock'),[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    try {$null=Invoke-Pipeline 'Run' 1} finally {$taskLock.Dispose()}
    if((Count-Calls) -ne $taskCount -or (Read-State).status -ne 'passed'){throw 'Retry overlapped a surviving child or changed accepted state.'}
    $env:GH_TOKEN='synthetic-token-never-used-for-network'
    $taskPlan.stages=@(@{id='native';command='git';github_auth=$true;arguments=@('rev-parse','--show-toplevel');input_files=@('target/checks.bin')})
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','native plan')
    $null=Invoke-Pipeline
    $null=Invoke-Pipeline
    if((Read-State).stages.native.status -ne 'reused'){throw 'Native command receipt not reused.'}
    [IO.File]::WriteAllText((Join-Path $taskRoot 'target/checks.bin'),'changed external input')
    $null=Invoke-Pipeline
    if((Read-State).stages.native.status -ne 'passed'){throw 'External input mutation was missed.'}
    $taskPlan.stages[0].arguments=@('not-a-real-git-command')
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','native failure')
    $null=Invoke-Pipeline 'Run' 1
    if((Read-State).status -ne 'failed'){throw 'Native failure was accepted.'}
    foreach($taskPrivateFile in Get-ChildItem -LiteralPath $taskRun -Recurse -File | Where-Object Extension -eq '.json') {
        if(Select-String -LiteralPath $taskPrivateFile.FullName -SimpleMatch 'synthetic-token-never-used-for-network' -Quiet){throw 'Credential leaked into pipeline evidence.'}
    }
    Write-Host 'PASS: concurrent execution excluded; native exit codes and external artifact inputs verified.'
    $taskLogDirectory=(Read-State).stages.native.log_directory
    [IO.File]::WriteAllText((Join-Path $taskLogDirectory 'stdout.log'),('a'*20000))
    [IO.File]::WriteAllText((Join-Path $taskLogDirectory 'stderr.log'),('b'*20000))
    $taskLogOutput=Invoke-Pipeline 'Logs' 0 @('-Stage','native','-MaxCharacters','1024')
    if(($taskLogOutput -join "`n").Length -gt 1024){throw 'A long log line exceeded the character budget.'}
    $taskParameters=@{Selected='${Selected}';Packages='${Packages}'}
    $taskPlan.stages=@(
        @{id='gate';script='worker.ps1';parameters=($taskParameters+@{Name='gate'});reuse='never'},
        @{id='payload';script='worker.ps1';parameters=($taskParameters+@{Name='payload'});outputs=@('target/payload.bin')}
    )
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','transient gate fixture')
    $null=Invoke-Pipeline
    [IO.File]::WriteAllText((Join-Path $taskRoot 'target/fail-gate'),'fail')
    $null=Invoke-Pipeline 'Run' 1
    if(!(Read-State).cache.Contains('payload')){throw 'An early failure erased a valid payload receipt.'}
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/fail-gate')
    $taskCount=Count-Calls
    $null=Invoke-Pipeline
    if((Count-Calls) -ne ($taskCount+1) -or (Read-State).stages.payload.status -ne 'reused'){throw 'Retry repeated a still-valid payload.'}
    $taskCount=Count-Calls
    [Environment]::SetEnvironmentVariable('CXXFLAGS_x86_64_pc_windows_msvc','synthetic compiler configuration')
    $null=Invoke-Pipeline
    if((Count-Calls) -ne ($taskCount+2)){throw 'Target-specific compiler flags did not invalidate the build.'}
    Write-Host 'PASS: long log lines bounded; failed attempts retain unrelated receipts; native compiler changes invalidate reuse.'
    $taskMutator=@'
if(Test-Path -LiteralPath target/move-head){
    Remove-Item -LiteralPath target/move-head
    [IO.File]::WriteAllText((Join-Path (Get-Location) 'README.md'),'concurrent checkout change')
    & git add -- README.md *> $null
    & git commit -qm 'simulated concurrent source change' *> $null
    if($LASTEXITCODE -ne 0){throw 'Fixture mutation failed.'}
}
'fixture-tool 1'
'@
    $taskMutatorPath=Join-Path $taskRoot 'mutator.ps1'
    [IO.File]::WriteAllText($taskMutatorPath,$taskMutator)
    $taskPlan.environment_tools=@($taskMutatorPath)
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','source freshness fixture')
    $null=Invoke-Pipeline
    $taskCount=Count-Calls
    [IO.File]::WriteAllText((Join-Path $taskRoot 'target/move-head'),'change')
    $null=Invoke-Pipeline 'Run' 1
    if((Count-Calls) -ne $taskCount -or (Read-State).status -ne 'failed'){throw 'A changed checkout was accepted using old receipts.'}
    Write-Host 'PASS: source identity rechecked before cached execution; no false passing result after checkout changes.'
    [IO.File]::WriteAllText((Join-Path $taskRoot 'tamper.ps1'),"[IO.File]::WriteAllText((Join-Path (Get-Location) 'target/payload.bin'),'unintended package mutation')")
    $taskPlan.stages=@(
        @{id='build';script='worker.ps1';parameters=($taskParameters+@{Name='payload'});outputs=@('target/payload.bin')},
        @{id='accept';script='tamper.ps1';needs=@('build')},
        @{id='install';script='worker.ps1';parameters=($taskParameters+@{Name='install'});needs=@('accept','build')}
    )
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','upstream mutation fixture')
    $null=Invoke-Pipeline 'Run' 1
    if((Read-State).stages.accept.status -ne 'failed' -or (Read-State).stages.Contains('install') -or (Read-State).cache.Contains('accept')){throw 'Changed accepted dependency reached installation or retained acceptance.'}
    [IO.File]::WriteAllText((Join-Path $taskRoot 'exit.ps1'),'exit 17')
    $taskPlan.stages=@(@{id='exit';script='exit.ps1'})
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','script exit fixture')
    $null=Invoke-Pipeline 'Run' 1
    if((Read-State).status -ne 'failed'){throw 'Nonzero PowerShell script exit was accepted.'}
    Write-Host 'PASS: accepted dependencies cannot be mutated; failed acceptance stops installation; PowerShell exit codes propagate.'

    $taskCompilerProbe=@'
$selection=@{
    rustc=[Environment]::GetEnvironmentVariable('RUSTC')
    wrapper=[Environment]::GetEnvironmentVariable('RUSTC_WRAPPER')
    workspace_wrapper=[Environment]::GetEnvironmentVariable('RUSTC_WORKSPACE_WRAPPER')
}
$selection | ConvertTo-Json -Compress | Set-Content -LiteralPath target/compiler-selection.json -Encoding utf8
'@
    [IO.File]::WriteAllText((Join-Path $taskRoot 'compiler-probe.ps1'),$taskCompilerProbe)
    $taskPlan.environment_tools=@()
    $taskPlan.stages=@(@{id='compiler';script='compiler-probe.ps1';outputs=@('target/compiler-selection.json')})
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','compiler pin fixture')
    $taskPinnedCompiler=Join-Path $taskRoot 'target/rustc fixture'
    $taskOtherCompiler=Join-Path $taskRoot 'target/other rustc fixture'
    [IO.File]::WriteAllText($taskPinnedCompiler,'fixture executable identity')
    [IO.File]::WriteAllText($taskOtherCompiler,'another executable identity')
    $taskCompilerVariables=@('RUSTC','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER')
    $taskSavedCompilerVariables=@{}
    foreach($name in $taskCompilerVariables){
        $taskSavedCompilerVariables[$name]=[Environment]::GetEnvironmentVariable($name)
        [Environment]::SetEnvironmentVariable($name,'ambient compiler fixture')
    }
    try {
        $null=Invoke-Pipeline 'Run' 0 @('-PinnedRustc',$taskPinnedCompiler)
        $selection=Get-Content -LiteralPath (Join-Path $taskRoot 'target/compiler-selection.json') -Raw | ConvertFrom-Json
        if($selection.rustc -cne $taskPinnedCompiler -or $selection.wrapper -cne '' -or $selection.workspace_wrapper -cne ''){
            throw 'The stage did not receive the pinned compiler and explicitly disabled wrappers.'
        }
        $null=Invoke-Pipeline 'Run' 0 @('-PinnedRustc',$taskPinnedCompiler)
        if((Read-State).stages.compiler.status -ne 'reused'){throw 'Identical compiler selection did not reuse stage evidence.'}
        $null=Invoke-Pipeline 'Run' 0 @('-PinnedRustc',$taskOtherCompiler)
        $selection=Get-Content -LiteralPath (Join-Path $taskRoot 'target/compiler-selection.json') -Raw | ConvertFrom-Json
        if((Read-State).stages.compiler.status -ne 'passed' -or $selection.rustc -cne $taskOtherCompiler){
            throw 'Changed compiler selection reused stale stage evidence.'
        }
        if(@($taskCompilerVariables | Where-Object { [Environment]::GetEnvironmentVariable($_) -cne 'ambient compiler fixture' }).Count){
            throw 'Compiler pin modified the caller environment.'
        }
    } finally {
        foreach($name in $taskCompilerVariables){
            if($null -eq $taskSavedCompilerVariables[$name]){[Environment]::SetEnvironmentVariable($name,[NullString]::Value)}
            else {[Environment]::SetEnvironmentVariable($name,$taskSavedCompilerVariables[$name])}
        }
    }
    Write-Host 'PASS: pinned compiler and explicitly empty wrappers reach stage children; changing the pin invalidates reuse.'
    }
    New-Item -ItemType Directory -Path (Join-Path $taskRoot 'target') -Force | Out-Null
    $taskStub=@'
param($Tag,$Profile,[switch]$WithoutAsio,[switch]$SkipBuild,[switch]$SkipArchive,$BinaryDirectory,$Source,$Destination='local_release',$VersionManifest='Cargo.toml',[string[]]$Package,[switch]$Asio,
    $ExpectedCommit,$ReportPath,$BuildReport,[switch]$ValidateRuntime,$SigningIdentity,$OutputDirectory,[switch]$RecordCargoFingerprint,
    $Target,[switch]$BuildValidationFixture,$Action,$Mode,$MaxGiB,$Root,$TargetDirectory)
$ErrorActionPreference='Stop'
$fixtureRoot=[IO.Path]::GetFullPath((Get-Location).ProviderPath)
. (Join-Path $PSScriptRoot 'build-cache.ps1')
$fixtureTarget=Get-AudioLibCanonicalPath (Join-Path $fixtureRoot 'target')
if (!$env:CARGO_TARGET_DIR -or [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR) -cne $fixtureTarget) { throw 'Fake tools require the owned fixture target directory.' }
if ($env:AUDIOLIB_DEFER_BUILD_CLEANUP -ne '1') { throw 'Child stages could prune the parent pipeline cache.' }
if ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT -and
    ($env:TEMP -cne (Join-Path $fixtureTarget 'tmp') -or $env:TMP -cne $env:TEMP)) { throw 'Child stages lost the isolated compiler TEMP/TMP.' }
function Write-FixtureFile([string]$Relative,[string]$Contents) {
    $path=[IO.Path]::GetFullPath($Relative,$fixtureRoot)
    if (!$path.StartsWith($fixtureRoot+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)) { throw 'Fake output escaped the fixture.' }
    New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($path)) -Force | Out-Null
    [IO.File]::WriteAllText($path,$Contents)
}
$scriptName=[IO.Path]::GetFileName($MyInvocation.MyCommand.Path)
@{script=$scriptName;profile=$Profile;without_asio=[bool]$WithoutAsio;asio=[bool]$Asio;skip_archive=[bool]$SkipArchive;packages=@($Package);destination=$Destination;version_manifest=$VersionManifest;
  cargo_fingerprint_logging=[bool]$RecordCargoFingerprint;max_gib=$MaxGiB} | ConvertTo-Json -Compress | Add-Content -LiteralPath (Join-Path $fixtureTarget 'profile-calls.jsonl')
# Model what each real tool produces, independently of the plan's declarations.
switch -Exact ($scriptName) {
    'check-release-licenses.ps1' {
        $requiredProfile = if (Test-Path -LiteralPath (Join-Path $fixtureTarget 'macos-profile')) { 'MacosClient' } else { 'WindowsClient' }
        if ($Profile -cne $requiredProfile -and !($requiredProfile -ceq 'MacosClient' -and $Profile -ceq 'Server' -and $Target -ceq 'aarch64-apple-darwin')) {
            throw 'Wrong license preflight profile.'
        }
        if (Test-Path -LiteralPath (Join-Path $fixtureTarget 'missing-license')) { throw 'Synthetic external notice missing.' }
    }
    'build-release.ps1' {
        Write-FixtureFile 'target/x86_64-pc-windows-msvc/release/AudioLibExplorer.exe' "desktop without_asio=$WithoutAsio"
        Write-FixtureFile 'target/x86_64-pc-windows-msvc/release/AudioLibCli.exe' "cli without_asio=$WithoutAsio"
    }
    'build-macos-client.ps1' {
        $head = & git -C $fixtureRoot rev-parse HEAD
        if ($LASTEXITCODE -ne 0 -or $ExpectedCommit -cne $head) { throw 'Wrong Mac build commit.' }
        $warmMarker = Join-Path $fixtureTarget 'macos-warm-cache'
        $warmed = Test-Path -LiteralPath $warmMarker
        if (!$warmed) { Write-FixtureFile $warmMarker $ExpectedCommit }
        foreach ($binary in 'AudioLibExplorer','AudioLibCli') {
            Write-FixtureFile "target/aarch64-apple-darwin/release/$binary" "synthetic Mac binary $binary"
        }
        $proof = @{commit=$ExpectedCommit;target_directory=$fixtureTarget;warmed=$warmed} | ConvertTo-Json -Compress
        Write-FixtureFile $ReportPath $proof
    }
    'package-macos-client.ps1' {
        $proof = Get-Content -LiteralPath $BuildReport -Raw | ConvertFrom-Json
        if ($Tag -cne 'v0.0.1' -or !$ValidateRuntime -or $SigningIdentity -cne '-' -or $proof.commit -cne $ExpectedCommit -or !$proof.warmed) {
            throw 'Formal Mac packaging did not request native acceptance with fresh proof on the warmed target.'
        }
        if (Test-Path -LiteralPath (Join-Path $fixtureTarget 'fail-macos-package')) { throw 'Synthetic Mac client acceptance failure.' }
        Write-FixtureFile (Join-Path $OutputDirectory 'accepted.fixture') $ExpectedCommit
    }
    'build-server-release.ps1' {
        if ($Target -cne 'aarch64-apple-darwin' -or !$BuildValidationFixture) { throw 'Wrong Mac server build route.' }
        foreach ($binary in 'audiolib-server','audiolib-migrate','search-benchmark') {
            Write-FixtureFile "target/aarch64-apple-darwin/release/$binary" "synthetic Mac binary $binary"
        }
    }
    'package-server.ps1' {
        if ($Tag -cne 'v0.0.1' -or $Target -cne 'aarch64-apple-darwin') { throw 'Wrong Mac server package route.' }
        Write-FixtureFile 'dist/latest/server-macos-arm64/audiolib-server' 'synthetic server'
        foreach ($suffix in '.tar.gz','.tar.gz.sha256','-report.json') {
            Write-FixtureFile "dist/latest/AudioLibServer-v0.0.1-macos-arm64$suffix" 'synthetic server archive evidence'
        }
    }
    'clean-build-artifacts.ps1' {
        if ($Action -cne 'Run' -or $Mode -cne 'Intermediate' -or $TargetDirectory -cne $fixtureTarget -or $Root -cne $fixtureRoot) {
            throw 'Wrong Mac cache cleanup route.'
        }
        $exclusive = Enter-AudioLibBuildLease $Root -Exclusive
        $exclusive.Dispose()
    }
    'package-portable.ps1' {
        if (!$SkipBuild) { throw 'Profile packaging must reuse its build.' }
        Write-FixtureFile 'dist/latest/portable/AudioLibExplorer.exe' ([IO.File]::ReadAllText((Join-Path $fixtureTarget 'x86_64-pc-windows-msvc/release/AudioLibExplorer.exe')))
        Write-FixtureFile 'dist/latest/portable/AudioLibCli.exe' ([IO.File]::ReadAllText((Join-Path $fixtureTarget 'x86_64-pc-windows-msvc/release/AudioLibCli.exe')))
        if ($SkipArchive) { break }
        Write-FixtureFile 'dist/latest/AudioLibExplorer-latest-win-x64-portable.zip' "portable tag=$Tag without_asio=$WithoutAsio"
        $hash=(Get-FileHash -LiteralPath (Join-Path $fixtureRoot 'dist/latest/AudioLibExplorer-latest-win-x64-portable.zip') -Algorithm SHA256).Hash
        Write-FixtureFile 'dist/latest/AudioLibExplorer-latest-win-x64-portable.zip.sha256' ($hash+'  AudioLibExplorer-latest-win-x64-portable.zip')
    }
    'validate-portable.ps1' {
        if ($BinaryDirectory -cne 'dist/latest/portable') { throw 'Profile acceptance selected another payload.' }
        if (Test-Path -LiteralPath (Join-Path $fixtureTarget 'fail-accept')) { throw 'Synthetic acceptance failure.' }
    }
    'install-local-release.ps1' {
        if ($Source -cne 'dist/latest/portable') { throw 'Profile installation selected another payload.' }
        $install=[IO.Path]::GetFullPath($Destination,$fixtureRoot)
        $ownedParent=[IO.Path]::GetDirectoryName($fixtureRoot)
        if (!$install.StartsWith($ownedParent+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($install) -cne 'local_release') { throw 'Fake installation escaped the owned fixture.' }
        if (!(Test-Path -LiteralPath $VersionManifest -PathType Leaf)) { throw 'Profile lost the selected version manifest.' }
        New-Item -ItemType Directory -Path $install -Force | Out-Null
        [IO.File]::WriteAllText((Join-Path $install 'installed.txt'),[IO.File]::ReadAllText((Join-Path $fixtureRoot 'dist/latest/portable/AudioLibExplorer.exe')))
    }
}
'@
    $taskPlan=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'release-plans/windows-client.json') -Raw | ConvertFrom-Json -AsHashtable
    $taskPlan.require_tag=$false; $taskPlan.host='any'; $taskPlan.environment_tools=@()
    [IO.File]::WriteAllText((Join-Path $taskRoot 'Cargo.toml'),"[workspace.package]`nversion = `"0.0.1`"`n")
    New-Item -ItemType Directory -Path (Join-Path $taskRoot 'tools') -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'build-cache.ps1') -Destination (Join-Path $taskRoot 'tools/build-cache.ps1')
    foreach($taskStep in $taskPlan.stages){[IO.File]::WriteAllText((Join-Path $taskRoot $taskStep.script),$taskStub)}
    [IO.File]::WriteAllText((Join-Path $taskRoot 'tools/check-local.ps1'),$taskStub)
    $taskChecksPath=Join-Path $PSScriptRoot 'release-plans/checks.example.json'
    $taskPackageStep=$taskPlan.stages | Where-Object id -eq 'package'
    $taskPackageOutputs=@($taskPackageStep.outputs)
    $taskPackageStep.outputs=@('dist/latest/portable','dist/latest/AudioLibExplorer-${Tag}-win-x64-portable.zip','dist/latest/AudioLibExplorer-${Tag}-win-x64-portable.zip.sha256')
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','incorrect versioned package output fixture')
    $taskProfileRun=$taskRun
    $taskRun=Join-Path $taskRoot '.rust-validation/release-pipeline/incorrect-package-output'
    $taskFailedOutput=Invoke-Pipeline 'Run' 1 @('-ChecksFile',$taskChecksPath)
    $taskFailedState=Read-State
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    if($taskFailedState.stages.package.status -ne 'failed' -or $taskFailedState.stages.Contains('accept') -or $taskFailedState.stages.Contains('install') -or
        ($taskCalls.script -join ',') -cne 'check-release.ps1,check-local.ps1,check-release-licenses.ps1,build-release.ps1,package-portable.ps1' -or
        ($taskFailedOutput -join ' ') -notlike '*Missing stage artifact: dist/latest/AudioLibExplorer-v0.0.1-win-x64-portable.zip*') { throw 'A versioned declaration for the latest-only packager was not rejected before acceptance.' }
    Write-Host 'PASS: actual latest-only package outputs reject an incorrect versioned artifact declaration before acceptance or installation.'
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    $taskRun=$taskProfileRun
    $taskPackageStep.outputs=$taskPackageOutputs
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','real profile routing with declared artifacts and fake tools')
    $null=Invoke-Pipeline 'Run' 0 @('-ChecksFile',$taskChecksPath)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    if(($taskCalls.script -join ',') -cne 'check-release.ps1,check-local.ps1,check-release-licenses.ps1,build-release.ps1,package-portable.ps1,validate-portable.ps1,install-local-release.ps1'){throw 'Actual profile stages ran out of order or were omitted.'}
    if(@($taskCalls | Where-Object script -eq 'check-local.ps1').Count -ne 1 -or !($taskCalls | Where-Object script -eq 'check-local.ps1').asio -or @($taskCalls | Where-Object { $_.script -in @('check-release-licenses.ps1','build-release.ps1','package-portable.ps1','validate-portable.ps1') -and $_.without_asio }).Count){throw 'Default Windows profile selected inconsistent features.'}
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    $null=Invoke-Pipeline 'Run' 0 @('-ChecksFile',$taskChecksPath)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    $taskResumedState=Read-State
    if(($taskCalls.script -join ',') -cne 'check-release-licenses.ps1' -or @('build','package','accept','install' | Where-Object { $taskResumedState.stages[$_].status -ne 'reused' }).Count){throw 'Fresh license preflight unnecessarily invalidated unchanged payload receipts.'}
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    [IO.File]::WriteAllText((Join-Path $taskRoot 'target/missing-license'),'synthetic external change')
    $null=Invoke-Pipeline 'Run' 1 @('-ChecksFile',$taskChecksPath)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    if(($taskCalls.script -join ',') -cne 'check-release-licenses.ps1' -or (Read-State).stages['license-preflight'].status -ne 'failed' -or (Read-State).stages.Contains('build')){throw 'A cached preflight concealed a missing external notice or reached the payload.'}
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/missing-license')
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    $null=Invoke-Pipeline 'Run' 0 @('-ChecksFile',$taskChecksPath)
    $taskResumedState=Read-State
    if(@('build','package','accept','install' | Where-Object { $taskResumedState.stages[$_].status -ne 'reused' }).Count){throw 'A repaired external notice restarted unaffected payload stages.'}
    Write-Host 'PASS: notices rechecked on resume; missing notices stop before build; unchanged and repaired notices reuse payload acceptance.'
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    $taskVariables=Join-Path $taskRoot 'target/without-asio.json'
    [IO.File]::WriteAllText($taskVariables,'{"WithoutAsio":true}')
    $null=Invoke-Pipeline 'Run' 0 @('-ChecksFile',$taskChecksPath,'-VariablesFile',$taskVariables)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    if(($taskCalls.script -join ',') -cne 'check-local.ps1,check-release-licenses.ps1,build-release.ps1,package-portable.ps1,validate-portable.ps1,install-local-release.ps1'){throw 'Feature change repeated unrelated preflight or omitted affected stages.'}
    if(($taskCalls | Where-Object script -eq 'check-local.ps1').asio -or @($taskCalls | Where-Object { $_.script -in @('check-release-licenses.ps1','build-release.ps1','package-portable.ps1','validate-portable.ps1') -and $_.without_asio }).Count -ne 4){throw 'Non-ASIO override did not select one consistent check/build/package/accept configuration.'}
    Write-Host 'PASS: actual Windows plan and checks example route both ASIO selections consistently without Cargo or application execution.'
    # Route only installation to an owned sibling checkout. Its older manifest
    # must remain untouched; selected manifest bytes invalidate only installation.
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    $taskOwnedParent=[IO.Path]::GetDirectoryName($taskRoot)
    $taskOriginalRoot=Join-Path $taskOwnedParent 'original checkout with spaces'
    $taskSelectedManifest=Join-Path $taskOwnedParent 'final manifest with spaces/Cargo.toml'
    $taskSelectedInstall=Join-Path $taskOriginalRoot 'local_release'
    New-Item -ItemType Directory -Path $taskSelectedInstall,([IO.Path]::GetDirectoryName($taskSelectedManifest)) -Force | Out-Null
    [IO.File]::WriteAllText((Join-Path $taskOriginalRoot 'Cargo.toml'),"[workspace.package]`nversion = `"0.0.0`"`n")
    [IO.File]::WriteAllText($taskSelectedManifest,"[workspace.package]`nversion = `"0.0.1`"`n")
    [IO.File]::WriteAllText((Join-Path $taskSelectedInstall 'user-file.keep'),'preserve original installation data')
    @{WithoutAsio=$true;InstallDestination=$taskSelectedInstall;VersionManifest=$taskSelectedManifest} | ConvertTo-Json | Set-Content -LiteralPath $taskVariables -Encoding utf8
    $null=Invoke-Pipeline 'Run' 0 @('-ChecksFile',$taskChecksPath,'-VariablesFile',$taskVariables)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    $taskInstallCall=@($taskCalls|Where-Object script -eq 'install-local-release.ps1')
    if(($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,install-local-release.ps1' -or $taskInstallCall[0].destination -cne $taskSelectedInstall -or $taskInstallCall[0].version_manifest -cne $taskSelectedManifest -or !(Test-Path -LiteralPath (Join-Path $taskSelectedInstall 'installed.txt')) -or @('build','package','accept'|Where-Object{(Read-State).stages[$_].status -ne 'reused'}).Count){throw 'Installation routing restarted payload stages or lost destination/manifest parameters.'}
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    $null=Invoke-Pipeline 'Run' 0 @('-ChecksFile',$taskChecksPath,'-VariablesFile',$taskVariables)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    if(($taskCalls.script -join ',') -cne 'check-release-licenses.ps1' -or (Read-State).stages.install.status -ne 'reused'){throw 'Unchanged selected installation was replayed.'}
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    [IO.File]::AppendAllText($taskSelectedManifest,"# changed manifest identity`n")
    $null=Invoke-Pipeline 'Run' 0 @('-ChecksFile',$taskChecksPath,'-VariablesFile',$taskVariables)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    if(($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,install-local-release.ps1' -or (Read-State).stages.install.status -ne 'passed' -or [IO.File]::ReadAllText((Join-Path $taskSelectedInstall 'user-file.keep')) -cne 'preserve original installation data' -or [IO.File]::ReadAllText((Join-Path $taskOriginalRoot 'Cargo.toml')) -notmatch '0\.0\.0'){throw 'Selected manifest invalidation repeated unrelated work or changed original state.'}
    Write-Host 'PASS: fixed installation and manifest routing reuse payload receipts; manifest identity invalidates only installation; original data survives.'
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    $env:SLINT_EMIT_DEBUG_INFO=if($taskSavedSlint -eq '1'){'0'}else{'1'}
    $null=Invoke-Pipeline 'Run' 0 @('-ChecksFile',$taskChecksPath,'-VariablesFile',$taskVariables)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    if(@($taskCalls).Count -ne 7 -or (Read-State).stages.build.status -ne 'passed'){throw 'Slint build configuration changed without invalidating receipts.'}
    Write-Host 'PASS: Slint build environment changes invalidate the selected configuration.'
    # The local plan has no Git tag gate and no archive output, but must retain
    # acceptance-before-installation and resume only the failed downstream work.
    $taskPlan=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'release-plans/windows-local.json') -Raw | ConvertFrom-Json -AsHashtable
    $taskPlan.host='any'; $taskPlan.environment_tools=@()
    $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
    Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm','local delivery profile')
    $taskRun=Join-Path $taskRoot '.rust-validation/release-pipeline/local-profile'
    $taskLocalVariables=Join-Path $taskRoot 'target/local-without-asio.json'
    [IO.File]::WriteAllText($taskLocalVariables,'{"WithoutAsio":true}')
    foreach ($taskExtra in @(@(), @('-VariablesFile',$taskLocalVariables))) {
        Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
        [IO.File]::WriteAllText((Join-Path $taskRoot 'target/fail-accept'),'fail')
        $null=Invoke-Pipeline 'Run' 1 $taskExtra
        $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
        if (($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,build-release.ps1,package-portable.ps1,validate-portable.ps1' -or
            !($taskCalls | Where-Object script -eq 'package-portable.ps1').skip_archive -or
            @($taskCalls | Where-Object { $_.without_asio -ne [bool]$taskExtra.Count }).Count -or
            (Read-State).stages.Contains('install')) { throw 'Local plan lost selected features, skipped directory-only mode, or installed before acceptance.' }
        Remove-Item -LiteralPath (Join-Path $taskRoot 'target/fail-accept')
        Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
        $null=Invoke-Pipeline 'Run' 0 $taskExtra
        $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
        if (($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,validate-portable.ps1,install-local-release.ps1' -or
            (Read-State).stages.build.status -ne 'reused' -or (Read-State).stages.package.status -ne 'reused' -or
            (Read-State).source_checks -ne 'not-requested') { throw 'Local delivery retry repeated build/package or reported unrequested source checks as passed.' }
    }
    Write-Host 'PASS: local plan routes both feature configurations, gates installation on acceptance and resumes without rebuilding or repackaging.'
    # The local plan must also target the original fixed installation when its
    # accepted source lives in an isolated checkout, without redoing the payload.
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    $null=Invoke-Pipeline 'Run' 0 @('-VariablesFile',$taskVariables)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    $taskInstallCall=@($taskCalls|Where-Object script -eq 'install-local-release.ps1')
    if(($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,install-local-release.ps1' -or
        $taskInstallCall[0].destination -cne $taskSelectedInstall -or $taskInstallCall[0].version_manifest -cne $taskSelectedManifest -or
        @('build','package','accept'|Where-Object{(Read-State).stages[$_].status -ne 'reused'}).Count){throw 'Local plan lost fixed-install routing or repeated accepted payload stages.'}
    Remove-Item -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl')
    [IO.File]::AppendAllText($taskSelectedManifest,"# changed local delivery manifest identity`n")
    $null=Invoke-Pipeline 'Run' 0 @('-VariablesFile',$taskVariables)
    $taskCalls=Get-Content -LiteralPath (Join-Path $taskRoot 'target/profile-calls.jsonl') | ForEach-Object{$_|ConvertFrom-Json}
    if(($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,install-local-release.ps1' -or
        (Read-State).stages.install.status -ne 'passed' -or
        [IO.File]::ReadAllText((Join-Path $taskSelectedInstall 'user-file.keep')) -cne 'preserve original installation data'){throw 'Local manifest identity did not invalidate only installation or original data changed.'}
    Write-Host 'PASS: local delivery routes fixed installation and selected manifest; only installation reruns on routing/manifest changes.'

    $taskAcceptStub=@'
param([string]$Tag,[string]$Target,[string]$ReportPath,[switch]$UseReleaseFixture)
$ErrorActionPreference='Stop'
$reports=Join-Path (Get-Location).ProviderPath '.rust-validation/release-pipeline'
if (!$ReportPath.StartsWith($reports+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase) -or
    [IO.Path]::GetFileName($ReportPath) -cne 'server-validation.json') { throw 'Mock server receipt escaped fixture run.' }
Write-Host 'Synthetic compatibility diagnostics precede the JSON receipt.'
if (Test-Path -LiteralPath target/macos-profile) {
    if ($Target -cne 'aarch64-apple-darwin' -or !$UseReleaseFixture) { throw 'Wrong Mac server acceptance route.' }
    '{"script":"validate-server-package.ps1"}' | Add-Content -LiteralPath target/profile-calls.jsonl
}
if (Test-Path -LiteralPath target/fail-server-accept) { throw 'Synthetic server acceptance failure.' }
$proof=@{success=$true;tag=$Tag;target=$Target;release_fixture=$UseReleaseFixture.IsPresent}
$proof | ConvertTo-Json -Compress | Set-Content -LiteralPath $ReportPath -Encoding utf8
$proof | ConvertTo-Json -Compress
'@

    [IO.File]::WriteAllText((Join-Path $taskRoot 'tools/validate-server-package.ps1'),$taskAcceptStub)
    foreach ($taskServerPlan in @('server.json','server-unix.json')) {
        $taskPlan=Get-Content -LiteralPath (Join-Path $PSScriptRoot "release-plans/$taskServerPlan") -Raw | ConvertFrom-Json -AsHashtable
        $taskPlan.require_tag=$false; $taskPlan.host='any'; $taskPlan.environment_tools=@()
        $taskAccept=$taskPlan.stages | Where-Object id -ceq 'accept'
        $taskExpectReleaseFixture = $taskServerPlan -ceq 'server-unix.json'
        if ($taskExpectReleaseFixture) {
            $taskBuild = $taskPlan.stages | Where-Object id -ceq 'build'
            if ($taskBuild.parameters.BuildValidationFixture -ne $true -or $taskAccept.needs -cnotcontains 'build' -or
                $taskBuild.outputs -cnotcontains '${TargetDirectory}/${Target}/release/search-benchmark') {
                throw 'The Unix plan must build and track the private release fixture before acceptance.'
            }
        }
        # Use actual validator parameters and outputs. Replace upstream work with owned fake files.
        $taskPlan.stages=@(foreach ($dependency in $taskAccept.needs) {
            @{id=$dependency;script='worker.ps1';parameters=@{Name=$dependency;Selected=$false;Packages=@('one','two')};outputs=@("target/$dependency.bin")}
        })+@($taskAccept)
        $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $taskPlanPath -Encoding utf8
        Invoke-FixtureGit @('add','.'); Invoke-FixtureGit @('commit','-qm',"server receipt fixture for $taskServerPlan")
        $taskRun=Join-Path $taskRoot ".rust-validation/release-pipeline/receipt-$($taskPlan.name)"
        $taskReceipt=Join-Path $taskRun 'server-validation.json'
        $taskFailure=Join-Path $taskRoot 'target/fail-server-accept'
        [IO.File]::WriteAllText($taskFailure,'owned synthetic failure')
        $null=Invoke-Pipeline 'Run' 1
        if ((Read-State).stages.accept.status -cne 'failed' -or (Test-Path -LiteralPath $taskReceipt)) {
            throw 'Failed synthetic acceptance exposed a success receipt.'
        }
        Remove-Item -LiteralPath $taskFailure
        foreach ($taskAttempt in 1,2) {
            $null=Invoke-Pipeline 'Run' 0
            $taskProof=Get-Content -LiteralPath $taskReceipt -Raw | ConvertFrom-Json
            $taskServerState=Read-State
            if ($taskProof.success -ne $true -or $taskProof.tag -cne 'v0.0.1' -or $taskProof.target -cne $taskPlan.variables.Target -or
                $taskProof.release_fixture -ne $taskExpectReleaseFixture -or $taskServerState.stages.accept.status -cne 'passed' -or
                @($taskAccept.needs | Where-Object { $taskServerState.stages[$_].status -cne 'reused' }).Count) {
                throw 'Receipt recovery changed upstream work or lost the accepted server identity.'
            }
            if ($taskAttempt -eq 1) { [IO.File]::WriteAllText($taskReceipt,'tampered synthetic receipt') }
        }
        $taskReceiptHash=(Get-FileHash -LiteralPath $taskReceipt -Algorithm SHA256).Hash
        $null=Invoke-Pipeline 'Run' 0
        if ((Read-State).stages.accept.status -cne 'reused' -or
            (Get-FileHash -LiteralPath $taskReceipt -Algorithm SHA256).Hash -cne $taskReceiptHash) {
            throw 'Unchanged acceptance receipt was not reused.'
        }
    }
    Write-Host 'PASS: native server plans write JSON independently of logs, reuse verified receipts, and recover failed or changed receipts without repeating upstream work.'

    foreach ($taskMacScript in 'build-macos-client.ps1','package-macos-client.ps1','build-server-release.ps1','package-server.ps1','clean-build-artifacts.ps1') {
        [IO.File]::WriteAllText((Join-Path $taskRoot "tools/$taskMacScript"),$taskStub)
    }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'build-macos-client-pipeline.ps1') -Destination (Join-Path $taskRoot 'tools/build-macos-client-pipeline.ps1')
    $taskMacTarget = Join-Path $taskRoot 'target'
    [IO.File]::WriteAllText((Join-Path $taskMacTarget 'macos-profile'),'Mac client fixture')
    $taskMacPlans = @{}
    foreach ($taskMacProfile in 'macos-client-beta','macos-client','macos-release') {
        $taskPlan = Get-Content -LiteralPath (Join-Path $PSScriptRoot "release-plans/$taskMacProfile.json") -Raw | ConvertFrom-Json -AsHashtable
        if ($taskPlan.host -cne 'macos' -or $taskPlan.require_tag -ne ($taskMacProfile -cne 'macos-client-beta')) {
            throw 'Mac plan lost the native host or tagged formal gate.'
        }
        $taskPlan.host = 'any'
        $taskPlan.environment_tools = @()
        $taskMacPlans[$taskMacProfile] = $taskPlan
        $taskPlan | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath (Join-Path $taskMacTarget "$taskMacProfile.json") -Encoding utf8
    }
    Invoke-FixtureGit @('add','tools')
    Invoke-FixtureGit @('commit','-qm','Mac client route fixture')
    $taskBetaCommit = & git -C $taskRoot rev-parse HEAD
    $taskBetaTree = & git -C $taskRoot rev-parse 'HEAD^{tree}'
    $taskRun = Join-Path $taskRoot '.rust-validation/release-pipeline/macos-client-beta'
    $taskBetaProofPath = Join-Path $taskRun 'build.json'
    $taskPlanPath = Join-Path $taskMacTarget 'macos-client-beta.json'
    $taskPlan = $taskMacPlans['macos-client-beta']
    # Invoke-Pipeline passes the same explicit cleanup opt-out as the Beta runbook.
    $null = Invoke-Pipeline
    $taskBetaState = Read-State
    $taskBetaProof = Get-Content -LiteralPath $taskBetaProofPath -Raw | ConvertFrom-Json
    if (($taskBetaState.stages.Keys -join ',') -cne 'preflight,license-preflight,build' -or
        $taskBetaState.stages.build.status -cne 'passed' -or $taskBetaProof.commit -cne $taskBetaCommit -or $taskBetaProof.warmed -or
        [IO.File]::ReadAllText((Join-Path $taskMacTarget 'macos-warm-cache')) -cne $taskBetaCommit) {
        throw 'Beta route did not retain the cache and exact candidate build proof.'
    }
    $taskBetaProofHash = (Get-FileHash -LiteralPath $taskBetaProofPath).Hash
    Invoke-FixtureGit @('commit','--allow-empty','-qm','Same-tree formal Mac identity')
    Invoke-FixtureGit @('tag','v0.0.1')
    $taskFinalCommit = & git -C $taskRoot rev-parse HEAD
    if ($taskFinalCommit -ceq $taskBetaCommit -or (& git -C $taskRoot rev-parse 'HEAD^{tree}') -cne $taskBetaTree) { throw 'Expected distinct commits with equal trees.' }
    $taskRun = Join-Path $taskRoot '.rust-validation/release-pipeline/macos-client'
    $taskPlanPath = Join-Path $taskMacTarget 'macos-client.json'
    $taskPlan = $taskMacPlans['macos-client']
    $null = Invoke-Pipeline
    $taskFinalState = Read-State
    $taskFinalProof = Get-Content -LiteralPath (Join-Path $taskRun 'build.json') -Raw | ConvertFrom-Json
    if ($taskFinalProof.commit -cne $taskFinalCommit -or !$taskFinalProof.warmed -or $taskFinalProof.target_directory -cne $taskBetaProof.target_directory -or
        $taskFinalState.stages.build.status -cne 'passed' -or $taskFinalState.stages.'package-accept'.status -cne 'passed' -or
        [IO.File]::ReadAllText((Join-Path $taskRun 'artifacts/accepted.fixture')) -cne $taskFinalCommit -or
        (Get-FileHash -LiteralPath $taskBetaProofPath).Hash -cne $taskBetaProofHash) {
        throw 'Tagged formal plan lost its separate build proof or package acceptance on the warmed target.'
    }
    Write-Host 'PASS: native Mac Beta prewarming retains its target and proof; the same-tree formal tag gets fresh build proof and package acceptance.'

    $taskRun = Join-Path $taskRoot '.rust-validation/release-pipeline/macos-release'
    $taskPlanPath = Join-Path $taskMacTarget 'macos-release.json'
    $taskPlan = $taskMacPlans['macos-release']
    $taskCallsPath = Join-Path $taskMacTarget 'profile-calls.jsonl'
    [IO.File]::WriteAllText($taskCallsPath, '')
    $taskPreview = Invoke-Pipeline 'Plan' -WithCleanup | ConvertFrom-Json
    if (($taskPreview.stages.id -join ',') -cne 'preflight,license-preflight,build,package-accept,server-license-preflight,server-build,server-package,server-accept,build-cache-cleanup' -or
        (Test-Path -LiteralPath $taskRun)) { throw 'Mac release preview lost the formal order or started work.' }
    $taskClientFailure = Join-Path $taskMacTarget 'fail-macos-package'
    $taskServerFailure = Join-Path $taskMacTarget 'fail-server-accept'
    [IO.File]::WriteAllText($taskClientFailure, 'synthetic failure')
    $null = Invoke-Pipeline 'Run' 1 -WithCleanup
    $taskCalls = Get-Content -LiteralPath $taskCallsPath | ForEach-Object { $_ | ConvertFrom-Json }
    if (($taskCalls.script -join ',') -cne 'check-release.ps1,check-release-licenses.ps1,build-macos-client.ps1,package-macos-client.ps1' -or
        !$taskCalls[2].cargo_fingerprint_logging -or
        (Read-State).stages.'package-accept'.status -cne 'failed') {
        throw 'Failed client acceptance reached the server/cleanup or dropped fingerprint logging.'
    }
    Remove-Item -LiteralPath $taskClientFailure
    [IO.File]::WriteAllText($taskServerFailure, 'synthetic failure')
    [IO.File]::WriteAllText($taskCallsPath, '')
    $null = Invoke-Pipeline 'Run' 1 -WithCleanup
    $taskCalls = Get-Content -LiteralPath $taskCallsPath | ForEach-Object { $_ | ConvertFrom-Json }
    if (($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,package-macos-client.ps1,check-release-licenses.ps1,build-server-release.ps1,package-server.ps1,validate-server-package.ps1' -or
        $taskCalls[0].profile -cne 'MacosClient' -or $taskCalls[2].profile -cne 'Server' -or
        (Read-State).stages.'server-accept'.status -cne 'failed') {
        throw 'Mac retry rebuilt the client, changed delivery order, or cleaned after failed server acceptance.'
    }
    $taskMacBuildProofHash = (Get-FileHash -LiteralPath (Join-Path $taskRun 'build.json')).Hash
    Remove-Item -LiteralPath $taskServerFailure
    [IO.File]::WriteAllText($taskCallsPath, '')
    $null = Invoke-Pipeline 'Run' -WithCleanup
    $taskCalls = Get-Content -LiteralPath $taskCallsPath | ForEach-Object { $_ | ConvertFrom-Json }
    if (($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,check-release-licenses.ps1,validate-server-package.ps1,clean-build-artifacts.ps1' -or
        $taskCalls[-1].max_gib -ne 8 -or (Read-State).stages.'build-cache-cleanup'.status -cne 'passed' -or
        (Get-FileHash -LiteralPath (Join-Path $taskRun 'build.json')).Hash -cne $taskMacBuildProofHash) {
        throw 'Mac server retry repeated an accepted stage, or changed the final 8 GiB maintenance.'
    }
    [IO.File]::WriteAllText($taskCallsPath, '')
    $null = Invoke-Pipeline 'Run' -WithCleanup
    $taskCalls = Get-Content -LiteralPath $taskCallsPath | ForEach-Object { $_ | ConvertFrom-Json }
    if (($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,check-release-licenses.ps1' -or
        (Read-State).stages.'build-cache-cleanup'.status -cne 'reused') { throw 'Unchanged Mac retry repeated delivery or cleanup.' }

    [IO.File]::WriteAllText($taskCallsPath, '')
    $null = Invoke-Pipeline 'Run' 0 @('-BuildCacheLimitGiB','6.5') -WithCleanup
    $taskCalls = Get-Content -LiteralPath $taskCallsPath | ForEach-Object { $_ | ConvertFrom-Json }
    if (($taskCalls.script -join ',') -cne 'check-release-licenses.ps1,check-release-licenses.ps1,clean-build-artifacts.ps1' -or
        $taskCalls[-1].max_gib -ne 6.5) { throw 'Explicit CLI cache budget did not override only the plan default.' }
    Write-Host 'PASS: formal Mac client acceptance gates server work, native fingerprint logging is forwarded, and resumed delivery cleans once at the selected budget.'
} finally {
    [Environment]::SetEnvironmentVariable('AUDIOLIB_PIPELINE_TEST',$taskSaved)
    $env:GH_TOKEN=$taskSavedGhToken
    [Environment]::SetEnvironmentVariable('CXXFLAGS_x86_64_pc_windows_msvc',$taskSavedNativeFlags)
    $env:SLINT_EMIT_DEBUG_INFO=$taskSavedSlint
    $env:CARGO_TARGET_DIR=$taskSavedTarget
    $env:GIT_CONFIG_COUNT=$taskSavedGitCount
    [Environment]::SetEnvironmentVariable(('GIT_CONFIG_KEY_'+$taskGitIndex),$null)
    [Environment]::SetEnvironmentVariable(('GIT_CONFIG_VALUE_'+$taskGitIndex),$null)
}
Write-Host "Release pipeline synthetic regressions passed (scope=$Scope). Evidence: $taskRoot"
