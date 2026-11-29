# Round Instruments 0.2.0-test.17

## Update

1. Close the simulator and exit the Round Instruments tray. Run
   `round-instruments-0.2.0-test.17-setup.exe` over the existing installation.
2. For DCS, select **Simulator: DCS World** and run **Set up DCS export** from
   the tray with DCS closed. Choose the DCS folder under Saved Games. This
   updates the exporter and keeps existing export hooks.
3. Follow **FLASH-INSTRUCTIONS.md** for the new pressure display on the board.
   The tray's aircraft scan works with the existing firmware. Enrollment and
   IMU calibration carry over.

## Scan and use an aircraft

1. Choose **Aircraft profiles… → Scan aircraft** from the tray. The scan uses
   the simulator selected in the tray. The list shows the generated profiles
   alongside profiles you already saved.
2. Select your aircraft and click **Use selected profile**. You can also click
   **Match aircraft automatically** once to let the tray follow aircraft
   switches. There is no separate save step for generated profiles.
3. Enter the cockpit and turn DEMO off on the board. **Status** shows the
   detected aircraft and profile confirmation from the board.

If automatic scan misses a custom install, click **Scan folder…** and choose the
DCS World installation containing `Mods`, or the MSFS 2020 Packages folder
containing `Official` and `Community`. The scan also looks for DCS aircraft
mods under the configured Saved Games folder. It only discovers aircraft with
readable local metadata. A rescan keeps existing profile settings and bindings.

F-15C and Hornet use their bundled mappings. Other DCS aircraft use standard
exports and default scales. MSFS scans selectable aircraft titles and uses
standard SimVars. You can edit the display settings or import a tailored profile.

## F-15C cockpit check

The altimeter shows **REF** in inHg from the simulator and marks calculated
pressure altitude **EST**. The calculation uses the reported atmosphere
reference pressure and geometric height. The Flaming Cliffs cockpit setting
is unavailable through the export used here, so the reading may differ from
the cockpit after adjustment or in nonstandard temperatures.

With the new firmware and exporter, check the altitude against the cockpit at
two heights in the same mission. If possible, test a second mission with a
different weather pressure and verify that **REF** changes. If a discrepancy
remains, export diagnostics and include the cockpit reading, displayed reading,
and mission pressure.
