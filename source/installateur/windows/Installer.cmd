@echo off
chcp 65001 >nul
setlocal
title Peace Melody
set "ICI=%~dp0"
set "MOI=%~f0"
set "COMMUN=%CommonProgramFiles%"
rem PM_ESSAI : dossier de test, sans toucher aux vrais programmes
if defined PM_ESSAI set "COMMUN=%PM_ESSAI%\Commun"
if defined PM_ESSAI goto suite
fltmc >nul 2>&1
if not errorlevel 1 goto suite
if "%~1"=="admin" goto refus
echo.
echo   Windows va te demander l'autorisation : réponds Oui.
powershell -NoProfile -Command "try { Start-Process -FilePath $env:MOI -ArgumentList admin -Verb RunAs -ErrorAction Stop } catch { exit 1 }"
if errorlevel 1 goto refus
exit /b 0

:refus
echo.
echo   Sans l'autorisation de Windows, rien n'a été changé.
echo   Relance ce fichier et réponds Oui.
goto fin
:suite
set "RATE=0"
echo.
echo   Installation de Peace Melody
echo.
if not exist "%ICI%VST3\Peace Melody.vst3\Contents\x86_64-win\Peace Melody.vst3" goto manque
call :copie "%ICI%VST3\Peace Melody.vst3" "%COMMUN%\VST3\Peace Melody.vst3" "FL Studio, Ableton et les autres logiciels de musique"
echo.
if "%RATE%"=="0" (
  echo   C'est prêt. Relance ton logiciel, puis cherche « Peace Melody ».
  echo   Où le trouver : voir « Lisez-moi.txt ».
) else (
  echo   Un logiciel est sûrement encore ouvert : ferme-les tous, puis relance ce fichier.
)
goto fin

:manque
set "RATE=1"
echo   Il manque des fichiers. Sors d'abord tout le dossier du fichier zip,
echo   puis relance « Installer.cmd ».
goto fin

:copie
robocopy "%~1" "%~2" /e /r:1 /w:1 /njh /njs /ndl /nfl /np >nul
if errorlevel 8 (
  echo   NON %~3
  set "RATE=1"
) else (
  echo   OK  %~3
)
exit /b 0

:fin
echo.
if not defined PM_ESSAI pause
exit /b %RATE%
