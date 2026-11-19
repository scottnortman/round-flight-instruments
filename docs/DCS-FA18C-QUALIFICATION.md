# F/A-18C Hornet qualification

The user selected the F/A-18C as the first DCS aircraft. DCS is on a separate
simulator PC. The user chose to keep DCS off this development host to preserve
disk space. Development uses local fixtures and remote simulator-PC captures;
no local installation or trial activation is required. Use the
[portable simulator-PC test package](DCS-REMOTE-TEST.md) for live checks.

## Current read-only bindings

Only the exact stock `FA-18C_hornet` identity enables the extra cockpit bindings.
Mods and other aircraft do not inherit them by substring or family name.

| Measurement | Source | Status |
| --- | --- | --- |
| Pitch/bank, KIAS, magnetic heading, VSI | Native export API, converted from SI/radians | Transport tested; live signs/units comparison pending |
| Indicated altitude | AAU-52 standby drums: arguments 220/219 and pointer 218 | Experimental decoded output, 0–65,000 ft |
| QNH | AAU-52 standby pressure drums: arguments 223/222/221 | Experimental decoded output in inHg |
| Slip | SAI argument 207 | Normalized -1 left / +1 right; live comparison pending |
| Pressure altitude / turn rate | No qualified source/scale | Missing |
| Pressure control | No command path enabled | Read-only |

The altimeter follows the **standby AAU-52**, not whichever altitude mode the
HUD currently displays. A HUD BARO/RDR change must not silently reinterpret
this instrument. Argument 285 is not used as aircraft pressure altitude: the
Helios interface identifies it as a cabin-altitude indication.

`RFI_DCS2` carries the five generic samples, then the seven raw cockpit
positions in the table order (altitude high drum, low drum, needle; pressure
coarse, tenths, hundredths; slip). Host conversion reconstructs whole altitude
drums and needle, and the pressure coarse range starting at 26 inHg. Missing
parts clear the affected reading independently. Nonfinite/out-of-range raw
values reject the packet. Cyclic endpoint 1 and ambiguous wrapped negative
altitude remain missing until captured against the actual cockpit. This is
not a substitute for validating drum animation and carries in live DCS.

## First live test, without flight controls

1. Use a parked, powered Hornet with a clear cockpit view. Confirm aircraft
   identity `FA-18C_hornet`, ownship export enabled, DEMO off and a read-only
   connector. Keep the old installer closed to release the serial port.
2. Record the standby altitude and pressure setting. Compare them to the board's
   Altimeter and Combined readouts and capture connector logs.
3. Turn the standby pressure knob with the mouse. Compare QNH and indicated
   altitude at several settings, including tenths/whole-inch carries. Confirm
   the board receives changes without sending a control request.
4. Pause/resume; leave the cockpit; restart the mission; switch aircraft and
   disconnect the export. Verify missing/paused indication, new session and no
   replay of old readings. Return to the Hornet and confirm fresh recovery.
5. Use an airborne test start for 999/1000-ft and 9999/10000-ft transitions,
   climb/descent, level/left/right bank and slip direction. Keyboard control is
   sufficient for initial comparisons; qualify realistic motion on the simulator PC.
6. Check cold/caged/failed instruments separately before claiming their failure
   behavior. Generic attitude is flight-model attitude, not the caged SAI display.

Keyboard/mouse is enough for parked instruments and basic airborne test starts.
A flight-control set improves handling and realistic dynamic testing but is
not needed to begin export and barometer-readback qualification.

## References and uncertainty

Mappings were checked against the primary
[DCS-BIOS Hornet module](https://github.com/DCS-Skunkworks/dcs-bios/blob/main/Scripts/DCS-BIOS/lib/modules/aircraft_modules/FA-18C_hornet.lua),
[Helios Hornet exporter](https://github.com/edowson/Helios/blob/master/Helios/Interfaces/DCS/FA18C/ExportFunctions.lua)
and [Helios standby altimeter decoder](https://github.com/edowson/Helios/blob/master/Helios/Interfaces/DCS/FA18C/Functions/Altimeter.cs).
These are independently maintained references, not a qualification of the
user's installed DCS version. No source implementation is bundled or copied.

After standby readback and failure handling are confirmed, evaluate scoped
pressure control with expiry, matching session and simulator readback. A standby
knob command must never be described as changing every Hornet altitude reference.
