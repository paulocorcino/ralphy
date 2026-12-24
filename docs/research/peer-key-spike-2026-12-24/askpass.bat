@echo off
echo askpass.bat called: %* >> "%~dp0askpass.log"
type "%~dp0passphrase"
echo.
