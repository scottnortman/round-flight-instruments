# Aircraft bindings and matching — schema 2

Schema 2 defines data bindings and exact aircraft matching. Aircraft additions
within the supported readers and display capabilities need profile files only.
The board receives aircraft-independent data through T2.

## User workflow

1. Select a simulator in the tray, open **Aircraft profiles** and choose
   **Scan aircraft** to generate profiles. You can also import and save a
   prepared aircraft JSON. The scan preserves existing profiles and edits.
2. Choose **Use selected profile** for a manual override or **Match aircraft
   automatically** to follow the simulator. **Use defaults** clears selection.
3. Load an aircraft and check Status for its exact identity and the
   profile/revision confirmed by the board.

Automatic matching uses `bindings.identifiers`: exact DCS ownship names or MSFS
2020 `TITLE` values, including explicit aliases for liveries/variants as needed.
There are no fuzzy or substring matches. Metadata `aircraft.package` and
`aircraft.variant` are descriptive; they do not replace matching identifiers.
Duplicate matching identifiers in the same simulator are rejected. An unmatched
aircraft uses default gauges and the simulator's default data reader.

A manual profile with bindings is scoped to its declared identifiers. A legacy
display-only manual profile retains its previous behavior. Legacy schema-1
profiles migrate in memory with unchanged display settings and no invented
bindings. Untouched files are not rewritten. Saving a display-only profile
retains schema 1 on disk for compatibility; data-binding profiles use schema 2.

## What a profile defines

Existing name, UUID/revision, simulator, aircraft metadata and `gauges` fields
remain. The optional `bindings` object adds:

| Field | Meaning |
| --- | --- |
| `identifiers` | Up to 32 exact aircraft identities, each DCS 64 bytes / MSFS 127 bytes maximum |
| `sources` | 1–16 raw numeric source readers, ordered and referenced by zero-based index |
| `mappings` | Up to 16 unique canonical measurements and their conversions/failure conditions |
| `reference` | Author's source/evidence and qualification note |

Use the shipped F-15C, Hornet or generic/MSFS template as a starting point.
Templates are not evidence that an untested aircraft's cockpit agrees. The
editor retains binding fields when editing display settings. Binding authors
edit the exported JSON and reimport it; the native form edits display settings.

For example, a profile can select a numeric MSFS add-on variable:

```json
{
  "identifiers": ["EXACT TITLE FROM STATUS"],
  "sources": [
    {"reader": {"kind": "sim_var", "name": "L:EXAMPLE_IAS", "unit": "number"}}
  ],
  "mappings": [
    {"quantity": "indicated_airspeed_kt", "operation": {
      "kind": "linear", "input": 0, "factor": 1.0, "offset": 0.0
    }}
  ],
  "reference": "EXAMPLE ONLY: replace with the add-on documentation and verify units"
}
```

This is a `bindings` object, not a complete aircraft profile. An aircraft with
only this mapping provides only IAS. Other measurements remain unavailable.
The existing display limits and supported units still apply; configuration
cannot create an unsupported board capability.

## Supported readers

| Reader | Fields and behavior |
| --- | --- |
| `dcs_export` | `name`: `pitch`, `bank`, `ias`, `magnetic_heading`, `vsi`, `msl`, `mach`, `slip`, `true_heading`, `tas`, `agl`, `atmosphere_pressure` |
| `dcs_argument` | `device` 0–255 and `argument` 0–6550; read-only `get_argument_value` |
| `sim_var` | Numeric MSFS SimVar/L-var `name` and requested `unit`; FLOAT64 |

DCS native angles are radians, speeds m/s and altitudes metres. The source
`vsi` is m/s; `true_heading` is ownship heading. Raw arguments are not physical
units until mapped. `msl` is geometric sea-level altitude in metres.
`atmosphere_pressure` reads the simulator's reference pressure in mmHg.
The board labels this quantity **REF** and reserves **QNH** for a cockpit setting.

Each source may declare `range: [minimum, maximum]` and `exclude_max: true` for
cyclic drum endpoints. Out-of-range raw inputs become missing. MSFS nonfinite
returned numeric values are failed measurements. No missing value becomes zero.

