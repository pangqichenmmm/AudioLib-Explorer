# tools/release-cargo-compiler.ps1
# Validate compiler selection from the Cargo working directory without building.
function Assert-AudioLibCargoCompilerPolicy {
    $selectors = @('RUSTC', 'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER',
        'CARGO_BUILD_RUSTC', 'CARGO_BUILD_RUSTC_WRAPPER', 'CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER')
    foreach ($selector in $selectors) {
        if ($null -ne [Environment]::GetEnvironmentVariable($selector)) {
            throw "AMD64 compiler environment override $selector must be unset."
        }
    }

    # Cargo loads its full config hierarchy (including includes) for locate-project
    # without running a compiler. A configured key cannot merge with both a list
    # and a table, even if the configured value has an invalid type for this key.
    $keys = @('build.rustc', 'build.rustc-wrapper', 'build.rustc-workspace-wrapper')
    $keys += $selectors | ForEach-Object { "env.$_" }
    $PSNativeCommandUseErrorActionPreference = $false
    foreach ($probe in '=[true]', '.audiolib-probe=false') {
        $arguments = @('locate-project', '--message-format', 'plain', '--offline')
        foreach ($key in $keys) { $arguments += @('--config', ($key + $probe)) }
        $null = & cargo @arguments 2>&1
        if ($LASTEXITCODE -ne 0) {
            throw 'AMD64 Cargo compiler configuration must leave rustc and both wrappers unset. Check Cargo config files and their includes.'
        }
    }
}
