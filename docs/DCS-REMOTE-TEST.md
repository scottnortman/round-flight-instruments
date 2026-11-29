# Portable F/A-18C read-only test

For hardware with the installed tray app, use the new test.14 installer and
[DCS hardware setup](DCS-HARDWARE-SETUP.md). The tray now selects DCS directly.
The portable console procedure below is an alternative diagnostic workflow;
do not run it at the same time as the tray.

Run this package on the **DCS simulator PC**. DCS is not needed on the development
PC. No Rust, Python, MSFS SDK, SimConnect installation or new firmware is needed
on the simulator PC. The accepted v0.2.0 firmware can receive these T2 frames.

This is an experimental portable test, separate from the installed MSFS app.
No cockpit controls are sent. Pressure altitude/turn remain unavailable, and
Hornet standby-altimeter mappings still need live cockpit comparison.

## 1. Extract and install the export

Extract the complete ZIP into a writable folder. Verify its checksum against
the accompanying `SHA256SUMS.txt`. Close DCS before changing its export script.
From PowerShell in the extracted folder, use your actual DCS Saved Games path:

```powershell
.\Install-DCS-Export.ps1 -SavedGamesDirectory "$env:USERPROFILE\Saved Games\DCS"
```

Use `DCS.openbeta` or your custom directory if that is where this installation
stores its Saved Games data. The helper preserves existing files in
`Scripts\RoundInstruments-backups`, keeps the original Export.lua bytes and
adds the hook once. It does not replace other export integrations.

If your PowerShell policy blocks unsigned scripts, use the manual procedure:
back up `Scripts\Export.lua`, copy `RoundInstrumentsExport.lua` beside it, and
append the following line to Export.lua, preserving its other contents:

```lua
dofile(lfs.writedir() .. "Scripts/RoundInstrumentsExport.lua")
```

To disable this adapter, remove that loader line/block. Retain all other export
lines. Restore a backup only after checking for any later edits by other tools.

## 2. Five-minute cockpit comparison

1. Enter a parked, powered **F/A-18C** cockpit. Confirm DEMO is off on the board.
   Close the installed Round Instruments tray so it releases the serial port.
2. Double-click `Run-DCS-Test.cmd`. It reads the existing installed app's board
   enrollment without modifying it. Keep its console open.
3. Compare the board's Altimeter/Combined readings with the **standby AAU-52**
   altimeter and its pressure window. Photograph both displays and note the
   simulator version, mission, aircraft state and displayed QNH/altitude.
4. Turn the standby pressure knob with the mouse. Record a few settled settings,
   including 29.92 and a tenths/whole-inch transition. This is aircraft-to-board
   readback only: editing pressure on the board remains disabled.
5. Pause/resume, leave/re-enter the cockpit, then restart the mission. Confirm
   the board recovers with current readings. End with Ctrl+C in the console.

If the board is unavailable, run `Run-DCS-Desktop-Test.cmd` instead. It exercises
the same connector against the bundled desktop receiver and records decoded
telemetry, without opening a serial port. A missing source never falls back to DEMO.

If no enrollment exists, run `instrument-connector.exe devices`, then explicitly
enroll the correct CH343 UART port into a **new** configuration file. Enrollment
does not write firmware/settings. Use that file with the documented connector
command; do not overwrite the installed app's device.json.

Only one receiver may use UDP port 7790 at a time. Close the portable connector
before running raw capture, and close it before returning to the MSFS tray.
The tray's normal settings and installed executables are not changed.

## 3. Raw capture for mapping diagnosis

After the comparison, close its console and run a short capture in PowerShell:

```powershell
.\Capture-DCS-Export.ps1 -DurationSeconds 60
```

This uses no board and stores the original bounded export packets in `test-data`.
During the minute, turn the standby pressure knob across the same test settings
and note the settled cockpit values/times. Raw captures let development reproduce
the exact drum positions rather than infer them from decoded output.

Send back the `test-data` folder and the comparison notes/photos. The folder
contains bounded connector logs and any raw capture; it contains no simulator
installation, firmware backup or personal DCS account credentials.

## Expected limitations

- Altitude/QNH follow the standby AAU-52, independently of HUD BARO/RDR selection.
- Pressure altitude and turn rate are missing. Slip and native attitude signs,
  animated drum carries, failures and caged/cold behavior still need live checks.
- Existing gauge scales remain in force. Use DEBUG numeric telemetry for values
  beyond a dial's configured range; a DCS-specific live profile is not yet applied.
- No trial activation or DCS install is required on the development PC. We will
  use these captures as fixtures and perform live checks on the simulator PC.
