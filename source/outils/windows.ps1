# Fabrique les versions Windows, prêtes à livrer : l'app et le plugin.
# Avec Rust installé : powershell -ExecutionPolicy Bypass -File outils\windows.ps1 [dossier de sortie]
param([string]$Sortie = "$PSScriptRoot\..\..\livraison")
$ErrorActionPreference = 'Stop'
$source = Split-Path $PSScriptRoot
$cible = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$source\target" }
$null = New-Item -ItemType Directory -Force $Sortie
$Sortie = (Resolve-Path $Sortie).Path

Push-Location $source
try { cargo build --release --locked --lib --bins; if ($LASTEXITCODE) { throw 'La fabrication a échoué.' } } finally { Pop-Location }
Copy-Item "$cible\release\PeaceMelody.exe" "$Sortie\PeaceMelody.exe" -Force

# l'installeur porte le plugin en lui ; le même programme sans le plugin ne sait que retirer
$plein = "$cible\release\Installer avec le plugin.exe"
$p = Start-Process "$cible\release\Installer.exe" -ArgumentList '--emballe', "`"$cible\release\peace_melody.dll`"", "`"$plein`"" -Wait -PassThru
if ($p.ExitCode) { throw "Le plugin n'est pas entré dans l'installeur." }

$version = [regex]::Match([IO.File]::ReadAllText("$source\Cargo.toml"), '(?m)^version = "(.*)"').Groups[1].Value
$racine = 'Peace Melody plugin'
$fichiers = [ordered]@{}
foreach ($f in Get-ChildItem "$source\installateur\windows" -File) { $fichiers["$racine/$($f.Name)"] = $f.FullName }
$fichiers["$racine/Licences.txt"] = "$source\installateur\Licences.txt"
$fichiers["$racine/Installer.exe"] = $plein
$fichiers["$racine/Désinstaller.exe"] = "$cible\release\Installer.exe"

Add-Type -AssemblyName System.IO.Compression
$zip = "$Sortie\PeaceMelody_Plugin.zip"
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
Get-Item "$Sortie\PeaceMelody.exe", $zip | ForEach-Object { '{0,12:N0}  {1}' -f $_.Length, $_.Name }
