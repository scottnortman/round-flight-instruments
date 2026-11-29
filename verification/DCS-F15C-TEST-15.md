# F-15C test.15 — November 25, 2026

User feedback: stock Flaming Cliffs F-15C, no altitude data, working IAS,
attitude and heading, unavailable turn coordinator. The requested presentation
is typical fighter IAS/Mach with appropriate plain markings.

Implemented the aircraft-scoped RFI_DCS3 extension, typed Mach and geometric
MSL altitude, native slip and documented true-heading finite-difference turn
rate. No geometric altitude is passed off as a cockpit pressure indication.
The profile editor adds a new F-15C preset and optional Mach preview. J1
capability negotiation filters the two new quantity IDs for older boards,
retaining their original working gauges and displaying an update message.

## Validation

- New exporter/decoder regression checks were run failing before implementation.
- 318 Rust workspace/all-target tests pass with instrument-connector/msfs.
- Strict workspace/all-target Clippy passes with the same feature.
- Exact packaged executables: eight native DCS connector checks pass, including
  F-15C MSL/Mach/slip and derived turn rate through the real T2 desktop receiver.
- Eleven Lua 5.1 exporter checks pass. Eleven PowerShell installer/capture
  helper checks pass, including capture of the new F-15C packet.
- Five partition/flash-helper checks pass. Actual packaged firmware hashes and
  layout validate before opening any port; offsets 0x0, 0x8000, 0x10000.
- Mach and MSL transitions, expiry and removal pixel-match full rendering
  across three rotating framebuffers, including Combined and DEBUG.
- Packaged native profile editor inspected through Windows computer use. New
  F-15C profile populated DCS, stock F-15C/Flaming Cliffs, 1,000 KIAS, linear,
  no V-speed arcs, 6,000 ft/min and a separate 0.85 Mach preview. No profile was
  saved/activated and no board was opened during this UI check.
- All 107 staged manifest file hashes and final ZIP CRC pass.

## Artifacts

`artifacts/round-instruments-0.2.0-test.15-f15c-bundle.zip`, 35,001,404 bytes.
SHA256: C8A5B598FB7D133451EE2CDA651A3B456CBB9B5B1F9C9FB2DAAD4571280B0C22.

Installer: `round-instruments-0.2.0-test.15-setup.exe`, 17,038,138 bytes.
SHA256: 44167C7F57DDC2F2580D0A425A537CA4FAB580D626C261C3A5F2F6D440072A68.

New firmware ELF SHA256:
CE50037816B41DE3ECC3E8626FB1440BA1E82EA5D69CECE860B08EE148C9DF90.
Application image: 1,297,360 bytes in the unchanged 4 MiB application partition.
Firmware built with generated SDK/partition checks. No board was flashed.

## Still pending

The simulator remains off this development PC. No live DCS or hardware
qualification is claimed. Compare cockpit IAS/Mach, MSL versus cockpit
barometric altitude, slip direction/scale and heading-rate signs in shallow
left/right turns, plus pause, mission restart and aircraft switching.

Mach/MSL require the included new firmware; original T2 firmware retains its
supported readings and F-15C turn/slip. Pressure altitude and F-15C cockpit QNH
remain unavailable. Existing Hornet standby bindings remain experimental.
The accepted public v0.2.0 installer/firmware have not been replaced or published.
