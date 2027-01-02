# Essaie les versions Windows telles qu'elles seront livrées, sur la machine jetable de GitHub : il pose vraiment le plugin.
# Usage : outils\windows_essais.ps1 <dossier des fichiers> <dossier des résultats>
param([string]$Fichiers, [string]$Resultats)
$ErrorActionPreference = 'Stop'
$script:rate = 0
$essais = Resolve-Path "$PSScriptRoot\..\essais"
$t = Join-Path ([IO.Path]::GetTempPath()) "peace-$PID"; $null = New-Item -ItemType Directory -Force $t, $Resultats
Expand-Archive "$Fichiers\PeaceSampleMaker_Plugin.zip" $t
$dossier = "$t\PEACE Sample Maker plugin"; $app = "$Fichiers\PeaceSampleMaker.exe"

function Essai($nom, $quoi) {
    $d = Get-Date
    try { & $quoi; $e = 'OK  ' } catch { $e = 'RATE'; $script:rate = 1; Write-Host $_ }
    '{0} {1} ({2:N0} s)' -f $e, $nom, ((Get-Date) - $d).TotalSeconds | Tee-Object -Append "$Resultats\essais.txt" | Write-Host
}
function Vrai($x, $mot) { if (-not $x) { throw $mot } }
function Lance($exe, $arguments, $secondes) {
    $p = Start-Process $exe $arguments -PassThru; $null = $p.Handle
    if (-not $p.WaitForExit($secondes * 1000)) { $p.Kill(); throw "$exe ne finit pas" }
    if ($p.ExitCode) { throw "$exe : code $($p.ExitCode)" }
}
function Joue($exe, $nom) {
    $f = "$t\$nom.txt"
    [IO.File]::WriteAllText($f, [IO.File]::ReadAllText("$essais\$nom.txt").Replace('@', "$Resultats\").Replace('%', "$essais\"))
    try { Lance $exe "--scenario `"$f`"" 400 } catch { if (Test-Path "$t\$nom.erreur.txt") { Write-Host (Get-Content -Raw "$t\$nom.erreur.txt") }; throw }
    if (Test-Path "$t\$nom.erreur.txt") { throw (Get-Content -Raw "$t\$nom.erreur.txt") }
}

Essai 'installeur' {
    $e = "$t\essai"; $null = New-Item -ItemType Directory -Force $e
    $env:PM_ESSAI = $e
    try {
        Joue "$dossier\Installer.exe" installe
        Vrai (Test-Path "$e\Common Files\VST3\PEACE Sample Maker.vst3\Contents\x86_64-win\PEACE Sample Maker.vst3") "le plugin n'est pas posé"
        Vrai (Test-Path "$e\Program Files\Pure Art Maker\PEACE Sample Maker\PeaceSampleMaker.exe") "l'app n'est pas posée"
        Joue "$dossier\Désinstaller.exe" retire
        Vrai (-not (Test-Path "$e\Common Files\VST3\PEACE Sample Maker.vst3")) "le plugin n'est pas retiré"
        Vrai (-not (Test-Path "$e\Program Files\Pure Art Maker")) "l'app n'est pas retirée"
    } finally { $env:PM_ESSAI = $null }
}
$paquet = "$env:CommonProgramFiles\VST3\PEACE Sample Maker.vst3"
Essai 'pose pour de vrai, deux fois' {
    1..2 | ForEach-Object { Lance "$dossier\Installer.exe" '--pose' 60 }
    Vrai (Test-Path "$paquet\Contents\x86_64-win\PEACE Sample Maker.vst3") "le plugin n'est pas posé"
}
Essai 'pluginval' {
    Invoke-WebRequest https://github.com/Tracktion/pluginval/releases/latest/download/pluginval_Windows.zip -OutFile "$t\pv.zip" -MaximumRetryCount 5 -RetryIntervalSec 10
    Expand-Archive "$t\pv.zip" "$t\pv"
    $p = Start-Process "$t\pv\pluginval.exe" "--strictness-level 10 --timeout-ms 120000 --validate-in-process `"$paquet`"" -PassThru -RedirectStandardOutput "$Resultats\pluginval.txt"; $null = $p.Handle
    if (-not $p.WaitForExit(900000)) { $p.Kill(); throw 'pluginval ne finit pas' }
    if ($p.ExitCode) { Get-Content "$Resultats\pluginval.txt" -Tail 30 | Write-Host; throw "pluginval : code $($p.ExitCode)" }
}
Essai 'retire pour de vrai' { Lance "$dossier\Désinstaller.exe" '--retire' 60; Vrai (-not (Test-Path $paquet)) "le plugin n'est pas retiré" }
Essai 'jeu' { Joue $app jeu }
Essai 'vraie fenêtre' {
    $env:PM_MESURE = "$Resultats\mesure.txt"; $env:PM_ESSAI = "$t\fenetre"
    try {
        $p = Start-Process $app "`"$essais\boucle.mp3`"" -PassThru; Start-Sleep 12
        Vrai (-not $p.HasExited) "l'app s'est fermée toute seule"
        $null = $p.CloseMainWindow()
        if (-not $p.WaitForExit(15000)) { $p.Kill(); throw "l'app ne se ferme pas" }
        Get-Content $env:PM_MESURE | Write-Host
        Vrai (Test-Path "$t\fenetre\Pure Art Maker\PEACE Sample Maker.etang") "le projet n'est pas enregistré"
    } finally { $env:PM_MESURE = $null; $env:PM_ESSAI = $null }
}
# des images légères
Add-Type -AssemblyName System.Drawing
foreach ($f in Get-ChildItem $Resultats -Filter *.png) { $i = [Drawing.Image]::FromFile($f.FullName); $i.Save(($f.FullName -replace 'png$', 'jpg'), [Drawing.Imaging.ImageFormat]::Jpeg); $i.Dispose(); Remove-Item $f.FullName }
exit $script:rate
