# Build a local preview only. Does not publish, push or tag anything.
$ErrorActionPreference="Stop"
cargo build --release --locked
if($LASTEXITCODE){throw 'Build failed'}
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item -LiteralPath target\release\fits.exe -Destination dist\Fits.exe
$sysroot=rustc --print sysroot
Copy-Item -LiteralPath "$sysroot\share\doc\rust\COPYRIGHT-library.html" -Destination dist\Rust-library-notices.html
$portable="dist\Fits-0.1.0-windows-x64.zip"
$source="dist\Fits-0.1.0-source.zip"
@"
Fits 0.1.0 • Local Windows x64 preview

Double-click Fits.exe. Drop a JPEG or PNG. Type a maximum in whole decimal KB.
Inspect the copy at 100%. Save under a fresh name and copy the verified path.
Only the maximum is checked. Check the form's minimum and dimensions yourself.
To remove Fits, quit and delete the extracted folder. Keep your exported copies.
Unsigned. Project owner and license pending. No public release authorized.
"@ | Set-Content dist\START-HERE.txt -Encoding utf8
Compress-Archive -LiteralPath dist\Fits.exe,dist\START-HERE.txt,dist\Rust-library-notices.html,CREDITS.md,THIRD-PARTY.txt -DestinationPath $portable -Force
Compress-Archive -LiteralPath .cargo,.gitignore,Cargo.toml,Cargo.lock,src,tools,examples,docs,README.md,CREDITS.md,THIRD-PARTY.txt -DestinationPath $source -Force
Get-FileHash -Algorithm SHA256 -LiteralPath dist\Fits.exe,$portable,$source | ForEach-Object {
    "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))"
} | Set-Content dist\SHA256SUMS.txt -Encoding ascii
Get-Content dist\SHA256SUMS.txt
