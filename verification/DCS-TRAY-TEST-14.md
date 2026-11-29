# DCS tray integration, local test.14, November 25, 2026

This test build integrates the existing read-only DCS provider into the Windows
tray. It is separate from published v0.2.0 and keeps the accepted firmware.

## Behavior covered

- Old settings default to MSFS; the new source selection persists, keeps the
  existing enrollment and MSFS control/runtime preferences, and stops the old
  connector before starting another. DCS starts without a SimConnect DLL and
  cannot receive --writeback from the tray.
- The tray runs the real export helper asynchronously, records setup output,
  saves a successful folder only, and reports failure for a wrong directory.
  The helper validates Config/Logs, requires DCS closed for tray setup, backs up
  original files, preserves UTF-8/BOM hooks, rejects UTF-16 without edits and
  avoids duplicate loader lines.
- The connector reports waiting-for-export with no incoming DCS packets. Real
  loopback fixture packets traverse the packaged connector to the desktop T2
  receiver. Stock Hornet standby altitude/QNH/slip are decoded, stale packets
  cannot become current readings, and DCS writeback is rejected.
- A DCS profile receives a board-protocol G1 acknowledgement before telemetry.
  A profile from the other simulator is rejected before device opening. The
  tray skips another-simulator selection and retains it for later use.

## Local validation

311 Rust workspace/all-target tests pass with instrument-connector/msfs enabled.
Strict workspace Clippy passes. Windows binaries build with the static CRT.
The native DCS suite contains seven checks, the actual Lua 5.1 export suite nine,
the PowerShell helper suite ten, the native connector regression suite six and
the MSFS isolated worker recovery suite three. Run these against the exact
packaged executables using RFI_NATIVE_BIN, and packaged helper scripts using
RFI_DCS_TOOLS. Results and manifest/source hashes accompany the artifact.

The staged tray Status and profile editor were inspected through Windows UI
automation using isolated app data. Status displayed 0.2.0-test.14, DCS World,
read-only controls and setup guidance. The profile dropdown displayed
DCS World (live, read-only), replacing the future-adapter label. Those test
processes were closed. The existing installed app/settings were not changed.

## Boundaries

No DCS installation, cockpit execution, hardware flash or live simulator control
occurred on this development PC. Fixture transport/UI validation is not live
Hornet acceptance. Pressure altitude/turn rate and DCS writeback remain absent;
standby drum carries, signs, failure/cage behavior and actual cockpit readings
still need comparison on the simulator PC. Generic attitude follows the flight
model rather than the caged standby indicator.

Use [hardware setup](../docs/DCS-HARDWARE-SETUP.md) for the new installer. The
portable console launcher is no longer required for ordinary DCS tray use.
