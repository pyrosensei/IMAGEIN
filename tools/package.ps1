#requires -Version 7.0
# Run from the clean repository root. Stages a stable release without publishing or tagging.
$ErrorActionPreference = "Stop"
. "$PSScriptRoot/public-build.ps1"
$changes = git status --porcelain --untracked-files=normal
if ($LASTEXITCODE -or $changes) { throw "Commit the intended release files before packaging." }
$commit = git rev-parse HEAD
if ($LASTEXITCODE) { throw 'Missing Git revision.' }
$manifest = cargo metadata --locked --offline --format-version 1 --no-deps | ConvertFrom-Json
if ($LASTEXITCODE) { throw "Cannot read Cargo metadata" }
$package = $manifest.packages | Where-Object Name -EQ "imagein"
if (!$package -or $package.targets.name -cnotcontains "IMAGEIN") { throw "Expected the IMAGEIN binary" }
$version = $package.version
Invoke-ImageinBuild -Test
$changes = git status --porcelain --untracked-files=normal
if ($LASTEXITCODE -or $changes -or (git rev-parse HEAD) -ne $commit) { throw "Source changed during build." }

$stage = (New-Item -ItemType Directory -Path "dist\IMAGEIN-$version").FullName
$exe = Join-Path $stage 'IMAGEIN.exe'
Copy-Item -LiteralPath target\public-github\release\IMAGEIN.exe -Destination $exe
$sysroot = rustc --print sysroot
$rust = Join-Path $stage 'Rust-library-notices.html'
Copy-Item -LiteralPath "$sysroot\share\doc\rust\COPYRIGHT-library.html" -Destination $rust
$portable = Join-Path $stage "IMAGEIN-$version-windows-x64.zip"
$source = Join-Path $stage "IMAGEIN-$version-source.zip"
$readme = Join-Path $stage 'START-HERE.txt'
@"
IMAGEIN $version | Windows x64 | $commit
https://github.com/pyrosensei/IMAGEIN/releases/tag/v$version

Extract this ZIP to a folder you want to keep. Launch IMAGEIN.exe.
This executable is unsigned and Windows may display a publisher warning.

On first normal launch IMAGEIN starts a tray icon and enables Start with
Windows for your account. Uncheck Start with Windows in the tray menu
to opt out. Exit tray closes the tray for this session.

For no tray or startup changes, run IMAGEIN.exe --portable
For no network checks either, run IMAGEIN.exe --offline --portable
The app checks GitHub for newer stable releases on launch, at most daily.
GitHub receives ordinary connection information. Images stay on your PC.
You can turn off automatic checks in IMAGEIN. Updates are installed manually.

For right-click access, open the full editor and choose File Explorer.
On Windows 11 the optional classic command is under Show more options.
The first-level Windows 11 command requires a separately registered package.

Resize and compress images for upload. Check your form's format, lower bound,
pixel dimensions and readability separately. No upload or acceptance check.
To update, close the editors and exit the tray, then extract the new build
to the same folder. Re-add the classic command if you previously enabled it.
To uninstall, remove the classic command, uncheck Start with Windows, exit
the tray, close editors and remove the extracted program files. Keep your
images. See LICENSE and the third-party notices.
"@ | Set-Content -LiteralPath $readme -Encoding utf8
Compress-Archive -LiteralPath $exe,$readme,$rust,LICENSE,CREDITS.md,THIRD-PARTY.txt -DestinationPath $portable
git archive --format=zip "--prefix=IMAGEIN-$version/" "--output=$source" $commit
if ($LASTEXITCODE) { throw 'Source archive failed.' }
$checksums = Join-Path $stage 'SHA256SUMS.txt'
Get-FileHash -Algorithm SHA256 -LiteralPath $exe,$portable,$source | ForEach-Object {
    "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))"
} | Set-Content -LiteralPath $checksums -Encoding ascii
Get-Content -LiteralPath $checksums
