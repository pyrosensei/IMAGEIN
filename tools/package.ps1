# Stage a local preview only. Do not publish, tag or modify archived builds.
$ErrorActionPreference = "Stop"
$manifest = cargo metadata --locked --offline --format-version 1 --no-deps | ConvertFrom-Json
if ($LASTEXITCODE) { throw "Cannot read Cargo metadata" }
$package = $manifest.packages | Where-Object Name -EQ "imagein"
if (!$package -or $package.targets.name -cnotcontains "IMAGEIN") { throw "Expected the IMAGEIN binary" }
$version = $package.version
cargo build --release --locked --bin IMAGEIN
if ($LASTEXITCODE) { throw "Build failed" }

$stage = (New-Item -ItemType Directory -Path "dist\IMAGEIN-$version").FullName
$exe = Join-Path $stage 'IMAGEIN.exe'
Copy-Item -LiteralPath target\release\IMAGEIN.exe -Destination $exe
$sysroot = rustc --print sysroot
$rust = Join-Path $stage 'Rust-library-notices.html'
Copy-Item -LiteralPath "$sysroot\share\doc\rust\COPYRIGHT-library.html" -Destination $rust
$portable = Join-Path $stage "IMAGEIN-$version-windows-x64.zip"
$source = Join-Path $stage "IMAGEIN-$version-source.zip"
$readme = Join-Path $stage 'START-HERE.txt'
@"
IMAGEIN $version | Local Windows x64 development build

Resize and compress images for upload. Check your form's format, lower bound,
pixel dimensions and readability separately. No upload or acceptance check.
To remove IMAGEIN, first remove its optional Explorer command in the app
if enabled, then quit and delete the extracted folder. Keep saved images.
Unsigned development preview. See LICENSE and third-party notices.
"@ | Set-Content -LiteralPath $readme -Encoding utf8
Compress-Archive -LiteralPath $exe,$readme,$rust,LICENSE,CREDITS.md,THIRD-PARTY.txt -DestinationPath $portable
Compress-Archive -LiteralPath .cargo,.gitignore,build.rs,Cargo.toml,Cargo.lock,src,tools,examples,docs,README.md,LICENSE,CREDITS.md,THIRD-PARTY.txt -DestinationPath $source
$checksums = Join-Path $stage 'SHA256SUMS.txt'
Get-FileHash -Algorithm SHA256 -LiteralPath $exe,$portable,$source | ForEach-Object {
    "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))"
} | Set-Content -LiteralPath $checksums -Encoding ascii
Get-Content -LiteralPath $checksums
