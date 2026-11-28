@echo off
setlocal EnableExtensions DisableDelayedExpansion
if not "%~1"=="" if /i not "%~1"=="pareto-residency" (
  echo Usage: VI-Pareto.cmd pareto-residency 1>&2
  exit /b 2
)
if not defined VI_GAME_DIR set "VI_GAME_DIR=%~dp0..\Game"
if not exist "%VI_GAME_DIR%\game_scarlett_master.exe" (
  echo Set VI_GAME_DIR to your own dump folder containing game_scarlett_master.exe. 1>&2
  exit /b 2
)
set "runner=%~dp0vi-pareto-residency.exe"
if not exist "%runner%" set "runner=%~dp0target\release\vi-runtime.exe"
if not exist "%runner%" (
  echo Extract the Windows release or run cargo build --release --locked -p vi-runtime. 1>&2
  exit /b 2
)
if not defined VI_AMBIENT_AIR set "VI_AMBIENT_AIR=1.5"
if not defined VI_CACHE_DIR set "VI_CACHE_DIR=%LOCALAPPDATA%\VI\cache-pareto"
if not defined VI_TEXTURE_NO_WAIT set "VI_TEXTURE_NO_WAIT=1"
if not defined VI_RELAY set "VI_RELAY=2"
if not defined VI_WIDE_BACK set "VI_WIDE_BACK=1"
if not defined VI_CARD_REHASH_RUNS set "VI_CARD_REHASH_RUNS=1"
if not defined VI_JOIN_COPIES set "VI_JOIN_COPIES=1"
if not defined VI_INDIRECT_WINDOW set "VI_INDIRECT_WINDOW=1"
if not defined VI_RELAY_COPY set "VI_RELAY_COPY=1"
if not defined VI_CARD_STEPS set "VI_CARD_STEPS=2"
if not defined VI_INDIRECT_BATCH set "VI_INDIRECT_BATCH=2"
if not defined VI_MAP_THREADS set "VI_MAP_THREADS=1"
if not defined VI_CARD_AWAKE set "VI_CARD_AWAKE=1"
if not defined VI_SHOW_AFTER set "VI_SHOW_AFTER=1"
if not defined VI_AMBIENT set "VI_AMBIENT=0.8"
if not defined VI_THIN set "VI_THIN=1"
if not defined VI_JOIN_PARTS set "VI_JOIN_PARTS=8"
if not defined VI_UPLOAD_AHEAD set "VI_UPLOAD_AHEAD=1"
if not defined VI_LEVELS_ON_DEMAND set "VI_LEVELS_ON_DEMAND=1"
if not defined VI_CARD_BUFFERS_MIN_KB set "VI_CARD_BUFFERS_MIN_KB=64"
if not defined VI_LOG if not defined RUST_LOG set "VI_LOG=warn"
"%runner%" run "%VI_GAME_DIR%\game_scarlett_master.exe" --console series-s --execute
exit /b %errorlevel%
