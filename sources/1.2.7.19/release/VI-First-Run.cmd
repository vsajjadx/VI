@echo off
setlocal EnableExtensions DisableDelayedExpansion
pushd "%~dp0" || exit /b 1
set "BASE=%CD%"
set "APP=%BASE%\bin\engines\vi"
set "PIPE=%BASE%\cache-vi\pipelines"
set "GAME="
if exist "game-dir.txt" set /p "GAME="<"game-dir.txt"
if not defined GAME if exist "game_scarlett_master.exe" set "GAME=%BASE%"
if not exist "%APP%\VI-RenderDX12.exe" goto missing
if not defined GAME goto configure
if not exist "%GAME%\game_scarlett_master.exe" goto configure
if not exist "%GAME%\shaders.rpf" goto configure
if /i "%~1"=="--check" goto checked
if exist "%PIPE%\created-pipelines.bin" if exist "%PIPE%\created-shaders.bin" goto done
echo VI will run once to build your local catalog. This can take several minutes.
echo Enter the game, wait until the world loads, then use Alt+F4 to close it normally.
echo Launch GTA-VI.exe next time. Keep the cache-vi directory with this installation.
set "SUSPECT_GAME_DIR=%GAME%"
set "SUSPECT_CACHE_DIR=%BASE%\cache-vi"
set "SUSPECT_PIPELINE_CACHE_DIR=%PIPE%"
set "SUSPECT_DATA_DIR=%BASE%\data"
set "SUSPECT_SHADER_REPLACE=%APP%\shader-replace"
if not exist "%SUSPECT_SHADER_REPLACE%\." mkdir "%SUSPECT_SHADER_REPLACE%" || goto failed
set "SUSPECT_DLSS_PATH=%APP%\dlss"
set "SUSPECT_FSR_PATH=%APP%\fsr"
set "SUSPECT_SDL_PATH=%APP%"
set "SUSPECT_NO_MODS=1"
set "SUSPECT_NO_ADVISOR=1"
set "SUSPECT_PREWARM_TIER=full"
set "SUSPECT_CONTROLS=mnk"
set "SUSPECT_MNK_BINDINGS=%BASE%\bin\bindings.ini"
set "SUSPECT_FRAME_GENERATION=off"
set "VI_QUIET_PLAY=1"
if not exist "%PIPE%" mkdir "%PIPE%" || goto failed
if not exist "data\7952987A\saves" mkdir "data\7952987A\saves" || goto failed
if not exist "data\7952987A\storage" mkdir "data\7952987A\storage" || goto failed
"%APP%\VI-RenderDX12.exe" run "%GAME%\game_scarlett_master.exe" --execute --console series-x --stream-budget 5000 --card-budget 8192 -- -skipToIIS
if errorlevel 1 goto failed
if not exist "%PIPE%\created-pipelines.bin" goto failed
if not exist "%PIPE%\created-shaders.bin" goto failed
:done
for %%F in ("%PIPE%\created-pipelines.bin" "%PIPE%\created-shaders.bin") do if %%~zF LEQ 0 goto failed
echo VI catalog found. Start GTA-VI.exe to precompile and play.
goto ok
:checked
echo VI engine and game files found.
:ok
popd
exit /b 0
:missing
echo Extract the full VI archive to a writable folder.
goto error
:configure
echo Open VI-Settings.exe, choose the folder with the game and shaders.rpf, then save.
goto error
:failed
echo VI initialization did not finish. Preserve the cache and check available disk space.
:error
popd
if /i not "%~1"=="--check" pause
exit /b 1
