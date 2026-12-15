@echo off
rem Runs a command inside the environment needed to build Vibe Review on Windows:
rem   - MSVC developer environment (headers for bindgen / whisper.cpp)
rem   - LIBCLANG_PATH for bindgen
rem Usage:  scripts\win-dev.cmd npm --prefix app run tauri dev
rem         scripts\win-dev.cmd cargo test --workspace
setlocal
for /f "usebackq delims=" %%i in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -products * -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VSDIR=%%i"
if not defined VSDIR (
  echo Visual Studio Build Tools with the C++ workload are required. & exit /b 1
)
call "%VSDIR%\VC\Auxiliary\Build\vcvars64.bat" >nul || exit /b 1
if not defined LIBCLANG_PATH set "LIBCLANG_PATH=%ProgramFiles%\LLVM\bin"
if not exist "%LIBCLANG_PATH%\libclang.dll" (
  echo LLVM is required: winget install LLVM.LLVM & exit /b 1
)
%*
