@echo off
setlocal EnableExtensions DisableDelayedExpansion
title VIctory Pascal (GTX 1050 Ti 4 GB + i7-2600 + 16 GB RAM)

if /i "%~1"=="timing" (
    echo [VIctory Pascal] Modo perfilador GPU activo ^(VICTORY_GPU_TIMING=1 + VICTORY_D3D12_DRED=1 + VICTORY_LOG=info^): medira el Top 40 de shaders mas lentos en el log.
    set "VICTORY_GPU_TIMING=1"
    set "VICTORY_D3D12_DRED=1"
    set "VICTORY_LOG=info"
)

set "ROOT_DIR=%~dp0"
if "%ROOT_DIR:~-1%"=="\" set "ROOT_DIR=%ROOT_DIR:~0,-1%"

set "SAVED_CFG=%ROOT_DIR%\.victory-game-dir.txt"
if not defined VICTORY_GAME_DIR if exist "%SAVED_CFG%" (
    set /p "VICTORY_GAME_DIR="<"%SAVED_CFG%"
)
if defined VICTORY_GAME_DIR call :clean_game_dir

:ask_game_dir
if defined VICTORY_GAME_DIR if exist "%VICTORY_GAME_DIR%\game_scarlett_master.exe" goto :have_game_dir
echo.
echo [VIctory Pascal] No se encontro la carpeta del juego automaticamente.
echo Arrastra y solta la carpeta del dump aca - o pega la ruta - y presiona Enter:
echo   Ejemplo: D:\Games\MyDump
echo.
set "USER_DIR="
set /p "USER_DIR=Carpeta del juego: "
if not defined USER_DIR (
    echo [ERROR] No se ingreso ninguna carpeta.
    pause
    exit /b 1
)
set "VICTORY_GAME_DIR=%USER_DIR%"
call :clean_game_dir
if not exist "%VICTORY_GAME_DIR%\game_scarlett_master.exe" (
    echo [ERROR] No se encontro "%VICTORY_GAME_DIR%\game_scarlett_master.exe".
    set "VICTORY_GAME_DIR="
    goto :ask_game_dir
)
>"%SAVED_CFG%" echo %VICTORY_GAME_DIR%

:have_game_dir
for %%P in ("%VICTORY_GAME_DIR%\..") do set "GAME_PARENT=%%~fP"
if not defined VICTORY_CACHE_DIR (
    if exist "%GAME_PARENT%\victory-cache" (
        set "VICTORY_CACHE_DIR=%GAME_PARENT%\victory-cache"
    ) else (
        set "VICTORY_CACHE_DIR=%LOCALAPPDATA%\VIctory-Pascal\cache"
    )
)
if not defined VICTORY_DATA_DIR (
    if exist "%GAME_PARENT%\victory-data" (
        set "VICTORY_DATA_DIR=%GAME_PARENT%\victory-data"
    ) else (
        set "VICTORY_DATA_DIR=%LOCALAPPDATA%\VIctory-Pascal\data"
    )
)
if not exist "%VICTORY_CACHE_DIR%" mkdir "%VICTORY_CACHE_DIR%"
if not exist "%VICTORY_DATA_DIR%" mkdir "%VICTORY_DATA_DIR%"
if not exist "%ROOT_DIR%\logs" mkdir "%ROOT_DIR%\logs"

set "RUNNER=%ROOT_DIR%\target\release\victory.exe"
if not exist "%RUNNER%" (
    echo [ERROR] No se encontro "%RUNNER%". Compila primero con cargo build --release -p victory.
    pause
    exit /b 1
)

if not exist "%ROOT_DIR%\target\release\D3D12\D3D12Core.dll" (
    if exist "%ROOT_DIR%\agility_d3d12\D3D12Core.dll" (
        mkdir "%ROOT_DIR%\target\release\D3D12" 2>nul
        copy /y "%ROOT_DIR%\agility_d3d12\D3D12Core.dll" "%ROOT_DIR%\target\release\D3D12\D3D12Core.dll" >nul
        copy /y "%ROOT_DIR%\agility_d3d12\d3d12SDKLayers.dll" "%ROOT_DIR%\target\release\D3D12\d3d12SDKLayers.dll" >nul
    )
)

rem --- Perfil Pascal GTX 1050 Ti (4 GB VRAM) + Intel i7-2600 + 16 GB DDR3 ---
set "VICTORY_SKIP_CPU_CHECK=1"
set "VICTORY_LOW_SPEC=1"
set "VICTORY_DROP_DXIL=1"
set "VICTORY_SHADER_TRIM=1"
set "VICTORY_RESIDENCY=1"
set "VICTORY_RESIDENCY_LIMITED=1"

rem --- Emulacion Pascal SM 6.6: Mesh Shader -> Compute + VS + Barycentric GS ---
set "VICTORY_MESH_EXPANSION=1"
set "VICTORY_MESH_EXPANSION_MB=64"
set "VICTORY_MESH_BATCH=1"
set "VICTORY_MESH_BATCH_EST_GROUPS=24"

