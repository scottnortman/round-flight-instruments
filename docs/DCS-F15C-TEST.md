# Flaming Cliffs F-15C — test.15

Use [test.16](HOST-TEST-16.md) for the next cockpit check. It retains the exact
firmware and F-15C measurement semantics below, with profile-defined bindings
and automatic selection. A board already updated to test.15 needs no new flash.

The user's test.14 feedback confirmed airspeed, attitude and heading working,
with no altitude or turn-coordinator data. Test.14 had no F-15C altitude binding
and no DCS turn-rate export. These were unsupported readings, not installation
failures.

## Display choices

The official [DCS F-15C manual, p. 38](https://www.digitalcombatsimulator.com/upload/iblock/1ad/F-15C%20DCS%20Flaming%20Cliffs%20Flight%20Manual%20EN.pdf)
describes an IAS/Mach instrument with a fixed 50–1,000-knot IAS scale. Raising
KIAS to match a jet's true-airspeed performance figure confuses different speed
references. Test.15 retains 1,000 KIAS and adds a separate native Mach readout.
It uses the existing linear dial geometry; it is not a pixel-exact F-15C face.
Plain white ticks are used without Vs0/Vs1/Vfe/Vno/Vne arcs or invented limits.
The preset uses ±6,000 ft/min for VVI, which remains user-configurable.

## Setup

1. Install test.15 with the old tray and DCS closed. For Mach/MSL, update the
   board using the complete package's FLASH-INSTRUCTIONS.md. Original T2 boards
   keep their working gauges, but cannot show these two new quantities.
2. With DCS closed, run DCS export setup again from the tray. It updates the
   chained adapter, preserves other exports and backs up previous files.
3. Select Simulator: DCS World in the tray. In Aircraft profiles click **New
   F-15C profile**, **Save profile**, then **Use on connected board**. This makes
   a new profile rather than overwriting another aircraft. Check Status for
   the acknowledged name/revision. Match the aircraft manually.
4. Enter the stock Flaming Cliffs F-15C cockpit and unpause. Turn DEMO off on
   the board. Check each screen with a center hold/release.

## Exact data semantics

| Display | Source / meaning | Still needs live comparison |
| --- | --- | --- |
| IAS / Mach | LoGetIndicatedAirSpeed, m/s to knots; LoGetMachNumber, dimensionless | IAS and Mach against cockpit, high altitude/supersonic |
| MSL altitude | LoGetAltitudeAboveSeaLevel, metres to feet, distinctly labelled MSL/FT | Compare against cockpit altitude across flight conditions |
| Turn airplane | Wrapped true-heading difference over model time, right positive | Sign, scale and high-bank behaviour |
| Slip ball | LoGetSlipBallPosition, normalized -1 to +1 | Cockpit direction and normalization |
| Attitude / heading / VVI | Existing flight-model exports | Existing sign/unit checks, VVI confirmation |

MSL is geometric sea-level altitude, **not a qualified barometric indication**.
No pressure altitude, QNH or atmospheric-pressure substitute is supplied.
The MSL label replaces the pressure window; pressure editing is unavailable.
The three-pointer face is retained, with the existing -3,000 to 65,000-foot
display range. Unsupported or out-of-range readings remain explicit.

Turn rate needs two running headings. The first sample is missing. Differences
wrap at north; pause, missing heading, mission/aircraft changes and model gaps
over 200 ms reset the pair. Its age includes the older sample and interval;
the normal 200 ms external turn freshness budget still applies. It is a
documented heading-rate model, not a body gyro or copied cockpit gyro response.

## Compare and report

Compare IAS and Mach at low speed and at altitude, altitude on the ground and
in flight, then shallow right/left turns and a rudder slip. Report cockpit and
board values when they disagree. Pause/resume, restart a mission and switch
aircraft: data must clear and recover without DEMO. Export tray diagnostics
after a problem. New readings remain experimental until that comparison passes.

Implementation reference: the [DCS-BIOS FC3 module](https://github.com/dcs-bios/module-fc3/blob/master/FC3.lua)
also reads these native IAS/Mach/MSL/slip functions. That does not establish
cockpit barometric agreement or qualify the signs for this board.
