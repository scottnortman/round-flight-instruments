# Round Instruments 0.3.1-test.21

## Update and fly

1. Close the simulator and exit Round Instruments from its tray icon. Run
   `round-instruments-0.3.1-test.21-setup.exe` over your installation. Use the
   same board firmware as v0.3.0.
2. Start Round Instruments and connect the gauge's UART USB cable. The tray
   confirms the protocol on a single compatible gauge and remembers its
   USB identity. Existing enrolled gauges are already remembered.
3. For DCS, the tray sets up export when DCS is closed and it finds one
   initialized DCS folder under Windows Saved Games. If this is the first
   time DCS has run, open it once, exit, and check **Status** for **Export
   ready** before reopening it.
4. Start DCS World or MSFS 2020 and enter a cockpit with DEMO off. The tray
   follows the running simulator, matches the exact aircraft identity and
   sends its settings to the gauge. **Status** shows the identity and the
   board's profile confirmation.
5. Open **Aircraft profiles** to see the populated list. Start a different
   aircraft and check **Status** again to verify that the profile follows it.
   Repeat in the other simulator if both are installed.

## When a choice is needed

- With multiple gauges attached, choose the COM port under **Settings >
  Gauge** once. The tray remembers the selected gauge by USB identity.
- With multiple or custom DCS Saved Games folders, close DCS and use
  **Settings > Set up DCS export** to choose the folder with `Config` and
  `Logs`. Existing export hooks are backed up and preserved.
- Automatic simulator selection keeps the current choice when both simulators
  are open. Set a fixed preference under **Settings > Simulator** if needed.
- Use **Aircraft profiles > Scan folder** for a custom aircraft installation.
  Scans preserve previously saved profiles and add missing ones. For
  unrecognized aircraft the gauges use the simulator's standard available
  readings. Aircraft-specific cockpit fields need a supported binding.

MSFS scanning uses `aircraft.cfg` for selectable aircraft titles and
`flight_model.cfg` for indicated airspeed display range when available.
The scan applies a dial range without assigning aircraft V-speed markings.
