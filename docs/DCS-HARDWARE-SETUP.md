# DCS with your connected Round Instruments hardware

Follow `START-HERE.txt` in your package for the current setup. The
[Test.22 setup guide](HOST-TEST-22.md) describes the tray window and automatic
DCS export setup. The steps below document Test.15.

For the Flaming Cliffs F-15C, start with the [test.15 F-15C guide](DCS-F15C-TEST.md).
Its Mach/MSL features need the new firmware. The Hornet workflow below works
with the original accepted firmware and remains available in test.15.

These instructions assume the board already works with the installed Windows
tray app. Perform every step below on the PC that runs DCS. The development PC
does not need DCS. You need the new 0.2.0-test.15 installer, not the older
portable DCS ZIP. The previous tray did not have a DCS source selector.

## 1. Update the tray app you already use

1. Leave the instrument powered and plugged into the same UART USB connection
   you normally use. Do not move it to a programming/debug USB connector.
2. Close DCS completely, returning to the Windows desktop.
3. Near the Windows clock, click the up arrow for hidden icons if needed.
   Click the Round Instruments icon, then choose Exit. Closing a Status window
   does not exit the tray app. Close any old Run-DCS-Test.cmd console or serial
   terminal too; only the tray should own the board.
4. Run round-instruments-0.2.0-test.15-setup.exe. Install into the existing
   Round Instruments location. Do not uninstall or delete app data first.
   Leave Start Round Instruments selected at the end of setup.
5. Open the tray menu and choose Status. The first line must read
   Round Instruments 0.2.0-test.15. Close Status with OK.
6. Open the tray menu again. You must see Simulator: DCS World and
   Set up DCS export... (close DCS first). If these are missing, the old app
   is still running or you launched the older installer. Exit it and repeat
   steps 4-5 with the new installer.

Your board enrollment is retained. Do not flash the board, erase calibration,
install a USB driver, or install Rust/Python/SimConnect to perform this update.
The accepted v0.2.0 firmware already supports this connection.

## 2. Select DCS as the source

1. Click the tray icon and choose Simulator: DCS World. This is the actual
   source selector. Choosing DCS inside Aircraft profiles only labels a profile.
2. Reopen the menu and check that Simulator: DCS World has a checkmark.
3. Check Connect automatically. If it has no checkmark, click it once to enable
   it. Leave it enabled for normal use.
4. Open Status. Selected simulator must say DCS World and Controls must say
   Read-only (DCS controls are not enabled). DCS does not need SimConnect.dll.
5. If DCS is not running yet, Waiting for DCS export is expected. A USB
   connection alone does not mean simulator data is arriving.

## 3. Set up the DCS export once

DCS needs a small export script in its own Saved Games folder to send readings
to the tray app. The app does this from its menu; no PowerShell command is needed.
If you installed the earlier portable script, repeat this setup to update it.
The helper recognizes the existing hook and does not add a duplicate.

1. Keep DCS completely closed. Keep the new tray running.
2. In File Explorer, open your Windows user folder, then Saved Games.
   Look for DCS or DCS.openbeta. Open it and confirm it contains Config and Logs.
   If several DCS folders exist, use the one belonging to the DCS shortcut you
   actually fly; its Logs/dcs.log changes when that installation runs.
   Custom Saved Games locations are supported by selecting that folder explicitly.
3. Click the tray icon and choose Set up DCS export... (close DCS first).
4. In the folder chooser, navigate to and select that DCS or DCS.openbeta folder,
   then click OK. You may paste its full path into the folder box.
   Example: C:\Users\YOUR-NAME\Saved Games\DCS.
   Select DCS itself, not its Scripts child, not Saved Games, and not the large
   DCS game installation containing bin or bin-mt. The app rejects folders that
   lack Config and Logs. If these do not exist, start DCS once, exit it, and retry.
5. Wait a few seconds, then open tray Status. Under DCS setup, look for
   Export installed in followed by the selected Scripts path and
   Previous files preserved in followed by a backup path.
   If it reports failure, read the displayed reason, correct it and repeat setup.

The helper copies RoundInstrumentsExport.lua into Scripts and adds one loader
to Export.lua. Existing export integrations are retained and previous files are
backed up under Scripts/RoundInstruments-backups. No DCS-BIOS install is required.
This setup is needed once per DCS Saved Games folder, or after a script update.

## 4. Put the physical instrument in live mode

1. Keep the tray running with DCS selected and Connect automatically enabled.
2. On the instrument, hold the center of the screen for about one second to
   open the screen menu. Select Altimeter for the first comparison.
