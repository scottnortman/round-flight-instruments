@echo off
setlocal
cd /d "%~dp0"
echo This captures decoded DCS telemetry without a board. Close other DCS receivers first.
echo Press Ctrl+C to stop; send back test-data afterwards.
"%~dp0instrument-connector.exe" run --desktop "%~dp0desktop-cli.exe" --dcs 127.0.0.1:7790 --sixpack --log-dir "%~dp0test-data\logs"
set "rfi_result=%errorlevel%"
pause
exit /b %rfi_result%
