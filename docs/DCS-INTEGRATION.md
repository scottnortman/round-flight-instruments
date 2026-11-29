# DCS integration: tray test.16

Test.16 moves aircraft mappings to [data-binding profiles](AIRCRAFT-PROFILE-BINDINGS.md)
and adds automatic matching. The generic exporter reloads its declarative reader
manifest without Lua edits. Board firmware/rendering stay identical to test.15.
For the next cockpit test use [test.16 instructions](HOST-TEST-16.md).

Development branch: `feature/dcs-integration`, based on released `v0.2.0`.
The released installer and firmware are unchanged. This is an experimental
tray and native connector path. Test.14 adds an installer with DCS source
selection and export setup. Test.15 adds a [Flaming Cliffs F-15C path](DCS-F15C-TEST.md):
IAS/Mach, explicit geometric MSL altitude and derived heading turn rate.
Mach/MSL need the J1 firmware update. Live cockpit qualification remains pending.
Start with [DCS hardware setup](DCS-HARDWARE-SETUP.md) for the installed tray.

## Initial scope

The selected first qualification aircraft is **F/A-18C Hornet**, confirmed by
the user. See [Hornet mappings and test plan](DCS-FA18C-QUALIFICATION.md).
The simulator stays on the flight PC; use the [portable test package](DCS-REMOTE-TEST.md).
No DCS install or large simulator download is required on this development host.

The read-only Export.lua adapter sends local UDP telemetry into the existing
SimulatorProvider and T2 board session. It currently transports native pitch,
bank, indicated airspeed, magnetic heading and vertical velocity. Rust converts
radians to degrees, m/s to knots and m/s to ft/min, and validates each snapshot.

For the exact stock `FA-18C_hornet`, experimental read-only bindings now decode
the AAU-52 standby indicated altitude and QNH drums, plus SAI slip position.
They target the standby instruments, not the HUD altitude source. Pressure
altitude and turn rate remain **missing** for the Hornet. Other aircraft except
the F-15C retain only the five
generic measurements until their bindings are implemented and qualified.
Geometric sea-level altitude and atmospheric pressure are not substitutes for
the cockpit altimeter and its pressure setting. Airspeed, Attitude, Heading
and VSI can receive data; the Hornet's Altimeter/Combined also receive standby
altitude/QNH. Turn rate remains missing. Aircraft-specific instrument failures and calibration/sign comparisons
still need live testing. DCS cockpit bank/pitch sign compatibility is unqualified.

The tray saves a choice of MSFS 2020 or DCS World, cleanly restarts its connector
when switching, and always runs DCS read-only. Matching DCS display profiles
use the existing G1 session acknowledgement; MSFS profiles are skipped in DCS.
The tray can install/update the chained export after the user selects the actual
DCS Saved Games folder. It rejects the wrong folder and requires DCS closed.
Existing v0.2.0 firmware retains its original supported gauges. F-15C Mach/MSL
require the included J1 firmware; unsupported new quantity IDs are filtered
during delivery to older boards so working gauges remain available.

## Install the export on the DCS PC

