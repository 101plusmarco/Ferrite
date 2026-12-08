@echo off
rem Builds dist\FerriteSetup-<version>.exe: Ferrite's installer for Windows,
rem and next to it FerriteSetup-<version>.exe.sha256, its checksum (for
rem anyone downloading it to check they got exactly this file).
rem It builds Ferrite, the uninstaller and the setup program, then
rem ferrite-pack appends the first two to the setup program as a ZIP archive
rem (a self-extracting ZIP's layout, which ZIP tools and scanners can open).
setlocal
cd /d "%~dp0"

rem Paths on the building PC (its user folder, where the code is) stay out of
rem the programs: file names in panic messages start at "~" or "ferrite".
set "REMAP=--config "build.rustflags=['--remap-path-prefix=%USERPROFILE%=~','--remap-path-prefix=%CD%=ferrite']""
rem (The same for C code built along the way, such as Opus: MSVC's file-name trim.)
set "CFLAGS=/d1trimfile:%USERPROFILE%\"

cargo build --release %REMAP% -p ferrite || exit /b 1
cargo build --release %REMAP% -p ferrite-setup || exit /b 1

rem The installer's name carries the version (the workspace's, in Cargo.toml).
set "VER="
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version = " Cargo.toml') do if not defined VER set "VER=%%~v"
if not defined VER (echo Couldn't read the version from Cargo.toml & exit /b 1)

if not exist dist mkdir dist
target\release\ferrite-pack.exe target\release\ferrite-setup.exe "dist\FerriteSetup-%VER%.exe" || exit /b 1
powershell -NoProfile -Command "$h = (Get-FileHash -Algorithm SHA256 'dist\FerriteSetup-%VER%.exe').Hash.ToLower(); Set-Content -Encoding ascii 'dist\FerriteSetup-%VER%.exe.sha256' ($h + '  FerriteSetup-%VER%.exe')" || exit /b 1
echo.
echo Built dist\FerriteSetup-%VER%.exe
type "dist\FerriteSetup-%VER%.exe.sha256"
