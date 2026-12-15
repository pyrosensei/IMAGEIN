#requires -Version 7.0
# Inspect staged bytes only. Never load the DLL or activate the application.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Stage)
$ErrorActionPreference = 'Stop'

function Read-ImageinResource([byte[]]$Tree, [int]$Offset, [int]$Id) {
    $count = [BitConverter]::ToUInt16($Tree, $Offset + 12) + [BitConverter]::ToUInt16($Tree, $Offset + 14)
    for ($i = 0; $i -lt $count; $i++) {
        $entry = $Offset + 16 + 8 * $i
        if ($Id -eq -1 -or [BitConverter]::ToUInt32($Tree, $entry) -eq $Id) {
            return [BitConverter]::ToUInt32($Tree, $entry + 4) -band 0x7fffffff
        }
    }
    throw "Missing Windows resource ID $Id"
}
function Test-ImageinBinary([string]$File, [bool]$Dll) {
    $fileStream = [IO.File]::OpenRead($File)
    try {
        $pe = [System.Reflection.PortableExecutable.PEReader]::new($fileStream)
        try {
            $headers = $pe.PEHeaders
            if ($headers.CoffHeader.Machine -ne 'Amd64' -or $headers.IsDll -ne $Dll) {
                throw "Expected x64 binary with correct PE type in $File"
            }
            if ($headers.PEHeader.CertificateTableDirectory.Size) { throw "Expected unsigned build in $File" }
            if ($Dll) {
                $section = $headers.PEHeader.ExportTableDirectory
                $table = $pe.GetSectionData($section.RelativeVirtualAddress)
                [byte[]]$bytes = $table.GetContent(0, $section.Size)
                $names = [Text.Encoding]::ASCII.GetString($bytes).Split([char]0)
                foreach ($name in 'DllGetClassObject','DllCanUnloadNow') {
                    if ($names -cnotcontains $name) { throw "Missing DLL export $name" }
                }
            } else {
                $section = $headers.PEHeader.ResourceTableDirectory
                $table = $pe.GetSectionData($section.RelativeVirtualAddress)
                [byte[]]$tree = $table.GetContent(0, $section.Size)
                $type = Read-ImageinResource $tree 0 24
                $id = Read-ImageinResource $tree $type 1
                $leaf = Read-ImageinResource $tree $id -1
                $rva = [BitConverter]::ToInt32($tree, $leaf)
                $length = [BitConverter]::ToInt32($tree, $leaf + 4)
                [byte[]]$resource = $pe.GetSectionData($rva).GetContent(0, $length)
                return [Text.Encoding]::UTF8.GetString($resource)
            }
        } finally { $pe.Dispose() }
    } finally { $fileStream.Dispose() }
}

$root = (Resolve-Path -LiteralPath $Stage).Path
$clsid = '0844BFA5-E5BF-4643-A2C6-D2AE89F219D2'
$exe = Join-Path $root 'external/IMAGEIN.exe'
$dll = Join-Path $root 'external/imagein_explorer.dll'
[xml]$manifest = Test-ImageinBinary $exe $false
Test-ImageinBinary $dll $true
[xml]$xml = Get-Content -LiteralPath (Join-Path $root 'package/AppxManifest.xml') -Raw
$package = $xml.Package
$app = $package.Applications.Application
$identity = $manifest.assembly.msix
if (!$identity -or $identity.NamespaceURI -cne 'urn:schemas-microsoft-com:msix.v1' -or
    $identity.publisher -cne $package.Identity.Publisher -or $identity.packageName -cne $package.Identity.Name -or
    $identity.applicationId -cne $app.Id -or $app.Executable -cne 'IMAGEIN.exe' -or
    $app.RuntimeBehavior -cne 'win32App' -or $app.TrustLevel -cne 'mediumIL' -or
    $package.Properties.AllowExternalContent -cne 'true' -or $package.Identity.ProcessorArchitecture -cne 'x64' -or
    $package.Identity.Version -ne (Get-Item -LiteralPath $exe).VersionInfo.FileVersion) {
    throw 'Identity, version or external-location mismatch.'
}
$server = $xml.SelectSingleNode("//*[local-name()='Extension' and @Category='windows.comServer']")
if ($server.RuntimeBehavior -cne 'packagedClassicApp') { throw 'Invalid COM runtime.' }
$class = $xml.SelectSingleNode("//*[local-name()='SurrogateServer']/*[local-name()='Class']")
if ($class.Id -cne $clsid -or $class.Path -cne 'imagein_explorer.dll' -or $class.ThreadingModel -cne 'STA') {
    throw 'Invalid COM registration.'
}
$items = $xml.SelectNodes("//*[local-name()='FileExplorerContextMenus']/*[local-name()='ItemType']")
if (($items.Type | Sort-Object) -join ',' -cne '.jpeg,.jpg,.png,.webp') { throw 'Unexpected file types.' }
foreach ($item in $items) {
    if ($item.Verb.Clsid -cne $clsid -or !$item.Verb.Id) { throw 'Invalid Explorer verb.' }
}
if ($app.VisualElements.Square44x44Logo -cne 'Assets\Square44x44Logo.png' -or
    $app.VisualElements.Square150x150Logo -cne 'Assets\Square150x150Logo.png' -or
    $package.Properties.Logo -cne 'Assets\StoreLogo.png') { throw 'Unexpected package logo reference.' }
. "$PSScriptRoot/assets.ps1"
$logos = Get-ImageinLogoSizes
foreach ($entry in $logos.GetEnumerator()) {
    $size = $entry.Value
    $png = Join-Path "$root/package/Assets" $entry.Key
    $other = Join-Path "$root/external/Assets" $entry.Key
    if ((Get-FileHash -LiteralPath $png).Hash -ne (Get-FileHash -LiteralPath $other).Hash) { throw "External logo mismatch $other" }
    $bitmap = [Drawing.Bitmap]::new($png)
    try {
        if ($bitmap.Width -ne $size -or $bitmap.Height -ne $size -or $bitmap.GetPixel(0,0).A -ne 0 -or
            $bitmap.GetPixel($size / 2,$size / 2).A -eq 0) { throw "Invalid $size px logo" }
    } finally { $bitmap.Dispose() }
}
Write-Host 'Checked PE identity, x64 DLL exports, unsigned binaries, package metadata, four verbs and matching external PNG logos.'