MSFS requests the variable name/unit definitions from the profile. Microsoft
documents named SimVars and numeric L-vars in
[SimConnect_AddToDataDefinition](https://docs.flightsimulator.com/html/Programming_Tools/SimConnect/API_Reference/Events_And_Data/SimConnect_AddToDataDefinition.htm).
Arbitrary RPN/scripts, H-events, B-vars and private client-data interfaces are
not implemented by this reader. An unsupported interface requires another
reader, not an executable script inside a profile.

## Supported operations

| Kind | Parameters / result |
| --- | --- |
| `linear` | `input`, `factor`, optional `offset` (0), optional positive `wrap`: input × factor + offset, then modulo wrap |
| `sum` | 1–8 `terms`, optional `offset`; each term has `input`, `factor`, optional `digit_steps` to floor a normalized drum digit |
| `heading_rate` | `input`, `factor` converting its heading to degrees; outputs only `turn_rate_dps` |
| `first_valid` | `primary` and `fallback` indexes for two sources in the output's units. Uses the fallback if the primary is missing or outside its declared raw range. |
| `standard_pressure_altitude` | `msl_m` and `reference_mmhg` indexes pointing to DCS `msl` and `atmosphere_pressure`. Outputs an estimated `pressure_altitude_ft` using the [U.S. Standard Atmosphere](https://ntrs.nasa.gov/citations/19770009539). |

An optional mapping `failure: {"input": 6, "healthy": 0}` selects a raw failure
indicator. Any different or unavailable failure value marks that output failed.
An optional mapping `range` restricts the final physical value in addition to
the canonical engineering envelope. Parameters must be finite, source indexes
must exist, outputs must be unique and all counts are bounded.
Known native measurements also retain their reference: geometric MSL cannot be
relabelled as cockpit indicated altitude, pressure altitude or QNH.

Heading rate uses wrapped clockwise heading differences with right turns
positive. It starts with two adjacent running headings separated by at most
200 ms. When the last two intervals span at most 100 ms, their time-weighted
average steadies the needle. The oldest contributing sample determines the
freshness bound. Pauses, missing or failed headings, model reversal, aircraft
changes and gaps reset the history.

The canonical quantities are:

```text
indicated_altitude_ft  pressure_altitude_ft  barometer_inhg
pitch_deg  roll_deg  indicated_airspeed_kt  magnetic_heading_deg
vertical_speed_fpm  turn_rate_dps  slip_ball  true_heading_deg
true_airspeed_kt  height_above_ground_ft  mach_number  sea_level_altitude_ft
atmosphere_reference_inhg
```

Not every canonical quantity has a separate screen. A profile maps to quantities
the simulator exposes; it cannot manufacture a missing instrument or failure flag.

## DCS installation and live profile updates

Run tray DCS export setup once with DCS closed to install the generic exporter.
It preserves other export hooks and existing imported binding data. The saved
DCS folder must contain Config and Logs; Scripts is not the folder to select.

The connector writes only `Scripts/RoundInstrumentsProfiles.rfi`, atomically,
backing up changed data. This is a bounded declarative reader manifest, not Lua.
The exporter reloads changed data at most once per second and starts a new
epoch. No `loadstring` or profile-supplied functions are executed.

Each packet includes the plan fingerprint. A mismatched/stale plan is ignored,
so changed source indexes cannot be interpreted using an old profile. Aircraft
or binding changes invalidate the old session before fresh data/configuration.
Legacy DCS1/2/3 packets remain supported for the original default paths; custom
bindings require the generic exporter. Ownship export restrictions are respected.

## MSFS identity, lifecycle and writes

The native worker requests `TITLE` alongside data. Initial profile selection
waits for matching identity, installs the selected variable definitions and
requests a fresh snapshot. Old replies are discarded across definition changes.
Aircraft/flight changes reconnect as before. Worker isolation and bounded queues
are retained; profiles cannot load arbitrary DLLs or run code.

Custom bindings grant no new write capabilities. The existing primary barometer
write is only available with the unchanged primary indicated-altitude and
KOHLSMAN SimVar mappings/units and existing explicit writeback/active-gauge guards.
DCS stays read-only. New aircraft control mappings are outside this milestone.

## Compatibility and checking a new aircraft

G1 display support is checked before configuration. Profiles mapping Mach/MSL
also require the existing J1 capability. An incompatible profile is rejected
with an update explanation. Original supported data readers and schema-1 manual
profiles remain available. The firmware need not know any aircraft names.

Check an authored file without opening a simulator or board:

```powershell
instrument-connector.exe validate-profile --gauge-profile aircraft.json
```

Then import, Save and check the live readings against the cockpit. Validate
units, signs, range, failure flags, pause/resume and switching aircraft. Local
tests qualify the mapping engine and transport, not an unknown aircraft's data.

The acceptance fixture adds a third identity and cockpit argument bindings using
only a profile file, then runs the actual generic Lua exporter over UDP through
the packaged connector and T2 desktop receiver. F-15C/Hornet/MSFS mappings are
also compared with test.15 results to limit repeat testing.
