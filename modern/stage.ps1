#requires -Version 7.0
# Build without touching the default portable target. No deployment or signing.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$previous = $env:IMAGEIN_MODERN
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $env:IMAGEIN_MODERN = '1'
    $events = cargo build --bin IMAGEIN --release --locked --offline --target-dir target/modern --message-format=json-render-diagnostics
    if ($LASTEXITCODE) { throw 'Modern IMAGEIN build failed.' }
    $build = $events | ForEach-Object { ConvertFrom-Json -InputObject $_ } |
        Where-Object { $_.reason -eq 'build-script-executed' -and (Test-Path -LiteralPath (Join-Path $_.out_dir 'IMAGEIN.manifest')) } |
        Select-Object -Last 1
    if (!$build.out_dir) { throw 'Cannot find the IMAGEIN build resource directory.' }
    cargo build --manifest-path explorer/Cargo.toml --target-dir target/explorer --release --locked --offline
    if ($LASTEXITCODE) { throw 'Explorer command build failed.' }

    $stage = New-Item -ItemType Directory -Path ('target/modern/stage-' + [guid]::NewGuid().ToString('N'))
    $external = New-Item -ItemType Directory -Path (Join-Path $stage.FullName 'external')
    $package = New-Item -ItemType Directory -Path (Join-Path $stage.FullName 'package')
    $assets = New-Item -ItemType Directory -Path (Join-Path $package.FullName 'Assets')
    Copy-Item -LiteralPath target/modern/release/IMAGEIN.exe,target/explorer/release/imagein_explorer.dll -Destination $external.FullName
    Copy-Item -LiteralPath modern/AppxManifest.xml -Destination $package.FullName
    # Each ICO contains one exact-size rendering of build.rs's own check mark.
    . "$PSScriptRoot/assets.ps1"
    foreach ($entry in (Get-ImageinLogoSizes).GetEnumerator()) {
        $size = $entry.Value
        $name = $entry.Key
        $icon = [Drawing.Icon]::new((Join-Path $build.out_dir "logo-$size.ico"))
        try {
            $bitmap = $icon.ToBitmap()
            try { $bitmap.Save((Join-Path $assets.FullName $name), [Drawing.Imaging.ImageFormat]::Png) }
            finally { $bitmap.Dispose() }
        } finally { $icon.Dispose() }
    }
    Copy-Item -LiteralPath $assets.FullName -Destination (Join-Path $external.FullName 'Assets') -Recurse
    & "$PSScriptRoot/verify.ps1" -Stage $stage.FullName
    Write-Output $stage.FullName
} finally {
    $env:IMAGEIN_MODERN = $previous
    Pop-Location
}
