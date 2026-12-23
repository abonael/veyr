@echo off
setlocal
rem Builds Veyr and packs release\Veyr-<version>-Windows.zip.
rem Usage: Build.cmd         builds the launcher, and the game host if it is missing
rem        Build.cmd host    builds the game host again as well
cd /d "%~dp0"
set "VER=0.9.10"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>&1 || (echo Rust was not found. Install it from rustup.rs & goto fail)
if /i "%~1"=="host" goto host
if exist engine\veyr-host.exe goto launcher
:host
set "DXC="
for /d %%D in ("%ProgramFiles(x86)%\Windows Kits\10\bin\10.*") do if exist "%%D\x64\dxc.exe" set "DXC=%%D\x64\dxc.exe"
if not defined DXC (echo dxc.exe was not found. Install the Windows 11 SDK. & goto fail)
rem The build id is part of the shader cache key. Changing it makes every player prepare shaders again.
set "VODKA_BUILD_ID=veyr-0.8.9"
echo Building the game host. This can take a long time and several GB of RAM.
pushd VeyrHost
cargo +stable build --release --locked -p larp --bin veyr-host --target x86_64-pc-windows-msvc
if errorlevel 1 (popd & goto fail)
popd
copy /Y "VeyrHost\target\x86_64-pc-windows-msvc\release\veyr-host.exe" engine\veyr-host.exe >nul || goto fail
:launcher
echo Building the launcher.
cargo +stable build --manifest-path portable\Cargo.toml --release --locked --target-dir portable\target || goto fail
set "NEW=portable\target\release\veyr.exe"
start "" /wait "%NEW%" --smoke
if errorlevel 1 (echo The interface self-check did not pass. See portable\target\release\smoke.json & goto fail)
set "PACK=release\Veyr-%VER%"
if exist "%PACK%" rmdir /s /q "%PACK%"
mkdir "%PACK%" || goto fail
copy /Y "%NEW%" "%PACK%\Veyr.exe" >nul || goto fail
copy /Y LICENSE "%PACK%\" >nul || goto fail
xcopy /e /i /q /y package "%PACK%" >nul || goto fail
xcopy /e /i /q /y engine "%PACK%\engine" >nul || goto fail
del /q "release\Veyr-%VER%-Windows.zip" 2>nul
"%SystemRoot%\System32\tar.exe" -a -cf "release\Veyr-%VER%-Windows.zip" -C release "Veyr-%VER%" || goto fail
echo.
echo Done: release\Veyr-%VER%-Windows.zip
exit /b 0
:fail
echo.
echo The build stopped.
exit /b 1
