@echo off
setlocal

set SCRIPT_DIR=%~dp0
set ROOT_DIR=%SCRIPT_DIR%..
set FRONTEND_DIR=%ROOT_DIR%\src\updater\gui\frontend
set RUST_DIR=%ROOT_DIR%\rust
set OUTPUT_DIR=%ROOT_DIR%\dist

echo [1/3] Building Vue frontend...
cd /d "%FRONTEND_DIR%"
call npm run build
if %ERRORLEVEL% neq 0 (
    echo [ERROR] Frontend build failed.
    exit /b 1
)

echo [2/3] Building Rust release binaries...
set PATH=%USERPROFILE%\.cargo\bin;%PATH%
cd /d "%RUST_DIR%"
cargo build --release
if %ERRORLEVEL% neq 0 (
    echo [ERROR] Cargo build failed.
    exit /b 1
)

echo [3/3] Copying single-file executables to dist\...
if not exist "%OUTPUT_DIR%" mkdir "%OUTPUT_DIR%"
copy /y "%RUST_DIR%\target\release\updater_gui.exe" "%OUTPUT_DIR%\updater_gui.exe" >nul
copy /y "%RUST_DIR%\target\release\updater.exe" "%OUTPUT_DIR%\updater.exe" >nul

echo.
echo Build successful!
echo   GUI (single-file): %OUTPUT_DIR%\updater_gui.exe
echo   CLI (single-file): %OUTPUT_DIR%\updater.exe
