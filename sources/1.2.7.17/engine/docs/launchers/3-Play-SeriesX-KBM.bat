@echo off
setlocal
title Suspect - Series X (Keyboard + Mouse)
set "SUSPECT_ROOT=%~dp0"
if "%SUSPECT_ROOT:~-1%"=="\" set "SUSPECT_ROOT=%SUSPECT_ROOT:~0,-1%"

if not exist "%SUSPECT_ROOT%\game-dir.txt" (
    echo ERROR: game-dir.txt not found!
    echo Please run 1-Select-Game-Folder.bat first to choose your game folder.
    pause
    exit /b 1
)

rem game-dir.txt is UTF-8 (written by 1-Select-Game-Folder.bat): read it with code page 65001, then restore.
set "SUSPECT_OLD_CP="
for /f "tokens=2 delims=:." %%c in ('chcp') do set /a "SUSPECT_OLD_CP=%%c"
chcp 65001 >nul
set /p "SUSPECT_GAME_DIR="<"%SUSPECT_ROOT%\game-dir.txt"
if defined SUSPECT_OLD_CP chcp %SUSPECT_OLD_CP% >nul
set "SUSPECT_GAME_DIR=%SUSPECT_GAME_DIR:"=%"
if "%SUSPECT_GAME_DIR:~-1%"=="\" set "SUSPECT_GAME_DIR=%SUSPECT_GAME_DIR:~0,-1%"
for /f "usebackq delims=" %%e in (`powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$d = $env:SUSPECT_GAME_DIR; $m = Join-Path $d 'MicrosoftGame.config'; $exe = $null; if (Test-Path -LiteralPath $m) { try { $x = [xml](Get-Content -LiteralPath $m -Raw); $n = @($x.SelectNodes('//Executable') | ForEach-Object { $_.GetAttribute('Name') } | Where-Object { $_ })[0]; if ($n) { $c = Join-Path $d $n; if (Test-Path -LiteralPath $c) { $exe = $c } } } catch {} }; if (-not $exe) { $f = Get-ChildItem -LiteralPath $d -Filter '*.exe' -File -ErrorAction SilentlyContinue | Select-Object -First 1; if ($f) { $exe = $f.FullName } }; if ($exe) { Write-Output $exe }"`) do set "SUSPECT_GAME_EXE=%%e"

if not defined SUSPECT_GAME_EXE (
    echo ERROR: No GDK title executable found in:
    echo   %SUSPECT_GAME_DIR%
    echo Please re-run 1-Select-Game-Folder.bat and pick the correct folder.
    pause
    exit /b 1
)

if not exist "%SUSPECT_ROOT%\cache" mkdir "%SUSPECT_ROOT%\cache"
if not exist "%SUSPECT_ROOT%\data" mkdir "%SUSPECT_ROOT%\data"
if not exist "%SUSPECT_ROOT%\logs" mkdir "%SUSPECT_ROOT%\logs"
if not exist "%SUSPECT_ROOT%\mods" mkdir "%SUSPECT_ROOT%\mods"

set "SUSPECT_CACHE_DIR=%SUSPECT_ROOT%\cache"
set "SUSPECT_DATA_DIR=%SUSPECT_ROOT%\data"
set "SUSPECT_DLSS_PATH=%SUSPECT_ROOT%\bin\dlss"
set "SUSPECT_FSR_PATH=%SUSPECT_ROOT%\bin\fsr"
set "SUSPECT_SHADER_REPLACE=%SUSPECT_ROOT%\bin\shader-replace"
set "SUSPECT_CONTROLS=mnk"
set "SUSPECT_CONTROLS_INI=%SUSPECT_ROOT%\controls.ini"
set "SUSPECT_PROMPTS=keys"
set "SUSPECT_MOUSE_CAMERA=direct"
set "SUSPECT_KEYBOARD_DRIVING=1"
set "SUSPECT_VEHICLE_AUTO_CENTER=0"
set "SUSPECT_DISPLAY_MODE=borderless"
set "SUSPECT_PRELOAD_THREADS=high"

echo Starting Suspect (Series X, Keyboard + Mouse)...
echo Game:     %SUSPECT_GAME_DIR%
echo Mode:     Keyboard + Mouse (PC key prompts, direct 1:1 mouse, keyboard driving)
echo Data:     %SUSPECT_DATA_DIR%
echo Cache:    %SUSPECT_CACHE_DIR%
echo In-game:  F10 = Settings, F9 = Overlay, F7 = 1st-Person, Alt+Enter = Fullscreen
echo.

pushd "%SUSPECT_ROOT%"
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$log = Join-Path (Join-Path $env:SUSPECT_ROOT 'logs') ('suspect-seriesx-kbm-{0:yyyyMMdd-HHmmss}.log' -f (Get-Date)); Write-Host ('Log: ' + $log); & (Join-Path $env:SUSPECT_ROOT 'bin\victory-suspect.exe') run $env:SUSPECT_GAME_EXE --console series-x --execute 2>&1 | Tee-Object -LiteralPath $log; exit $LASTEXITCODE"
set "RC=%ERRORLEVEL%"
popd
if not "%RC%"=="0" pause
exit /b %RC%