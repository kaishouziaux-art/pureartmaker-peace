# Fabrique les versions Windows, prêtes à livrer : l'app seule, et l'installeur qui pose l'app et le plugin.
# Avec Rust installé : powershell -ExecutionPolicy Bypass -File outils\windows.ps1 [dossier de sortie]
param([string]$Sortie = "$PSScriptRoot\..\..\livraison")
$ErrorActionPreference = 'Stop'
$source = Split-Path $PSScriptRoot
$cible = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$source\target" }
$null = New-Item -ItemType Directory -Force $Sortie
$Sortie = (Resolve-Path $Sortie).Path

Push-Location $source
try { cargo build --release --locked --lib --bins; if ($LASTEXITCODE) { throw 'La fabrication a échoué.' } } finally { Pop-Location }
Copy-Item "$cible\release\PeaceSampleMaker.exe" "$Sortie\PeaceSampleMaker.exe" -Force

# l'installeur porte dans ses ressources le plugin (1), l'app (2) et de quoi les retirer (3) : lui-même, sans rien dedans
$plein = "$cible\release\Installer complet.exe"
Copy-Item "$cible\release\Installer.exe" $plein -Force
Add-Type -Namespace Peace -Name Colis -MemberDefinition @'
[DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] public static extern IntPtr BeginUpdateResourceW(string f, bool vide);
[DllImport("kernel32", SetLastError = true)] public static extern bool UpdateResourceW(IntPtr h, IntPtr genre, IntPtr nom, ushort langue, byte[] d, int n);
[DllImport("kernel32", SetLastError = true)] public static extern bool EndUpdateResourceW(IntPtr h, bool jette);
'@
$h = [Peace.Colis]::BeginUpdateResourceW($plein, $false)
$k = 0
foreach ($f in 'peace_maker.dll', 'PeaceSampleMaker.exe', 'Installer.exe') {
    $k++; $o = [IO.File]::ReadAllBytes("$cible\release\$f")
    if (-not [Peace.Colis]::UpdateResourceW($h, [IntPtr]10, [IntPtr]$k, 1033, $o, $o.Length)) { throw "$f n'est pas entré dans l'installeur." }
}
if (-not [Peace.Colis]::EndUpdateResourceW($h, $false)) { throw "L'installeur n'est pas complet." }

$version = [regex]::Match([IO.File]::ReadAllText("$source\Cargo.toml"), '(?m)^version = "(.*)"').Groups[1].Value
$racine = 'PEACE Sample Maker plugin'
$fichiers = [ordered]@{}
foreach ($f in Get-ChildItem "$source\installateur\windows" -File) { $fichiers["$racine/$($f.Name)"] = $f.FullName }
$fichiers["$racine/Licences.txt"] = "$source\installateur\Licences.txt"
$fichiers["$racine/Installer.exe"] = $plein
$fichiers["$racine/Désinstaller.exe"] = "$cible\release\Installer.exe"

Add-Type -AssemblyName System.IO.Compression
$zip = "$Sortie\PeaceSampleMaker_Plugin.zip"
if (Test-Path $zip) { Remove-Item $zip }
$flux = [IO.File]::Create($zip)
$z = New-Object IO.Compression.ZipArchive($flux, [IO.Compression.ZipArchiveMode]::Create, $false, [Text.Encoding]::UTF8)
foreach ($n in $fichiers.Keys) {
    $e = $z.CreateEntry($n, [IO.Compression.CompressionLevel]::Optimal)
    $e.LastWriteTime = (Get-Item -LiteralPath $fichiers[$n]).LastWriteTime
    # les textes de Windows veulent des retours à la ligne de Windows
    $o = [IO.File]::ReadAllBytes($fichiers[$n])
    if ($n -like '*.txt') { $o = [Text.Encoding]::UTF8.GetBytes([Text.Encoding]::UTF8.GetString($o).Replace('@VERSION@', $version).Replace("`r", '').Replace("`n", "`r`n")) }
    $s = $e.Open(); $s.Write($o, 0, $o.Length); $s.Close()
}
$z.Dispose(); $flux.Dispose()
Get-Item "$Sortie\PeaceSampleMaker.exe", $zip | ForEach-Object { '{0,12:N0}  {1}' -f $_.Length, $_.Name }
