# Changelog

## [0.3.1] - 2026-12-11

- Connect up to 16 USB gauges to one MSFS 2020 or DCS World session. Each gauge
  remembers its face, receives the active aircraft profile, and can reconnect
  independently. The tray reports live gauge counts and per-gauge status.
- Detect the running simulator, guide first-time DCS export setup, and let
  users browse installed aircraft and their gauge settings from the tray.
- Refine gauge captions, needle layering, and the VSI's UP and DN labels.
  Update the DCS F-5E Tiger II and F-4E Phantom II slip-ball mappings.
- Distribute the verified Test.26 installer and Test.25 VSI centerline firmware.
  Live single-gauge and multi-gauge fixture tests passed. The physical six-gauge
  cockpit test is pending.

## [0.3.1-test.26] - 2026-11-29 (local test build)

- Drive up to 16 USB gauges from one MSFS or DCS connection. Each gauge
  keeps its selected instrument, receives the active aircraft profile
  and can reconnect independently.
- Show live gauge counts, instrument faces and profile confirmation.
  Keep single-gauge selection available under Settings.
- Serialize MSFS barometer writeback across the panel. Reuse the
  Test.25 VSI centerline firmware.

## [0.3.1-test.25] - 2026-11-29 (local test build)

- Read the full-fidelity F-5E Tiger II cockpit slip ball and use DCS native
  slip as a fallback. Upgrade older stock bindings and retain saved gauge
  settings. Keep the F-4E Phantom II cockpit slip-ball binding.
- The original Test.25 Windows bundle includes Test.24 firmware. The VSI
  firmware update moves UP and DN beside the zero tick and keeps both
  labels outside the needle sweep.

## [0.3.1-test.24] - 2026-11-29 (local test build)

- Read the F-4E Phantom II pilot slip ball from the cockpit and upgrade
  older automatic profiles while preserving their display settings.
- Move VSI UP and DN labels out of the needle sweep.
- Fit the Attitude source caption background to its smaller text.

## [0.3.1-test.23] - 2026-11-29 (local test build)

- Import MSFS airspeed bands from documented cockpit or complete reference
  speed metadata. Follow an installed livery's base model and fill missing
  bands in untouched scan profiles. Preserve saved edits.
- Reduce source captions on all eight screens. Paint needles and pointers
  above nearby instrument readouts and reference markings.

## [0.3.1-test.22] - 2026-11-28 (local test build)

- Open a compact live window from the tray icon. See the simulator, aircraft,
  gauge connection and acknowledged profile, with a setup action when needed.
- Browse discovered aircraft and their dial ranges without opening the
  profile editor. Keep editing, manual settings and diagnostics available.

## [0.3.1-test.21] - 2026-11-28 (local test build)

- Detect the running simulator and verify a single connected gauge before
  enrolling it. Keep manual simulator and gauge selection under Settings.
- Prepare DCS export automatically when one initialized Saved Games folder is
  available and DCS is closed. Show setup status and manual recovery options
  in the tray.
- Scan aircraft in the background and add exact-match profiles while
  preserving saved edits. Use available MSFS airspeed display metadata to
  set the dial range.

## [0.3.0] - 2026-11-28

- Add read-only DCS World support alongside MSFS 2020, with exporter setup and
  status in the Windows tray.
- Automatically select gauge profiles from the live aircraft identity. Scan
  installed aircraft and verify the active profile and scales in tray Status.
- Show cockpit altitude and pressure on the full-fidelity F-5E and use
  estimated pressure altitude and simulator reference pressure where applicable.
- Smooth DCS heading-derived turn rate with a short elapsed-time average.
- Distribute the exact Test.20 Windows installer and Test.18 board firmware.

## [0.2.0-test.20] - 2026-11-28 (local test build)

- Average two adjacent heading intervals to steady the derived turn needle.
  The average uses at most 100 ms of heading history and clears on a
  discontinuity. Reuse the test.18 board firmware.

## [0.2.0-test.19] - 2026-11-28 (local test build)

- Configure gauges from the live aircraft by default. Saved aircraft-specific
  preferences apply to their own aircraft and follow-on flights use automatic
  matching. The tray verifies the active board profile and shows its scales.
