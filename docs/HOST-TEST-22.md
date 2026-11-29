# Round Instruments 0.3.1-test.22

1. Exit the existing tray app and close the simulator. Run
   `round-instruments-0.3.1-test.22-setup.exe` over your current installation.
   This build uses the v0.3.0 board firmware.
2. Click the Round Instruments icon by the clock, or open **Round Instruments**
   from Start. The main window shows the simulator, aircraft, gauge and
   profile. Follow the setup prompt if one appears. With a single gauge and
   one configured simulator, connect the UART USB cable and start a flight.
3. In DCS, close the simulator once if the window asks you to finish exporter
   setup. If several Saved Games folders are present, use **Choose DCS folder**
   and select the folder containing `Config` and `Logs`.
4. With DEMO off on the gauge, enter a cockpit. Confirm **Gauges live** and
   check the aircraft and profile. Switch aircraft and watch the window update.
5. Open **Aircraft profiles**. Select an aircraft to see its airspeed and VSI
   ranges. **Edit profiles** opens the full editor on the highlighted profile.
   Use **Back** to return to the live view.
6. In **Options**, pause and resume the connection to check the prompt.
   Under **Diagnostics**, open **Connection details** for the full report.
   Close the window using **X** and verify the gauge remains connected. Use
   **Exit** when you want to stop the tray app.