rem --- Salida nativa 1280x720 + Escala 3D 0.6 (768x432 multiplo exacto de 16, evita aspecto borroso/pintura; 0.5=640x360) ---
set "VICTORY_OUTPUT=1280x720"
set "VICTORY_DISPLAY_MODE=1280x720"
set "VICTORY_WINDOW_MAX=1280x720"
set "VICTORY_RENDER_SCALE=0.6"
set "VICTORY_OWN_UPSCALER=1"
set "VICTORY_TEXTURE_MAX_DIM=512"
set "VICTORY_TEXTURE_MAX_DIM_AUX=256"
set "VICTORY_TEXTURE_DROP_MIPS=0"
set "VICTORY_TEXTURE_PRESSURE_CAP=1"
set "VICTORY_TEXTURE_KEEP=0"
set "VICTORY_TEXTURE_ROOM_PERCENT=90"
set "VICTORY_CARD_ROOM_FOR_TARGETS_MB=1024"

rem --- Control estricto de 16 GB RAM / WDDM Shared (<4 GB) + buffers calientes en GDDR5 (384 MB buffers + 128 MB memory) ---
set "VICTORY_CARD_BUFFERS_MB=384"
set "VICTORY_CARD_BUFFERS_MIN_KB=128"
set "VICTORY_CARD_WINDOWS_MB=0"
set "VICTORY_MEMORY_CARD_MB=128"
set "VICTORY_WINDOW_KB=512"
set "VICTORY_WINDOW_TAILS=1"
set "VICTORY_WINDOW_IDLE_MS=800"
set "VICTORY_SEND_SPARE_MB=16"
set "VICTORY_POOL_BLOCK_MB=4"
set "VICTORY_TARGET_SWEEP=1"
set "VICTORY_LIBRARY_IDLE_MS=15000"
set "VICTORY_SNAPSHOT_POOL_MB=128"
set "VICTORY_EXACT_TRIM=1"
set "VICTORY_DSTORAGE_RAM_ACCOUNTING=1"
set "VICTORY_SCRATCH_SPARE_MB=32"
set "VICTORY_POOL_IDLE_BLOCKS=2"
set "VICTORY_STAGING_SPARES=2"
set "VICTORY_STAGING_PACK=1"
set "VICTORY_TILE_IDLE_RELEASE=1"
set "VICTORY_TEXTURE_ADAPTIVE=1"
set "VICTORY_PLACED_NORMAL=1"
set "VICTORY_KEEP_FREED=0"
set "VICTORY_BURY_LAG=8"
set "VICTORY_RIPE_BLOCKS=0"

rem --- Streaming en Copy Queue (ajustado para 4 nucleos / 8 hilos i7-2600 + 16 GB RAM) ---
set "VICTORY_TEXTURE_STAGE_MB=64"
set "VICTORY_TEXTURE_STAGE_MS=350"
set "VICTORY_EARLY_TEXTURES_MS=35"
set "VICTORY_MAP_THREADS=2"
set "VICTORY_UPLOAD_AHEAD=1"
set "VICTORY_SHOW_AFTER=1"
set "VICTORY_LEVELS_ON_DEMAND=0"
set "VICTORY_TEXTURE_NO_WAIT=1"
set "VICTORY_TEXTURE_BACK=1"

