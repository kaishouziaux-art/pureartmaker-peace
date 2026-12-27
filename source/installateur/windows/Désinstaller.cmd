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
echo   Retrait de Peace Melody
echo.
if exist "%COMMUN%\VST3\Peace Melody.vst3\" rd /s /q "%COMMUN%\VST3\Peace Melody.vst3"
if exist "%COMMUN%\VST3\Peace Melody.vst3\" set "RATE=1"
if "%RATE%"=="0" (
  echo   Peace Melody est retiré. Tes projets et tes morceaux ne sont pas touchés.
) else (
  echo   Un logiciel est sûrement encore ouvert : ferme-les tous, puis relance ce fichier.
)
goto fin

:fin
echo.
if not defined PM_ESSAI pause
exit /b %RATE%