- Add full-fidelity F-5E cockpit altitude and pressure, and turn and slip
  support for both F-5E editions. Flaming Cliffs uses estimated pressure
  altitude and simulator reference pressure. Reuse the test.18 firmware.
- Refresh a configured DCS exporter at tray startup when DCS is closed.

## [0.2.0-test.18] - 2026-11-28 (local test build)

- Remove the dedicated F-15C button from Aircraft profiles. Scan and select
  installed aircraft from the shared list. Reuse the test.17 firmware.

## [0.2.0-test.17] - 2026-11-28 (local test build)

- Scan installed DCS World modules and MSFS 2020 packages from the tray.
  Generate selectable profiles and preserve existing profiles on rescan.
- Display DCS atmosphere reference pressure and estimated pressure altitude
  for the F-15C. Add negotiated board support and preserve the geometric
  fallback for older exporters and firmware.

## [0.2.0-test.16] - 2026-11-26 (local test build)

- Add schema-2 aircraft profiles with read-only data bindings, exact identities,
  numeric conversions, drum decoding, failure indicators and heading-rate models.
- Add generic DCS reader manifests with live data reload and plan fingerprints;
  F-15C/Hornet mappings become data. New aircraft use imported files, not Lua edits.
- Add MSFS TITLE matching and profile-defined numeric SimVar/L-var requests.
  Preserve worker isolation, fresh-session recovery and guarded primary barometer writes.
- Add automatic profile matching, manual override, legacy profile migration and
  board capability checks before profile activation. Include authoring templates.
- Reuse the exact test.15 firmware and unchanged board rendering/protocol. This
  update requires no additional flash or calibration after the test.15 firmware.

## [0.2.0-test.15] - 2026-11-25 (local test build)

- Add a Flaming Cliffs F-15C preset: 1,000 KIAS, optional Mach preview, plain
  markings without light-aircraft V-speed arcs, and ±6,000 ft/min VSI.
- Export F-15C native Mach, slip and geometric MSL altitude as distinct data;
  display MSL explicitly without inventing a cockpit pressure setting.
- Derive right-positive turn rate from adjacent true-heading samples with wrap,
  pause, missing-data and sample-gap guards. Live cockpit qualification pending.
- Add negotiated J1 firmware support for Mach/MSL. Original T2 firmware retains
  working gauges and reports the needed update in Status.

## [0.2.0-test.14] - 2026-11-25 (local test build)

- Select DCS World or MSFS 2020 in the tray, retaining the choice across restarts and cleanly releasing the previous connector.
- Set up the chained DCS export from the tray with folder validation, existing-hook backups and a setup report in Status/diagnostics.
- Receive read-only DCS telemetry on existing hardware and deliver manually selected DCS display profiles with board acknowledgement.
- Show waiting-for-export versus live DCS data and include detailed instructions for upgrading an existing hardware/tray installation.
- Keep DCS pressure controls disabled; Hornet live mapping qualification, turn rate and pressure altitude remain pending. Existing accepted v0.2.0 firmware is retained.

## [0.2.0] - 2026-11-18

### Added

- Save, import, edit and preview aircraft profiles in the native Windows editor, and explicitly apply the selected profile to the connected board with confirmation in tray Status.
- Use the Combined flight-panel screen alongside the six standard instrument faces and DEBUG screen.
- Run DEMO from every screen and return to the current live source when finished.
- Calibrate the IMU through guided LEVEL and FULL 24-pose workflows with review, explicit save and persistent coefficients; use calibrated six-axis attitude fusion for bench testing.

### Changed

- Read larger, bold 30/60-degree bank labels on Combined and use its compact outlined QNH button to open the shared pressure editor.
- Keep aircraft scale settings consistent between Windows previews and board rendering, including revised profiles and configurable VSI ranges.
- Distribute the accepted Windows test.13 build and November 9 firmware together as the v0.2.0 release, retaining their original binary identities.

### Fixed

- Match Combined VSI direction, zero position and scale to the standalone VSI.
- Preserve live-data freshness and source ownership while switching views, using DEMO or completing calibration.
- Guard configuration delivery with CRC, session, revision and acknowledgement checks before sending telemetry.

Earlier released milestones are documented in `docs/releases/` and Git tags.
