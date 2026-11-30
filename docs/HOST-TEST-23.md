# Round Instruments 0.3.1-test.23

1. Close the simulator and exit Round Instruments. Run
   `round-instruments-0.3.1-test.23-setup.exe` to get automatic MSFS bands.
2. For the smaller source labels and needle layering, update the gauge
   firmware from the extracted Test.23 bundle. Follow `FLASH-INSTRUCTIONS.md`
   for the UART USB connection and COM port.
3. Start the tray and let it scan. To scan immediately, open **Aircraft
   profiles**, then **Edit profiles** and **Refresh list**. The scan can fill
   missing bands in untouched profiles from earlier builds. A profile you
   edited retains your values.
4. In MSFS, load the ICON aircraft you tested with DEMO off. Check that
   **Status** shows the expected aircraft and a confirmed profile. Compare
   the white, green and yellow arcs and the red line with the sim. Check
   the **Limits reference** in the profile editor to see which configuration
   supplied the values.
5. Select a second aircraft or livery and confirm that the bands follow its
   profile. Aircraft need a complete readable set of limits for automatic
   bands. For custom or protected panels without those values, use the
   existing manual profile controls.
6. Check the source label on each gauge. On the altimeter, pass through about
   500 ft indicated to bring the long hand across the altitude readout. On a
   DCS aircraft reporting Mach, check the needle and its tail as they cross
   the Mach box. Where an indicator crosses a label or readout, the indicator
   should be visible in front.
