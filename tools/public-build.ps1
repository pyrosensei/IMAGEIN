#requires -Version 7.0
# Dot-source from a release script. Keep the Windows GNU link flags in .cargo/config.toml.
function Invoke-ImageinBuild {
    param([switch]$Store, [switch]$Test)
    $flavor = if ($Store) { 'store' } else { 'github' }
    $target = "target/public-$flavor"
    if ($env:RUSTFLAGS -or $env:CARGO_ENCODED_RUSTFLAGS) { throw 'Clear custom Rust flags for a release build.' }
    $saved = $env:IMAGEIN_STORE, $env:IMAGEIN_CHANNEL, $env:IMAGEIN_MODERN, $env:CFLAGS
    try {
        $env:IMAGEIN_STORE = if ($Store) { '1' } else { '0' }
        $env:IMAGEIN_MODERN = '0'
        $env:IMAGEIN_CHANNEL = 'preview'
        $roots = @($HOME, $env:CARGO_HOME, $PWD.Path, $env:RUSTUP_HOME) |
            Where-Object { $_ } | Select-Object -Unique
        $options = @()
        foreach ($root in $roots) {
            $path = [IO.Path]::GetFullPath($root)
            if ($path.Contains("'")) { throw 'Use a release build path without single quotes.' }
            $options += '--config', "target.x86_64-pc-windows-gnu.rustflags=['--remap-path-prefix=$path=/imagein']"
            $env:CFLAGS += " -ffile-prefix-map=""$path=/imagein"""
        }
        $common = @('--release','--locked','--offline','--target-dir',$target)
        if ($Test) {
            cargo @options test @common
            if ($LASTEXITCODE) { throw 'Public release tests failed.' }
        }
        cargo @options build @common --bin IMAGEIN
        if ($LASTEXITCODE) { throw 'Release build failed.' }
        $artifacts = @("IMAGEIN.exe")
        if ($Store) {
            cargo @options build @common --manifest-path explorer/Cargo.toml
            if ($LASTEXITCODE) { throw 'Store Explorer command build failed.' }
            $artifacts += 'imagein_explorer.dll'
        }
        foreach ($name in $artifacts) {
            Assert-ImageinPublicBinary "$PWD/$target/release/$name"
        }
    } finally {
        $env:IMAGEIN_STORE, $env:IMAGEIN_CHANNEL, $env:IMAGEIN_MODERN, $env:CFLAGS = $saved
    }
}

function Assert-ImageinPublicBinary([string]$Path) {
    $binary = [IO.File]::ReadAllBytes($Path)
    foreach ($encoding in [Text.Encoding]::UTF8,[Text.Encoding]::Unicode) {
        $plain = $encoding.GetString($binary)
        if ($plain -match '(?i)[a-z]:[\\/]Users[\\/]') { throw "Local user path in $Path" }
    }
}