rem --- Estabilidad GPU, Sin RT, 4 hilos helper en i7-2600, HUD F2 y Teclado/Mouse ---
set "VICTORY_NO_WATCHDOG=1"
set "VICTORY_BVH_MISS=1"
set "VICTORY_PIPELINE_WAIT_MS=5000"
set "VICTORY_DYNAMIC_SLOTS=262144"
set "VICTORY_RELAY=2"
set "VICTORY_CARD_STEPS=2"
set "VICTORY_WIDE_BACK=1"
set "VICTORY_CARD_REHASH_RUNS=1"
set "VICTORY_JOIN_COPIES=1"
set "VICTORY_JOIN_BARRIERS=1"
set "VICTORY_INDIRECT_WINDOW=1"
set "VICTORY_RELAY_COPY=1"
set "VICTORY_INDIRECT_BATCH=2"
set "VICTORY_CARD_AWAKE=0"
set "VICTORY_MAX_ANISO=2"
set "VICTORY_PORT_CONSTANTS_ORDER_ALONE=0"
set "VICTORY_WC_NO_BACK=1"
set "VICTORY_WC_NO_BACK_MIN_KB=1024"
set "VICTORY_THIN=1"
set "VICTORY_THIN_THREADS=3"
set "VICTORY_JOIN_PARTS=4"
set "VICTORY_PORT_CONSTANTS=1"
set "VICTORY_PORT_DESCRIPTORS=1"
set "VICTORY_HEAP_SYNC_AT_SUBMIT=1"
set "VICTORY_SKIP_PARABOLOID_SHADOWS=1"
rem Opcionales para mas FPS extra (0 por defecto para mantener sombras de sol y pelo intactos):
rem   VICTORY_SKIP_HAIR_SIM=constraints  (salta solver de fisica de pelo) o =all (salta todo el pelo)
rem   VICTORY_SKIP_CASCADE_SHADOWS=1     (salta sombras solares en cascada)
if not defined VICTORY_SKIP_HAIR_SIM set "VICTORY_SKIP_HAIR_SIM=0"
if not defined VICTORY_SKIP_CASCADE_SHADOWS set "VICTORY_SKIP_CASCADE_SHADOWS=0"
set "VICTORY_KBM_GTA=1"
set "VICTORY_HELPER_PRIORITY=1"
set "VICTORY_RAW_VIEW_CLAMP=1"
set "VICTORY_PANEL=1"
set "VICTORY_VRAM_STATS=1"
rem Decal defrag + heat-haze + 41 bvh_skinning + 4 RT light-probe passes (VIctory-LITE v5 / Dathinel)
set "VICTORY_SKIP_PIPELINES=02384a60fda6f2d0,731a39171b568298,6b39336022e5e663,81dc252c4d183e30,ced45910ad577dcb,2cb480030989538a,207bf7d2f14a87e6,3cf39f4495b908d0,c7aef9c89f12051f,cb90a66c7fe122aa,96d1ef386a0ddcfb,ca2c77616107b128,822e62ded676ef45,c7213dc64c67638b,d28b4922384831fe,cd34b8dd52ee5c0c,9db486cee396e315,82a2ad6d07417d36,827b309e779552d7,90a0692af4320129,9ffcaff533995118,904e7a51e3fab26c,b8e420aac4197681,dd24ff46af3ae6ee,60b09004fef7f2f1,8f9eb68d0c6dd5cf,71ab19b0a4669299,d3022ba8427bc72c,77edaab306206e9a,4518151afe8c6c09,c968414adaaeb93d,e06a21f3cea46973,b5a672a450b321e2,f16876929fa64f9f,878933b499cfa14d,75bd00da58a1615c,023439f44041b689,aff8936db59182b7,a567b9ef845fb680,409e2cddc90b6d0d,952fd529dd779b27,1a77e876755eff12,64fe9fa3cb71d57f,ce33eeaaf36bce05,cfd83392ec9ae408,3592426e3e9142d8,4a1a6cda9de2974b,14264103296aa43a"

rem --- Iluminacion calibrada para interiores oscuros sin rebote infinito (ONCE=1 + FLOOR=0.75 + FAST=1) + CAS ---
set "VICTORY_AMBIENT=0.9"
set "VICTORY_AMBIENT_ONCE=1"
set "VICTORY_AMBIENT_FAST=1"
set "VICTORY_AMBIENT_FLOOR=0.75"
set "VICTORY_AMBIENT_SHADE=0.55,0.5"
set "VICTORY_AMBIENT_AIR=1.0"
set "VICTORY_AMBIENT_MOST=2.5"
set "VICTORY_AMBIENT_SPECULAR=0"
set "VICTORY_SHADOW_LIFT=0.65"
set "VICTORY_SHARPEN=0.55"

rem --- Log en warn por defecto para no frenar el i7-2600 con prints en cmd (usar Medir_GPU_1050Ti.cmd para perfilar) ---
if not defined VICTORY_LOG set "VICTORY_LOG=warn"
if not defined VICTORY_D3D12_DEBUG set "VICTORY_D3D12_DEBUG=0"
if not defined VICTORY_D3D12_DRED set "VICTORY_D3D12_DRED=0"

for /f %%I in ('powershell -NoProfile -Command "Get-Date -Format yyyyMMdd_HHmmss"') do set "TS=%%I"
set "LOGFILE=%ROOT_DIR%\logs\victory_%TS%.log"
set "VICTORY_LOG_FILE=%LOGFILE%"

(
    echo ============================================================================
    echo  VIctory Pascal - GTX 1050 Ti ^(4 GB^) + Intel Core i7-2600 + SSD Cache
    echo  Juego : %VICTORY_GAME_DIR%\game_scarlett_master.exe
    echo  Cache : %VICTORY_CACHE_DIR%
    echo  Log   : %LOGFILE% ^(UTF-8 directo sin cortes^)
    echo ============================================================================
) > "%LOGFILE%"

type "%LOGFILE%"

"%RUNNER%" run "%VICTORY_GAME_DIR%\game_scarlett_master.exe" --console series-s --execute
set "RC=%ERRORLEVEL%"
(
    echo.
    echo Proceso finalizado con codigo: %RC%
) >> "%LOGFILE%"
echo.
echo Proceso finalizado con codigo: %RC%
echo Log guardado en: %LOGFILE%
echo Presiona cualquier tecla para cerrar esta ventana...
pause >nul
exit /b %RC%

:clean_game_dir
set "VICTORY_GAME_DIR=%VICTORY_GAME_DIR:"=%"
:clean_game_dir_loop
if not defined VICTORY_GAME_DIR goto :eof
if "%VICTORY_GAME_DIR:~-1%"==" " (
    set "VICTORY_GAME_DIR=%VICTORY_GAME_DIR:~0,-1%"
    goto :clean_game_dir_loop
)
if "%VICTORY_GAME_DIR:~-1%"=="\" (
    set "VICTORY_GAME_DIR=%VICTORY_GAME_DIR:~0,-1%"
    goto :clean_game_dir_loop
)
goto :eof
