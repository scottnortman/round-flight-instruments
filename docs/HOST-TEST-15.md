# Round Instruments 0.2.0-test.15 — F-15C test

Install `round-instruments-0.2.0-test.15-setup.exe` on the simulator PC over the
existing app, with DCS closed and the old tray app exited. Enrollment, saved
profiles, simulator selection and calibration are retained.

For the Flaming Cliffs F-15C, follow `guides/DCS-F15C-TEST.md`. This adds the
F-15C preset, Mach, explicit MSL altitude and derived heading turn rate.
Mach/MSL require the included new board firmware; Windows setup does not flash
the board. Follow `FLASH-INSTRUCTIONS.md` from the extracted complete package.
Without that update the original supported gauges, plus F-15C turn/slip, remain
available. Tray Status reports the needed firmware update.

With DCS closed, use the tray's DCS export setup again to copy the updated
adapter into your actual Saved Games folder. Then select Simulator: DCS World.
In Aircraft profiles choose New F-15C profile, Save profile and Use on connected
board. Check Status for its acknowledged name and revision. Turn DEMO off on
the board, enter the F-15C cockpit and unpause. Do not run a separate portable
connector alongside the tray.

The F-15C preset uses a 1,000 KIAS scale and no light-aircraft colored arcs. Jet
high-speed indication is complemented by Mach, which is a separate exported
quantity. MSL is explicitly geometric sea-level altitude, not a verified copy
of the cockpit barometric altimeter. QNH remains unavailable in the F-15C.
Live cockpit comparison of the new readings is still required.

DCS remains read-only. Select Simulator: MSFS 2020 to return to the existing
MSFS workflow, with the corresponding profile. See `guides/MSFS-TEST-13.md`.
Use Export diagnostics from the tray after any problem.
