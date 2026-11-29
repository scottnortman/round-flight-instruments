# Round Instruments Test.18 checklist

Run this on the Windows PC that runs DCS. Use
`round-instruments-0.2.0-test.18-aircraft-scan-bundle.zip` and the connected
Waveshare instrument. This board already has the verified Test.18 firmware
with pressure-display support. Its saved screen is Altimeter and DEMO is off.
Start with the F-15C, then run the optional aircraft-switch and MSFS checks
if those simulators and aircraft are available.

## 1. Install and connect

1. Copy the ZIP to the simulator PC and extract it. Close DCS and MSFS. Click
   the Round Instruments icon near the Windows clock, under the hidden-icons
   arrow if needed, and choose **Exit**. Close any serial terminal, older
   portable connector, or DCS capture tool.
2. Connect the instrument through its **UART USB** port. Run
   `round-instruments-0.2.0-test.18-setup.exe` from the extracted folder.
   Install over the existing Round Instruments installation. Keep
   **Start Round Instruments** selected on the last installer page.
3. Open tray **Status** and check that the first line says
   `Round Instruments 0.2.0-test.18`. Click **OK** to close it. Status is a
   snapshot, so reopen it when you want current readings.
4. In the tray, select **Simulator: DCS World** and check that **Connect
   automatically** is enabled. Reopen **Status** and check for **DCS World**
   and read-only controls. Waiting for DCS export is expected with DCS closed.
5. If the device is already enrolled, continue. If it is missing or this
   Windows account has no enrollment, turn **Connect automatically** off.
   Wait for the connector to close, then choose **Use COM…** for the Waveshare
   CH343 UART and turn **Connect automatically** back on. Windows may assign
   a different COM number on the simulator PC.

## 2. Set up the DCS export

1. With DCS fully closed, choose **Set up DCS export... (close DCS first)**
   from the tray. You can skip this step if the Test.17 exporter is already
   installed in the Saved Games folder used by this DCS instance.
2. Select the folder under **Saved Games** used by your DCS installation,
   such as `C:\Users\you\Saved Games\DCS`. Confirm it contains `Config`
   and `Logs` before selecting it. This folder is where the exporter belongs.
   The DCS game folder containing `Mods` is used for aircraft scanning.
3. Open tray **Status** and read the DCS setup message. It should report
   **Export installed in** and show the `Scripts` folder in the Saved Games
   location you selected. Leave the tray running.

## 3. Scan and select an aircraft

1. Open tray **Aircraft profiles**. Check that **Scan aircraft** and
   **Scan folder…** appear and that there are no aircraft-specific buttons.
2. Click **Scan aircraft** and wait for the results. Look for **F-15C Flaming
   Cliffs**, or the name of the F-15C profile you previously saved. If the
   scan finds no aircraft or misses the F-15C, click **Scan folder…** and
   choose the DCS game installation containing `Mods`. If a manual scan
   is needed, record that in your results.
3. With the same installation and folder, scan again. The second scan should
   add zero profiles. Check that any existing F-15C profile name and gauge
   settings are intact.
4. Select the F-15C in the saved-profiles list and click **Use selected
   profile**. The scan has already saved the generated profile. Close the
   profile window.

## 4. Check F-15C telemetry

1. Start DCS. Load a single-player mission with a powered Flaming Cliffs
   F-15C at a known airfield or a stable air start. Enter the pilot cockpit
   and unpause. Allow a few seconds for the connection.
2. Open tray **Status**. Check for **Receiving live simulator data**, aircraft
   identity `F-15C`, and your profile name and revision **confirmed by board**.
   Close and reopen Status to confirm that **Received frames** increases.
3. On the board, hold near the center of the dial for about one second and
   release to open its screen menu. If **DEMO** is outlined, tap it to turn
   it off. Open the menu again and choose **Altimeter**.
4. At the first steady condition, record the F-15C cockpit **barometric
   altimeter** reading, the board altitude in feet, and the board’s **REF**
   value in inHg. Use the cockpit’s physical altimeter for the comparison.
   The board should display `REF` with a number and `EST PRESS ALT` with
   its altitude. If it continues to show only `MSL`, record that as a
   pressure-display failure for this test.
5. Take an airborne sample at a substantially different, stable height.
   Keep the simulator running while taking both readings. Record the signed
   difference at each point as **board altitude minus cockpit altitude**.
   An air-start mission is sufficient for the airborne sample.
6. Switch to **Combined** and then **DEBUG**. Combined should show the same
   altitude and reference pressure to its displayed precision. DEBUG should
   show `EST ALT FT` and `REF INHG` with fresh ages and state `OK`.