1. Close DCS. Back up its Saved Games `Scripts/Export.lua` if present.
2. Copy `integrations/dcs/RoundInstrumentsExport.lua` into
   `%USERPROFILE%\Saved Games\DCS\Scripts\` (use your actual DCS Saved Games
   folder, including `DCS.openbeta` if applicable).
3. Append this line to `Scripts/Export.lua`, keeping existing contents:

   ```lua
   dofile(lfs.writedir() .. "Scripts/RoundInstrumentsExport.lua")
   ```

4. Launch DCS and enter a cockpit with ownship export permitted. The adapter
   uses DCS's bundled LuaSocket and sends only to `127.0.0.1:7790` at up to 60 Hz.
   Its hooks chain existing Start/AfterNextFrame/Stop callbacks. It never calls
   `LoSetCommand`, cockpit `performClickableAction` or any inbound command API.

Installation is manual and reversible; this branch does not alter your DCS files.
Remove the added line to disable it. Test coexistence with any other installed
export tools before relying on the stream. Multiplayer export restrictions are
respected; absent exports produce missing data rather than a demo fallback.

## Run the development connector

For simulator-PC testing, use the prebuilt portable ZIP described in
[DCS-REMOTE-TEST.md](DCS-REMOTE-TEST.md). Build it on the development PC with
`scripts/Build-DcsTest.ps1`; the simulator PC needs no toolchain or SimConnect.
The source commands below are for development only.

Build on a development PC:

```powershell
cargo build -p instrument-connector -p desktop-cli --locked
```

For an already enrolled board, close the installed tray to release its COM port:

```powershell
.\target\debug\instrument-connector.exe run --config device.json --dcs 127.0.0.1:7790 --sixpack
```

Use your existing enrollment configuration path; `device.json` is an example.
For an isolated desktop receiver with no board:

```powershell
.\target\debug\instrument-connector.exe run --desktop .\target\debug\desktop-cli.exe --dcs 127.0.0.1:7790 --sixpack
```

Start only one receiver on the port. Ctrl+C invalidates readings and releases
the device. No network firewall opening is required for this loopback-only path.

## Freshness and lifecycle contract

The bounded ASCII packet contains protocol version, source epoch, sequence,
wall-clock send milliseconds, model milliseconds, hex-encoded aircraft name,
lifecycle, then five native SI values (or `-` for unavailable). Hornet-only
`RFI_DCS4` carries a validated reader-plan fingerprint and up to 16 raw values.
Profile mappings decode them on the host. Original DCS1/2/3 default packets
remain compatible; custom bindings require the generic exporter. Maximum 512 bytes;
32 datagrams maximum are inspected per poll. The receiver accepts loopback only.
It rejects malformed, nonfinite, out-of-range, duplicate, reordered, oversized,
over-100-ms-old or over-25-ms-future snapshots. Sender and receiver use the same
PC clock; remote-host transport is outside this milestone.

Each successful poll returns only a newly received observation, carrying its
transport age. No sample is replayed or made fresh on an empty socket. Pause
or missing ownship clears the five values. If DCS stops calling export hooks,
normal field expiry still applies. After one second without an accepted packet,
an established stream disconnects. Mission epoch/aircraft changes and backwards
model time invalidate the old session before the connector creates a new one.
An empty initial socket waits with unavailable data; it does not imply a
confirmed simulator connection. UDP is not an authenticated protocol.

## Development checks

```powershell
cargo test --workspace --all-targets --features instrument-connector/msfs --locked
cargo clippy --workspace --all-targets --features instrument-connector/msfs --locked -- -D warnings
cargo build -p instrument-connector -p desktop-cli -p sim-bridge --features instrument-connector/msfs --locked
python -m unittest discover -s scripts -p 'test_dcs_connector.py'
```

`test_dcs_export.py` executes the actual export script using the optional
development package `lupa` and its Lua 5.1 runtime; it skips if that package is
unavailable. It verifies packets, pause/restart, ownship restrictions, hook
coexistence, bounded sends and disconnect without a simulator. These are mock
API tests, not live simulator qualification. The native integration test sends
real UDP datagrams through the connector and desktop T2 receiver.

## Qualification still required

- Qualify the selected F/A-18C on the simulator PC using the portable package.
- Verify standby altitude/QNH/slip bindings, drum rollover and endpoints; identify
  the turn-rate scale. Independently qualified live support is still pending.
- Compare pitch/bank signs, magnetic heading, KIAS versus cockpit units, VSI,
  pause, mission stop, aircraft changes, restricted export and source loss.
- Add aircraft-scoped pressure control with command expiry/readback only when
  the module's interface and mapping have been independently verified.
- Test.14 implements tray selection, DCS profile activation and an installer.
  Export setup changes only the explicitly selected DCS Saved Games Scripts folder,
  preserving existing hooks and backups. Live testing on the simulator PC remains.

Primary implementation references consulted: the
[DCS-BIOS project](https://github.com/DCS-Skunkworks/dcs-bios), its
[common export measurements](https://github.com/DCS-Skunkworks/dcs-bios/blob/main/Scripts/DCS-BIOS/lib/modules/common_modules/CommonData.lua)
and [P-51D module](https://github.com/DCS-Skunkworks/dcs-bios/blob/main/Scripts/DCS-BIOS/lib/modules/aircraft_modules/P-51D.lua).
Those GPL sources are references; this adapter is independently authored and
does not bundle or copy DCS-BIOS. DCS-BIOS installation is not required.
