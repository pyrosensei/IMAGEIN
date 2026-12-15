#requires -Version 7.0
# Create a fresh unsigned sparse package outside the immutable stage.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Stage,
    [Parameter(Mandatory)][string]$MakeAppx
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Stage).Path
$tool = (Get-Item -LiteralPath $MakeAppx).FullName
if ([IO.Path]::GetFileName($tool) -ine 'makeappx.exe') { throw 'Specify the Windows SDK MakeAppx.exe.' }
& "$PSScriptRoot/verify.ps1" -Stage $root
$inputDir = Join-Path $root 'package'
$files = @(Get-ChildItem -LiteralPath $inputDir -Recurse -File -Force)
. "$PSScriptRoot/assets.ps1"
if ($files.Count -ne (1 + (Get-ImageinLogoSizes).Count)) { throw 'Expected just the manifest and the verified logo set.' }
$dest = Join-Path (Split-Path -Parent $root) ("IMAGEIN-" + [guid]::NewGuid().ToString('N') + ".msix")
# /nv permits references to the external EXE and DLL in an identity package.
& $tool pack /d $inputDir /nv /p $dest /no
if ($LASTEXITCODE -ne 0) { throw "MakeAppx failed with code $LASTEXITCODE." }
$archive = [IO.Compression.ZipFile]::OpenRead($dest)
try {
    foreach ($file in $files) {
        $entry = $archive.GetEntry([IO.Path]::GetRelativePath($inputDir,$file.FullName).Replace('\','/'))
        if (!$entry) { throw "Package missing $($file.Name)" }
        $stream = $entry.Open()
        try { $actual = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
        finally { $stream.Dispose() }
        if ($actual -ne (Get-FileHash -LiteralPath $file.FullName).Hash) { throw "Changed data for $($file.Name)" }
    }
} finally { $archive.Dispose() }
Get-FileHash -LiteralPath $dest | Format-List Path,Hash
