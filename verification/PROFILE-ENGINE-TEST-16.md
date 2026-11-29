# Aircraft profile engine test.16 — November 26, 2026

The user requested profile-only aircraft additions for DCS/MSFS while minimizing
retesting of the F-15C changes. Test.16 moves source readers, conversions,
failure flags and exact aircraft matching into declarative schema-2 profiles.
It retains the exact test.15 firmware and display behavior.

## Scope

- A shared validated mapping engine supports existing DCS export quantities,
  read-only cockpit arguments, and numeric MSFS 2020 SimVars/L-vars.
- DCS uses one generic exporter and a reloadable declarative reader manifest.
  Fingerprints prevent interpretation of old packets with new source indexes.
- MSFS selects definitions by exact TITLE, requests fresh data after changes,
  and retains worker isolation and existing barometer write restrictions.
- The tray can match saved profiles automatically. It delivers the matching
  display configuration and waits for board acknowledgement before telemetry.
  Waiting for initial identity preserves firmware configuration sequence zero.
- Legacy display-only profiles remain compatible. The editor preserves imported
  bindings; binding authors edit exported JSON and reimport it.
- New gauges, unit modes or unsupported simulator interfaces still require code.
  MSFS 2024 live support and new aircraft controls are outside this milestone.

## Validation

- 331 Rust workspace/all-target tests pass with instrument-connector/msfs.
- Strict workspace/all-target Clippy passes with the same feature.
- Exact packaged binaries: nine DCS connector checks, four MSFS worker checks
  and six native connector checks pass. Coverage includes third-aircraft data
  profiles, actual Lua-to-UDP-to-T2 delivery, runtime MSFS variable definitions,
  worker crash/reopen recovery and configuration before initial telemetry.
- Thirteen Lua 5.1 exporter checks, twelve actual PowerShell installer/capture
  checks and five partition/flash-helper checks pass.
- Golden comparisons preserve F-15C/Hornet and standard MSFS values, units,
  qualities and freshness. Mapping validation and profile-selection checks cover
  invalid definitions, duplicate identities and legacy migration.
- Native packaged editor: created and saved the F-15C preset in an isolated
  test directory, then enabled automatic matching. Observed the matching UI
  confirmation and verified schema 2, revision 1, F-15C identity and persisted
  automatic selection on disk. All four packaged templates and the saved UI
  profile pass the packaged connector's validate-profile command.
- All five firmware files are byte-identical to test.15. All 69 covered source
  files under firmware/console, instrument-core, instrument-ui, simulator-link
  and text-cli match the test.15 source snapshot. No firmware rebuild required.
- Flash-helper validation passes without opening a serial port. All 113 staged
  manifest hashes, final ZIP CRC and embedded manifest/installer hashes pass.

## Artifacts

Bundle: `artifacts/round-instruments-0.2.0-test.16-profile-engine-bundle.zip`
(35,608,451 bytes).

SHA256: FE69FF876FB05C3BB936BB956A39FBFA3767DB4B1BD244942BAAA3F099963ECF.

Installer: `artifacts/profile-engine-0.2.0-test.16-20261126-final/round-instruments-0.2.0-test.16-setup.exe`
(17,220,502 bytes).

SHA256: A167987D856C3DA22262A75A77263372FAA527E46A78BC263741817C56760AE5.

Reused firmware ELF SHA256:
CE50037816B41DE3ECC3E8626FB1440BA1E82EA5D69CECE860B08EE148C9DF90.

Machine-readable evidence: `artifacts/profile-engine-test16-verification.json`.
Test logs: `artifacts/profile-engine-final-rust.log`,
`artifacts/profile-engine-final-clippy.log` and
`artifacts/profile-engine-exact-test_*.log`.

## Focused user check

Use test.16 instead of test.15 for the next cockpit check. Install the host
update and run DCS export setup once with DCS closed. If test.15 firmware is
already flashed, do not reflash. Create/save the F-15C preset and choose automatic
matching. See docs/HOST-TEST-16.md for the exact steps.

Compare F-15C IAS/Mach, altitude and turn/slip, then pause/resume and restart the
mission. If convenient, switch to an unmatched aircraft and back to check default
profile restoration. No repeat IMU calibration, enrollment or separate rendering
acceptance is introduced. Newly authored aircraft bindings require their own
cockpit data validation.

Live DCS/MSFS and physical hardware qualification remain pending on the user's
simulator PC. MSL altitude is explicitly geometric and is not qualified as the
cockpit barometric altimeter. The original accepted public release is unchanged.
No actual simulator settings, installed profiles or board firmware were modified
on this development machine. No commit, push or publication was performed.
