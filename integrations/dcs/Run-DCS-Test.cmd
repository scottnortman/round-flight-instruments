@echo off
setlocal
cd /d "%~dp0"
echo Close the installed Round Instruments tray and all other DCS capture tools first.
echo This portable test is read-only. Press Ctrl+C to stop; send back test-data afterwards.
if not exist "%LOCALAPPDATA%\RoundFlightInstruments\device.json" (
  echo Existing board enrollment was not found. See START-HERE.md before continuing.
  pause
  exit /b 1
)
"%~dp0instrument-connector.exe" run --config "%LOCALAPPDATA%\RoundFlightInstruments\device.json" --dcs 127.0.0.1:7790 --sixpack --log-dir "%~dp0test-data\logs"
set "rfi_result=%errorlevel%"
pause
exit /b %rfi_result%
