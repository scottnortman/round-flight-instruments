# Round Instruments 0.3.1-test.25

1. Close DCS and exit Round Instruments. Run
   `round-instruments-0.3.1-test.25-setup.exe` and start the tray. Complete
   DCS setup from the tray if prompted.
2. For the final VSI layout, use the standalone VSI centerline firmware
   or firmware built from the Test.25 tag. On the VSI, UP and DN should
   flank the zero tick. The original Windows bundle includes the
   earlier Test.24 firmware.
3. Load the F-5E in DCS and check **Aircraft identity** in tray **Status**.
   The clickable Tiger II and Remastered report `F-5E-3`. Flaming Cliffs
   reports `F-5E-3_FC` and uses the simulator's native slip-ball export.
4. Select **Turn Coordinator** with DEMO off. In flight, use gentle rudder
   inputs in each direction. Compare the gauge ball's movement and center
   position with the cockpit ball. Check that the small aircraft still
   moves during turns and that the altimeter follows the cockpit.
5. If the ball still shows **NO DATA**, record the exact aircraft identity
   and export a diagnostics ZIP from tray **Status** while the cockpit
   is active.
6. If you have the Heatblur F-4E Phantom II, check its cockpit ball in
   the same way. Its aircraft identity is `F-4E-45MC`.
