#requires -Version 7.0
# Local full-package build only. No signing, registration, submission or account changes.
[CmdletBinding(DefaultParameterSetName='Prototype')]
param(
    [Parameter(Mandatory)][string]$Stage,
    [Parameter(Mandatory)][string]$MakeAppx,
    [Parameter(Mandatory,ParameterSetName='Prototype')][switch]$Prototype,
    [Parameter(Mandatory,ParameterSetName='Identity')][string]$IdentityName,
    [Parameter(Mandatory,ParameterSetName='Identity')][string]$Publisher,
    [Parameter(Mandatory,ParameterSetName='Identity')][string]$PublisherDisplayName
)
$ErrorActionPreference = 'Stop'
$stagePath = (Resolve-Path -LiteralPath $Stage).Path
$sdk = (Get-Item -LiteralPath $MakeAppx).FullName
if ([IO.Path]::GetFileName($sdk) -ine 'makeappx.exe') { throw 'Use Windows SDK MakeAppx.exe.' }
if ($Prototype) {
    $IdentityName = 'IMAGEIN.StorePrototype'
    $Publisher = 'CN=IMAGEIN Store Prototype'
    $PublisherDisplayName = 'IMAGEIN Store Prototype'
}
Push-Location "$PSScriptRoot/.."
try {
    . "$PSScriptRoot/public-build.ps1"
    & ./modern/verify.ps1 -Stage $stagePath
    Invoke-ImageinBuild -Store
    $source = Join-Path $stagePath 'package'
    [xml]$doc = Get-Content -LiteralPath ./modern/AppxManifest.xml -Raw
    $pkg = $doc.Package
    $pkg.Identity.SetAttribute('Name', $IdentityName)
    $pkg.Identity.SetAttribute('Publisher', $Publisher)
    $pkg.Properties.PublisherDisplayName = $PublisherDisplayName
    $app = $pkg.Applications.Application
    $app.SetAttribute('RuntimeBehavior', $doc.DocumentElement.GetNamespaceOfPrefix('uap10'), 'packagedClassicApp') | Out-Null
    $app.VisualElements.RemoveAttribute('AppListEntry')
    foreach ($node in $doc.SelectNodes("//*[local-name()='AllowExternalContent' or @Name='unvirtualizedResources']")) {
        $node.ParentNode.RemoveChild($node) | Out-Null
    }
    $dest = (New-Item -ItemType Directory -Path ("target/store-" + [guid]::NewGuid().ToString('N'))).FullName
    $content = (New-Item -ItemType Directory -Path "$dest/content").FullName
    $doc.Save("$content/AppxManifest.xml")
    Copy-Item -LiteralPath "$source/Assets" -Destination $content -Recurse
    Copy-Item -LiteralPath target/public-store/release/IMAGEIN.exe,target/public-store/release/imagein_explorer.dll,LICENSE,THIRD-PARTY.txt,CREDITS.md -Destination $content
    $sysroot = rustc --print sysroot
    Copy-Item -LiteralPath "$sysroot/share/doc/rust/COPYRIGHT-library.html" -Destination "$content/Rust-library-notices.html"
    $out = "$dest/IMAGEIN-$($pkg.Identity.Version)-x64.msix"
    # Full package, including both binaries. Leave Windows SDK validation on.
    & $sdk pack /d $content /p $out /no
    if ($LASTEXITCODE) { throw 'Full package validation failed.' }
    $archive = [IO.Compression.ZipFile]::OpenRead($out)
    try {
        foreach ($file in Get-ChildItem $content -Recurse -File) {
            $rel = [IO.Path]::GetRelativePath($content, $file.FullName).Replace('\','/')
            $entry = $archive.GetEntry($rel)
            if (!$entry) { throw "Missing $rel" }
            $stream = $entry.Open()
            try {
                if ((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) {
                    throw "Mismatched $rel"
                }
            } finally { $stream.Dispose() }
        }
    } finally { $archive.Dispose() }
    Write-Output $out
} finally { Pop-Location }
