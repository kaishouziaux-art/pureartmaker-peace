@echo off
chcp 65001 >nul
setlocal
title Peace Melody
set "ICI=%~dp0"
set "MOI=%~f0"
set "COMMUN=%CommonProgramFiles%"
rem PM_ESSAI : dossier de test, sans toucher aux vrais programmes. PM_LANGUE : langue de test
if defined PM_ESSAI set "COMMUN=%PM_ESSAI%\Commun"
set "L=%~2"
if defined PM_LANGUE set "L=%PM_LANGUE%"
if not defined L for /f %%i in ('powershell -NoProfile -Command "(Get-UICulture).TwoLetterISOLanguageName"') do set "L=%%i"
if not defined L set "L=en"
if /i "%L%"=="fr" goto francais
set "DEMANDE=Windows will ask for permission: answer Yes."
set "REFUS1=Without the permission of Windows, nothing was changed."
set "REFUS2=Open this file again and answer Yes."
set "OUVERT=A music program must still be open: close them all, then open this file again."
set "TITRE=Installing Peace Melody"
set "OU=FL Studio, Ableton and other music software"
set "NON=NO "
set "FINI1=All set. Restart your music software, then look for Peace Melody."
set "FINI2=Where to find it: see Lisez-moi.txt, in English at the bottom."
set "MANQUE1=Some files are missing. First take the whole folder out of the zip file,"
set "MANQUE2=then open Installer.cmd again."
goto pret
:francais
set "DEMANDE=Windows va te demander l'autorisation : réponds Oui."
set "REFUS1=Sans l'autorisation de Windows, rien n'a été changé."
set "REFUS2=Relance ce fichier et réponds Oui."
set "OUVERT=Un logiciel est sûrement encore ouvert : ferme-les tous, puis relance ce fichier."
set "TITRE=Installation de Peace Melody"
set "OU=FL Studio, Ableton et les autres logiciels de musique"
set "NON=NON"
set "FINI1=C'est prêt. Relance ton logiciel, puis cherche « Peace Melody »."
set "FINI2=Où le trouver : voir « Lisez-moi.txt »."
set "MANQUE1=Il manque des fichiers. Sors d'abord tout le dossier du fichier zip,"
set "MANQUE2=puis relance « Installer.cmd »."
:pret
if defined PM_ESSAI goto suite
fltmc >nul 2>&1
if not errorlevel 1 goto suite
if "%~1"=="admin" goto refus
echo.
echo   %DEMANDE%
powershell -NoProfile -Command "try { Start-Process -FilePath $env:MOI -ArgumentList admin,$env:L -Verb RunAs -ErrorAction Stop } catch { exit 1 }"
if errorlevel 1 goto refus
exit /b 0

:refus
set "RATE=1"
echo.
echo   %REFUS1%
echo   %REFUS2%
goto fin
:suite
set "RATE=0"
echo.
echo   %TITRE%
echo.
if not exist "%ICI%VST3\Peace Melody.vst3\Contents\x86_64-win\Peace Melody.vst3" goto manque
robocopy "%ICI%VST3\Peace Melody.vst3" "%COMMUN%\VST3\Peace Melody.vst3" /e /r:1 /w:1 /njh /njs /ndl /nfl /np >nul
if errorlevel 8 goto rate
echo   OK  %OU%
echo.
echo   %FINI1%
echo   %FINI2%
goto fin

:rate
set "RATE=1"
echo   %NON% %OU%
echo.
echo   %OUVERT%
goto fin

:manque
set "RATE=1"
echo   %MANQUE1%
echo   %MANQUE2%

:fin
echo.
if not defined PM_ESSAI pause
exit /b %RATE%