3. Hold the center again, release, and tap DEMO if it is outlined/active.
   The DEMO AUTO or DEMO IMU caption must disappear. This turns DEMO off.
   Changing screens alone does not turn DEMO off. Demonstration motion is not
   evidence of a DCS connection.
4. If Status says the device is not enrolled or absent, first confirm the UART
   USB cable is connected. Turn Connect automatically off in the tray, wait
   about eight seconds for the connection to stop, then choose Use COM...
   for your Waveshare UART device. Re-enable Connect automatically.
   If no Waveshare device appears, check the cable/USB connection in Device
   Manager. An already-working installation normally needs no re-enrollment.

## 5. Start DCS and check live readings

1. Start DCS normally. Begin with a single-player, parked, powered F/A-18C
   cockpit, such as a hot-start mission. Enter the cockpit and unpause DCS.
   Do not begin from the main menu, a spectator view, or a cold unpowered cockpit.
2. Wait a few seconds. Open tray Status. The DCS data stream should say
   Receiving live simulator data and Received frames should increase when you
   reopen Status. Status is a snapshot; close and reopen it to refresh.
3. Compare board altitude and QNH with the Hornet's small standby AAU-52
   altimeter and its pressure window. Do not compare against HUD radar altitude.
4. Using the mouse in DCS, turn the standby altimeter's pressure knob. Pause
   briefly at a few settings, including 29.92 inHg, and confirm that both board
   QNH and indicated altitude follow. Take a photo showing expected cockpit
   values and a photo of the board if they disagree.
5. Try the board's Attitude, Airspeed, Heading, VSI and Combined screens.
   Parked airspeed/VSI may be near zero. Use DEBUG to inspect numbers if a
   reading exceeds a dial's current scale. Missing turn rate/pressure altitude
   are expected. Do not use board pressure editing: DCS is read-only.
6. Pause and resume DCS; leave and re-enter the cockpit; restart the mission.
   Readings should become unavailable when appropriate and recover with fresh
   data. DEMO must stay off. Do not launch the old portable DCS connector too.

The current Hornet bindings still need your live comparison. Other aircraft except the F-15C
currently provide generic attitude, airspeed, magnetic heading and VSI; their
standby altimeter/QNH bindings have not been added.

## 6. Optional: change dial scales with a DCS aircraft profile

Default gauges work without a profile. To configure scales, open Aircraft
profiles from the tray, create or select a profile, and set Simulator to
DCS World (live, read-only). Enter your aircraft/variant identity and your
desired scales; do not invent certified speed limits. Save and click Use on
connected board. Check tray Status for the name/revision confirmed by board.
The tray must still have Simulator: DCS World selected. An MSFS profile is kept
but skipped in DCS; default gauges are used instead. Profile selection is manual
and must match the aircraft you fly. Changing scales does not add missing data.

## If something does not work

- DCS still says future adapter: check Status for 0.2.0-test.15. The older
  installed app and portable connector package are different products.
- Waiting for DCS export: verify the successful setup report points to the
  Saved Games folder used by your DCS instance. Restart DCS after setup, enter
  a powered cockpit and unpause. Start with single-player; server export
  restrictions can prevent data. Close any portable connector or raw-capture
  tool using the same UDP port. Do not add a firewall rule for this local link.
- Connector repeatedly exits: open Status, then Open diagnostics folder and
  inspect last-message.txt. Confirm only one Round Instruments connector or
  capture tool is running and the board is connected.
- Frames arrive but the board shows demonstration values: turn DEMO off.
- Altitude/QNH differs: compare against the standby AAU-52, record the exact
  setting and send photos. These mappings remain experimental.
- Setup reports UTF-16: preserve Export.lua and its other integrations; send
  the setup report before changing the file's encoding by hand.

After reproducing a problem, click tray Export diagnostics..., wait for the
Saved diagnostics message, then copy the ZIP from the displayed path. Include
it with the DCS version, mission, aircraft, board screen, DEMO state and the
expected/observed readings. No separate command-line capture is needed for the
first report. Diagnostics include the app version, selected source, export
setup report and recent connector logs. USB serial and local paths are included.

## Next time you fly / returning to MSFS

Leave the board connected, start the tray if needed, verify DCS is selected and
launch DCS. The source choice and enrollment persist. Do not reinstall the export
for every flight. To return to MSFS, choose Simulator: MSFS 2020 in the tray and
select your MSFS profile if used. To remove the DCS hook, close DCS and remove
only the Round Instruments dofile line/block from Scripts/Export.lua; preserve
other integrations. Uninstalling the Windows tray does not remove DCS exports.