7. In steady flight, spot-check Airspeed for KIAS and Mach, Attitude for
   pitch and bank direction, Heading for magnetic heading, and VSI for
   climb and descent direction. In shallow left and right turns, check that
   the turn indication moves in the matching direction.

**How to judge the altitude comparison.** `REF` is the simulator atmosphere
reference pressure. The board estimates pressure altitude from that value and
geometric height. Changing the F-15C cockpit altimeter setting can change the
cockpit reading independently. Report the original roughly 1,000 ft discrepancy
as resolved, reduced, or still present under the conditions you tested, and
include both pairs of readings. These measurements are needed for live cockpit
qualification.

## 5. Confirm pressure changes with mission weather

1. Make two copies of the same single-player F-15C mission. In DCS Mission
   Editor, open **Time and Weather** and use **Static** weather. Keep the
   aircraft start/location and temperature the same in both copies. Set
   mission **QNH** to **760 mmHg** in one and **735 mmHg** in the other.
   If your editor uses inHg, use **29.92** and **28.94**. The QNH field
   controls the mission's barometric pressure. [DCS User Manual, p. 113](https://www.digitalcombatsimulator.com/upload/iblock/ed6/87v22jwd1xh51i3rgki944xsf503istq/DCS_User_Manual_EN_2020.pdf)
2. Run the higher-pressure copy and then the lower-pressure copy. Use the
   same steady point in each and record the board REF, board altitude, and
   cockpit altitude. A parked, powered aircraft makes the height repeatable.
3. Check whether REF follows the mission pressure. The expected displays
   are approximately **29.92 inHg** and **28.94 inHg**. At the same geometric
   height, the lower pressure should produce a higher board pressure-altitude
   estimate. The second mission should show its own fresh values within a few
   seconds of entering the running cockpit.

## 6. Check recovery and automatic matching

1. Pause DCS for several seconds with Altimeter or DEBUG open. The board
   should lose the live readings or indicate that they are unavailable.
   Unpause and check that altitude and REF return. Restart the mission and
   repeat the live status check.
2. Open **Aircraft profiles** and click **Match aircraft automatically**.
   Return to the F-15C and check **Status** for the correct profile and board
   confirmation.
3. If you have another installed flyable aircraft, load it. Its saved
   matching profile should take over. If it has no matching profile, Status
   should report default gauges. Return to the F-15C and confirm that its
   profile and readings return.
4. If the second aircraft is the stock F/A-18C, compare the board with the
   cockpit standby AAU-52 altimeter. Turn its pressure knob in the cockpit
   and check that board QNH and indicated altitude follow. Record any
   discrepancy separately from the F-15C.

## 7. Optional MSFS 2020 check

1. Close DCS and select **Simulator: MSFS 2020** from the tray.
2. Open **Aircraft profiles** and click **Scan aircraft**. If necessary,
   choose **Scan folder…** and point it to the MSFS 2020 Packages folder
   containing `Official` and `Community`.
3. Select a stock aircraft you can load and click **Use selected profile**.
   Load its cockpit with the board out of DEMO. Check **Status** for the
   detected aircraft and confirmed profile.
4. Compare indicated altitude, cockpit QNH, KIAS, attitude, heading, and
   VSI with the cockpit. Pause and resume. Return the tray to
   **Simulator: DCS World** when finished if that is your usual source.

## 8. Record what happened

Copy the table and fill in the readings. Mark checks you could not run as
**Skipped**. Record the simulator build, mission and map, profile name and
revision, and whether discovery needed **Scan folder…**.

| Run | Mission pressure | Cockpit altitude (ft) | Board altitude (ft) | Board REF (inHg) | Board minus cockpit (ft) |
| --- | --- | ---: | ---: | ---: | ---: |
| Parked or first steady point | | | | | |
| Airborne or second steady point | | | | | |
| Same start, higher pressure | | | | | |
| Same start, lower pressure | | | | | |

If a check fails, reproduce it and choose **Export diagnostics...** from
the tray. Save the ZIP path shown in the confirmation. Include the first
failing step, expected and observed behavior, and a photo or screenshot of
the cockpit, board, or tray Status as applicable.

| Symptom | Check |
| --- | --- |
| **Waiting for DCS export** in a running cockpit | Check the Saved Games path in Status and confirm it belongs to the DCS instance you launched. Close other DCS capture tools and older connectors. |
| DCS frames arrive but the board cycles demo readings | Hold the board center for one second, release, and turn **DEMO** off. |
| Correct aircraft identity but default gauges | Reopen **Aircraft profiles**, select the aircraft from the list, and click **Use selected profile**. Recheck the profile confirmation in Status. |
| F-15C altitude and Mach appear, but **REF** is absent | Confirm Test.18 is running and rerun **Set up DCS export** with DCS closed. Then restart the mission, check **DEBUG**, and export diagnostics if REF is still absent. |
