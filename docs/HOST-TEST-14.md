# Round Instruments 0.2.0-test.14 - MSFS and DCS tray app

For DCS with your existing hardware, open DCS-HARDWARE-SETUP.txt beside this
file, from Start > Round Instruments > DCS hardware setup, or from the tray's
DCS hardware setup instructions command. All three open the same instructions.

Install round-instruments-0.2.0-test.14-setup.exe on the simulator PC over the
existing app. Close DCS and exit the old Round Instruments tray first. Keep the
board plugged into its UART USB connection. Enrollment, settings, profiles and
calibration are retained. No uninstall, USB driver update, firmware flash,
Rust, Python or SDK installation is needed for an existing v0.2.0 setup.

This build adds Simulator: DCS World and Simulator: MSFS 2020 to the tray.
The chosen source is saved across restarts. Existing installations start with
MSFS selected until you explicitly choose DCS. Changing a profile's Simulator
field does not change the tray's selected source.

DCS runs through the tray with automatic recovery and the enrolled hardware.
Set up DCS export from the tray once, with DCS closed, then enter a powered
F/A-18C cockpit. No portable connector launcher or console is needed. Do not
run the old Run-DCS-Test.cmd at the same time as the tray.

DCS is read-only in this build. The read-only menu item is checked and disabled
while DCS is selected. MSFS control preferences are retained separately from
this restriction. DCS aircraft profiles can be delivered to the board; only a
profile for the selected simulator is sent. Other-simulator profiles are retained
but skipped, and default gauges are used. Profile choice remains manual.

Live F/A-18C comparison is still required. Standby altitude/QNH/slip bindings
are experimental. Pressure altitude and turn rate are unavailable. Flight-model
attitude is not a failure/cage-aware copy of the standby attitude indicator.

To return to MSFS, close DCS and choose Simulator: MSFS 2020 in the tray. Select
the appropriate MSFS aircraft profile if used. The bundled SimConnect runtime
and existing MSFS workflow remain available. See guides/MSFS-TEST-13.md for
profile and cockpit comparison details for the existing firmware.

Use tray Export diagnostics after a problem. The ZIP includes the selected
source, app version, DCS setup report and recent connector logs.
