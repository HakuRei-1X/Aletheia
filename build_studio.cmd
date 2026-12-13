@echo off
setlocal
cd /d "%~dp0studio"
echo Aletheia (Tauri preview) - Windows 10 / 11 x64
where npm >nul 2>&1
if errorlevel 1 (
 echo ERROR: Node.js not found. Install Node.js 22 or newer first.
 pause
 exit /b 1
)
call npm --prefix ui ci
if errorlevel 1 goto failed
call npm --prefix ui run build
if errorlevel 1 goto failed
rem Keep the builder's user folder and checkout path out of the shipped exe
rem (Rust records source paths for panic messages).
set "RUSTFLAGS=%RUSTFLAGS% --remap-path-prefix=%USERPROFILE%\.cargo\registry\src=cargo --remap-path-prefix=%~dp0=sl-envy\ --remap-path-prefix=%USERPROFILE%=~"
cargo build --release --locked
if errorlevel 1 goto failed
echo Build succeeded: studio\target\release\aletheia.exe
echo The Windows MSVC target links the WebView2 loader. WebView2 Runtime is required.
echo FFmpeg must be beside Aletheia or in PATH.
pause
exit /b 0
:failed
echo BUILD FAILED. See the errors above.
pause
exit /b 1
