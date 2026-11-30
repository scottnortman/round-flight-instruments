# Round Instruments 0.3.1-test.24

1. Close DCS and exit Round Instruments. Run
   `round-instruments-0.3.1-test.24-setup.exe` to update the connector and
   the bundled DCS aircraft bindings.
2. Start the tray with DCS still closed. If it prompts for DCS setup,
   complete the setup and confirm it shows the correct Saved Games folder.
3. Launch DCS and enter the pilot seat of a powered Heatblur F-4E Phantom II.
   In tray **Status**, check for aircraft identity `F-4E-45MC` and a confirmed
   profile. Leave DEMO off on the gauges.
4. Select the Turn Coordinator. In flight, apply gentle rudder inputs on
   each side and compare the gauge's ball direction and center position
   with the cockpit ball. Make a shallow turn in each direction and check
   that the small aircraft on the gauge still responds to turn rate.
5. For the display changes, use the Test.24 firmware in this bundle. Follow
   `FLASH-INSTRUCTIONS.md` for the UART USB connection and COM port.
6. On the VSI, climb and descend through the range where the needle used
   to cross the UP and DN letters. Confirm both letters stay readable.
7. On Attitude, check that the dark background fits `DCS WORLD` or
   `MSFS 2020` with a small border. Switch to DEMO and back and check for
   the same small border around each caption.
