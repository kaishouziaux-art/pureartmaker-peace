# Essaie les versions Windows telles qu'elles seront livrées, sur la machine jetable de GitHub : il pose vraiment le plugin.
# Usage : outils\windows_essais.ps1 <dossier des fichiers> <dossier des résultats>
param([string]$Fichiers, [string]$Resultats)
$ErrorActionPreference = 'Stop'
$script:rate = 0
$essais = Resolve-Path "$PSScriptRoot\..\essais"
$t = Join-Path ([IO.Path]::GetTempPath()) "peace-$PID"; $null = New-Item -ItemType Directory -Force $t, $Resultats
Expand-Archive "$Fichiers\PeaceMelody_Plugin.zip" $t
$dossier = "$t\Peace Melody plugin"; $app = "$Fichiers\PeaceMelody.exe"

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
    Lance $exe "--scenario `"$f`"" 400
    if (Test-Path "$t\$nom.erreur.txt") { throw (Get-Content -Raw "$t\$nom.erreur.txt") }
}

Essai 'installeur, par-dessus la 1.1.0' {
    $e = "$t\essai"; $vieux = "$e\Local\Programs\Pure Art Maker\PeaceMelody"
    $null = New-Item -ItemType Directory -Force $vieux, "$e\Menu\Pure Art Maker", "$e\Desktop", "$e\Common Files\Pure Art Maker"
    foreach ($f in "$vieux\PeaceMelody.exe", "$vieux\Uninstall.exe", "$vieux\Uninstall.txt", "$e\Menu\Pure Art Maker\Peace Melody.lnk", "$e\Desktop\Peace Melody.lnk", "$e\Common Files\Pure Art Maker\PeaceMelody.txt") { Set-Content $f 'ancien' }
    $env:PM_ESSAI = $e
    try {
        Joue "$dossier\Installer.exe" installe
        Vrai (-not (Test-Path "$e\Local\Programs\Pure Art Maker")) "l'ancienne app est encore là"
        Vrai (-not (Test-Path "$e\Menu\Pure Art Maker")) "l'ancien raccourci est encore là"
        Vrai (-not (Test-Path "$e\Desktop\Peace Melody.lnk")) "l'ancien raccourci du bureau est encore là"
        Vrai (-not (Test-Path "$e\Common Files\Pure Art Maker")) "l'ancienne trace est encore là"
        Vrai (Test-Path "$e\Common Files\VST3\Peace Melody.vst3\Contents\x86_64-win\Peace Melody.vst3") "le plugin n'est pas posé"
        Joue "$dossier\Désinstaller.exe" retire
        Vrai (-not (Test-Path "$e\Common Files\VST3\Peace Melody.vst3")) "le plugin n'est pas retiré"
    } finally { $env:PM_ESSAI = $null }
}
$paquet = "$env:CommonProgramFiles\VST3\Peace Melody.vst3"
Essai 'pose pour de vrai, deux fois' {
    1..2 | ForEach-Object { Lance "$dossier\Installer.exe" '--pose' 60 }
    Vrai (Test-Path "$paquet\Contents\x86_64-win\Peace Melody.vst3") "le plugin n'est pas posé"
}
Essai 'pluginval' {
    Invoke-WebRequest https://github.com/Tracktion/pluginval/releases/latest/download/pluginval_Windows.zip -OutFile "$t\pv.zip" -MaximumRetryCount 5 -RetryIntervalSec 10
    Expand-Archive "$t\pv.zip" "$t\pv"
    $p = Start-Process "$t\pv\pluginval.exe" "--strictness-level 10 --timeout-ms 120000 --validate-in-process `"$paquet`"" -PassThru -RedirectStandardOutput "$Resultats\pluginval.txt"; $null = $p.Handle
    if (-not $p.WaitForExit(900000)) { $p.Kill(); throw 'pluginval ne finit pas' }
    if ($p.ExitCode) { Get-Content "$Resultats\pluginval.txt" -Tail 30 | Write-Host; throw "pluginval : code $($p.ExitCode)" }
}
Essai 'retire pour de vrai' { Lance "$dossier\Désinstaller.exe" '--retire' 60; Vrai (-not (Test-Path $paquet)) "le plugin n'est pas retiré" }
# sans carte graphique, les grands essais (lieux, ecrans, exports) dureraient des heures : ils se font sur Mac, avec le même code
Essai 'ecrans en petit' { Joue $app windows }
# des images légères
Add-Type -AssemblyName System.Drawing
foreach ($f in Get-ChildItem $Resultats -Filter *.png) { $i = [Drawing.Image]::FromFile($f.FullName); $i.Save(($f.FullName -replace 'png$', 'jpg'), [Drawing.Imaging.ImageFormat]::Jpeg); $i.Dispose(); Remove-Item $f.FullName }
exit $script:rate
