@echo off
setlocal enabledelayedexpansion

:: ============================================================================
:: Voodoo Rust (alias: voodoo) - Windows Automatic Dependency Installer (.bat)
:: Usage:
::   install_all.bat             -> Interactive prompt (Full vs Core Desktop)
::   install_all.bat --all       -> Unattended install (Core + WebAssembly + Jolt C++)
::   install_all.bat --minimal   -> Core Windows native build tools + Rust only
:: ============================================================================

title Voodoo Rust - Automatic Environment Installer
echo.
echo ============================================================================
echo   VOODOO RUST (alias: voodoo) - Automatic Windows Setup
echo ============================================================================
echo.

set "MODE=ASK"
if /I "%~1"=="--all" set "MODE=ALL"
if /I "%~1"=="--minimal" set "MODE=MINIMAL"

if "%MODE%"=="ASK" (
    echo Select installation profile:
    echo   [1] Full Stack (Git, Rust, VS C++ Build Tools, CMake, Python, Emscripten, JoltPhysics)
    echo   [2] Core Desktop Only (Git, Rust 1.85+, VS C++ Build Tools, CMake)
    echo.
    set /p "CHOICE=Enter 1 or 2 [default 1]: "
    if "!CHOICE!"=="2" (
        set "MODE=MINIMAL"
    ) else (
        set "MODE=ALL"
    )
)

where winget >nul 2>&1
if errorlevel 1 (
    echo [ERROR] winget was not found on this Windows system.
    echo Please install "App Installer" from the Microsoft Store and re-run this script.
    exit /b 1
)

echo [1/6] Checking Git...
where git >nul 2>&1
if errorlevel 1 (
    echo Installing Git via winget...
    winget install --id Git.Git -e --source winget --accept-package-agreements --accept-source-agreements
) else (
    echo   OK: Git already installed.
)

echo [2/6] Checking CMake and Python 3...
where cmake >nul 2>&1
if errorlevel 1 (
    echo Installing CMake via winget...
    winget install --id Kitware.CMake -e --source winget --accept-package-agreements --accept-source-agreements
) else (
    echo   OK: CMake already installed.
)

where python >nul 2>&1
if errorlevel 1 (
    echo Installing Python 3.12 via winget...
    winget install --id Python.Python.3.12 -e --source winget --accept-package-agreements --accept-source-agreements
) else (
    echo   OK: Python already installed.
)

echo [3/6] Checking Visual Studio Build Tools 2022 (MSVC C++ Workload)...
if not exist "%ProgramFiles(x86)%\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" (
    if not exist "%ProgramFiles%\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" (
        echo Installing Visual Studio 2022 C++ Build Tools...
        winget install --id Microsoft.VisualStudio.2022.BuildTools -e --source winget --accept-package-agreements --accept-source-agreements --override "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
    ) else (
        echo   OK: Visual Studio 2022 Community C++ tools detected.
    )
) else (
    echo   OK: Visual Studio 2022 Build Tools detected.
)

echo [4/6] Checking Rustup & Rust Toolchain (Edition 2024 / 1.85+)...
where rustup >nul 2>&1
if errorlevel 1 (
    echo Installing Rustup via winget...
    winget install --id Rustlang.Rustup -e --source winget --accept-package-agreements --accept-source-agreements
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
)
call rustup default stable
call rustup update stable
call rustup target add wasm32-unknown-emscripten
call rustup target add aarch64-linux-android

if /I "%MODE%"=="MINIMAL" goto :DONE

echo [5/6] Bonus: Setting up Emscripten SDK (emsdk 4.0+ for WebGPU / WebGL2)...
set "EMSDK_DIR=%USERPROFILE%\emsdk"
if not exist "%EMSDK_DIR%\emsdk.bat" (
    git clone https://github.com/emscripten-core/emsdk.git "%EMSDK_DIR%"
)
pushd "%EMSDK_DIR%"
call emsdk.bat install latest
call emsdk.bat activate latest
call emsdk_env.bat
popd

echo [6/6] Bonus: Cloning & Building JoltPhysics C++ (JOLT_PHYSICS_DIR)...
set "JOLT_DIR=%USERPROFILE%\JoltPhysics"
if not exist "%JOLT_DIR%\Build\CMakeLists.txt" (
    git clone https://github.com/jrouwe/JoltPhysics.git "%JOLT_DIR%"
)
cmake -S "%JOLT_DIR%\Build" -B "%JOLT_DIR%\Build\out" -DCMAKE_BUILD_TYPE=Release -DCROSS_PLATFORM_DETERMINISTIC=ON -DENABLE_ALL_WARNINGS=OFF
cmake --build "%JOLT_DIR%\Build\out" --config Release -j
setx JOLT_PHYSICS_DIR "%JOLT_DIR%" >nul

:DONE
echo.
echo ============================================================================
echo   Voodoo Rust setup finished!
echo   Open a NEW terminal so updated PATH and JOLT_PHYSICS_DIR variables load.
echo   Launch editor:
echo     cargo run -p voodoo-editor --release
echo   Or with full Jolt C++ physics:
echo     cargo run -p voodoo-editor --release --features voodoo-physics/jolt-cpp
echo ============================================================================
echo.
endlocal
