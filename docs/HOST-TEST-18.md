# Round Instruments 0.2.0-test.18

Close the simulator and exit the tray before running
`round-instruments-0.2.0-test.18-setup.exe` over the existing installation.
Saved profiles, device enrollment and calibration carry over.

If you already set up Test.17, the Windows installer is the only update needed.
Test.18 includes the same firmware and DCS exporter. If you're upgrading from
an earlier test build, follow these steps for the DCS pressure display:

1. Select **Simulator: DCS World** and run **Set up DCS export** with DCS closed.
   Choose your DCS folder under Saved Games.
2. Follow **FLASH-INSTRUCTIONS.md** to update the board. Aircraft scanning
   works with the current firmware. The new pressure display needs the update.

## Choose an aircraft

Select a simulator in the tray, open **Aircraft profiles**, and click
**Scan aircraft**. Pick a profile from the shared list and click
**Use selected profile**, or enable **Match aircraft automatically**. The scan
preserves existing profiles. For a custom install, use **Scan folder** and
select the DCS game folder or the MSFS 2020 Packages folder.

Enter the cockpit with DEMO off. Tray **Status** reports the identified aircraft
and the profile acknowledged by the board. In the F-15C, **REF** shows the
simulator reference pressure in inHg and **EST** identifies estimated pressure
altitude. Live cockpit comparison is pending.
