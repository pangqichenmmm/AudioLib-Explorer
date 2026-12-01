# tools/server-release-flags.ps1
# Compute the exact server builder inputs for preflight and compilation.
function Get-AudioLibServerReleaseFlags([string]$Root, [string]$Target) {
    $isWindowsTarget = $Target -ceq 'x86_64-pc-windows-msvc'
    $encodedFlags = $env:CARGO_ENCODED_RUSTFLAGS
    $nativeFlagKey = 'CXXFLAGS_' + $Target
    $flagSeparator = [char]31
    $releaseFlags = [Collections.Generic.List[string]]::new()
    if ($encodedFlags) {
        foreach ($flag in $encodedFlags.Split($flagSeparator)) {
            $releaseFlags.Add($flag)
        }
    } elseif ($env:RUSTFLAGS) {
        # Cargo also splits unencoded RUSTFLAGS on whitespace. Callers with a flag
        # containing spaces must use CARGO_ENCODED_RUSTFLAGS instead.
        foreach ($flag in ($env:RUSTFLAGS -split '\s+' | Where-Object { $_ })) {
            $releaseFlags.Add($flag)
        }
    }
    if ($isWindowsTarget) {
        # CARGO_ENCODED_RUSTFLAGS replaces .cargo/config.toml target rustflags; keep the
        # workspace's static MSVC CRT, matching tools/build-release.ps1.
        $releaseFlags.Insert(0, 'target-feature=+crt-static')
        $releaseFlags.Insert(0, '-C')
    } elseif (@($releaseFlags | Where-Object { $_.Contains('+crt-static') }).Count) {
        throw 'GNU Linux and macOS server releases must not enable +crt-static.'
    }

    $userProfile = if ($env:USERPROFILE) {
        $env:USERPROFILE
    } elseif ($env:HOME) {
        $env:HOME
    } else {
        [Environment]::GetFolderPath([Environment+SpecialFolder]::UserProfile)
    }
    if (!$userProfile) { throw 'Could not determine the native user home for path remapping.' }
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $userProfile '.cargo' }
    $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $userProfile '.rustup' }
    $targetDirectory = Get-AudioLibTargetDirectory $Root
    $pathMappings = [Collections.Generic.Dictionary[string, string]]::new([StringComparer]::Ordinal)
    $pathMappings[[IO.Path]::GetFullPath($Root)] = '/audiolib/source'
    $pathMappings[[IO.Path]::GetFullPath($userProfile, $Root)] = '/audiolib/user'
    $pathMappings[[IO.Path]::GetFullPath($cargoHome, $Root)] = '/audiolib/cargo'
    $pathMappings[[IO.Path]::GetFullPath($rustupHome, $Root)] = '/audiolib/rustup'
    $pathMappings[[IO.Path]::GetFullPath($targetDirectory, $Root)] = '/audiolib/build'
    if ($isWindowsTarget) {
        # A mapped network drive also embeds its UNC root (same as build-release.ps1).
        $workspaceDrive = Get-PSDrive -Name ([IO.Path]::GetPathRoot($Root).TrimEnd(':', '\')) -ErrorAction SilentlyContinue
        if ($workspaceDrive -and $workspaceDrive.DisplayRoot) {
            $pathMappings[$workspaceDrive.DisplayRoot.TrimEnd('\') + '\' + $Root.Substring(3)] = '/audiolib/source'
        }
    }

    # Each remap is one encoded Rust argument, including when a source directory has
    # spaces. Native cc-rs flags use its shell parser and quoted individual arguments.
    function ConvertTo-NativeFlag([string]$Flag) {
        $quote = [string][char]39
        $escapedQuote = $quote + [char]34 + $quote + [char]34 + $quote
        return $quote + $Flag.Replace($quote, $escapedQuote) + $quote
    }
    $nativeFlags = [Collections.Generic.List[string]]::new()
    $nativeFlags.Add($(if ($isWindowsTarget) { '/DNDEBUG' } else { '-DNDEBUG' }))
    foreach ($sourcePrefix in ($pathMappings.Keys | Sort-Object Length -Descending)) {
        $releaseFlags.Add('--remap-path-prefix=' + $sourcePrefix + '=' + $pathMappings[$sourcePrefix])
        if ($isWindowsTarget) {
            $releaseFlags.Add('--remap-path-prefix=' + $sourcePrefix.Replace('\', '/') + '=' + $pathMappings[$sourcePrefix])
            continue
        }
        $nativeFlags.Add('-ffile-prefix-map=' + $sourcePrefix + '=' + $pathMappings[$sourcePrefix])
    }
    $quotedNativeFlags = @($nativeFlags | ForEach-Object { ConvertTo-NativeFlag $_ }) -join ' '
    $combinedNativeFlags = ([Environment]::GetEnvironmentVariable($nativeFlagKey) + ' ' + $quotedNativeFlags).Trim()
    return [ordered]@{rust_flags=$releaseFlags.ToArray(); native_flags=$combinedNativeFlags}
}
