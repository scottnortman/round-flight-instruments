# Round Instruments 0.3.1-test.26

1. Exit Round Instruments and install
   `round-instruments-0.3.1-test.26-setup.exe` on the simulator PC.
   The accepted Test.25 VSI centerline firmware works with this host.
   For gauges that need a firmware update, use the included image and
   follow FLASH-INSTRUCTIONS.md.
2. Connect each gauge's UART USB port to a powered hub. Connect the hub
   to the PC and plug in its power supply. The tray uses **Settings →
   Gauges → All connected gauges** by default. It supports up to 16 gauges.
3. On each gauge, turn DEMO off and use its instrument menu to pick a
   face. For a six-pack, choose Airspeed, Attitude, Altimeter, Turn
   Coordinator, Heading, and VSI. The gauge remembers its own selection.
4. Open MSFS or DCS and enter a cockpit. Check that the tray reports
   **6 of 6 live**. In **Diagnostics → Connection details**, check the
   instrument and profile status listed for each USB port.
5. Switch aircraft and check that each gauge follows the new aircraft.
   Check that the airspeed and VSI scales follow the acknowledged profile.
6. While flying, unplug one gauge at the hub. Check that the other
   five stay live. Plug the gauge in again, using a different hub port
   if available. It should resume on the same instrument without
   restarting the simulator or tray.
7. In MSFS, if writeback is enabled, change the barometer from the
   Altimeter. Check that MSFS accepts it and that all Altimeter or
   Combined faces follow the simulator's updated setting. DCS connections
   are read-only.
8. Pause and resume the simulator. Check that the gauges reflect the
   lifecycle change, then return to live readings. Export tray diagnostics
   if a gauge fails to connect or confirm its profile.
