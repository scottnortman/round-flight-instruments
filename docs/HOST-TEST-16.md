# Round Instruments 0.2.0-test.16 — aircraft profiles

Use this build instead of test.15 for your next DCS test. Aircraft data bindings
and exact matching now live in profiles. Display rendering, telemetry units,
freshness limits and the board firmware are unchanged from test.15.

## Update once

1. Close DCS and exit the old Round Instruments tray. Install
   `round-instruments-0.2.0-test.16-setup.exe` over the existing installation.
   Saved enrollment, profiles, simulator selection and calibration are retained.
2. If you already flashed the test.15 Mach/MSL firmware, **do not flash again**.
   This package contains the exact same image. If you have not updated from
   v0.2.0, follow FLASH-INSTRUCTIONS.md once for F-15C Mach/MSL.
3. With DCS closed, run **Set up DCS export** from the tray once to install the
   generic exporter and retain your actual Saved Games location. Existing export
   hooks and imported binding data are preserved.
4. Select **Simulator: DCS World**. In Aircraft profiles choose **New F-15C
   profile**, **Save profile**, then **Match aircraft automatically**. If you
   already have a test.16 F-15C profile with bindings, use it; avoid duplicate
   matching identifiers. **Use on connected board** selects a manual override.
5. Enter the Flaming Cliffs F-15C cockpit, unpause and turn DEMO off on the board.
   Status should show aircraft identity `F-15C` and the profile/revision confirmed
   by the board. Profile selection does not change the tray's simulator source.

## One focused cockpit check

- Compare IAS/Mach, altitude and turn/slip against the cockpit, as planned for
  test.15. MSL altitude remains explicitly geometric, not a qualified copy of
  the cockpit barometric altimeter. No F-15C QNH is invented.
- Pause/resume, restart the mission and re-enter the aircraft. Data must clear
  and recover with the correct profile and fresh readings.
- If convenient, switch to an aircraft without a matching profile, then back
  to the F-15C. Status should report default gauges, then the F-15C profile again.
  A profile must not remain applied to a different aircraft.

No new IMU calibration, touch setup, enrollment or separate rendering acceptance
is introduced by test.16. Actual simulator agreement of newly authored bindings
still needs checking for each aircraft; the generic engine cannot qualify a
cockpit argument or an add-on variable automatically.

## Adding another aircraft later

Import a prepared profile, Save, and use automatic matching. Data bindings,
units/conversions, failure indicators and matching aliases are included in the
profile. DCS binding data is delivered to its saved folder and reloaded without
editing Lua or rebuilding the application. For MSFS 2020, profiles can request
numeric SimVars and supported L-vars. Exact MSFS `TITLE` is shown in Status.

The installer includes example/template JSON files in `aircraft-profiles` and
the authoring guide at `guides/AIRCRAFT-PROFILE-BINDINGS.md`. A new gauge, new unit
mode, or a simulator interface outside the supported readers still needs a
software change. MSFS 2024 live integration remains unavailable.

Use Export diagnostics after a problem. Keep the test.15 package for rollback.
