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
set "TITRE=Removing Peace Melody"
set "FINI=Peace Melody is removed. Your projects and your songs are untouched."
goto pret
:francais
set "DEMANDE=Windows va te demander l'autorisation : réponds Oui."
set "REFUS1=Sans l'autorisation de Windows, rien n'a été changé."
set "REFUS2=Relance ce fichier et réponds Oui."
set "OUVERT=Un logiciel est sûrement encore ouvert : ferme-les tous, puis relance ce fichier."
set "TITRE=Retrait de Peace Melody"
set "FINI=Peace Melody est retiré. Tes projets et tes morceaux ne sont pas touchés."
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
if exist "%COMMUN%\VST3\Peace Melody.vst3\" rd /s /q "%COMMUN%\VST3\Peace Melody.vst3" 2>nul
if exist "%COMMUN%\VST3\Peace Melody.vst3\" set "RATE=1"
if "%RATE%"=="0" (echo   %FINI%) else (echo   %OUVERT%)

:fin
echo.
if not defined PM_ESSAI pause
exit /b %RATE%
