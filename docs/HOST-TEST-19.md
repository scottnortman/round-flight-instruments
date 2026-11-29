# Round Instruments 0.2.0-test.19

1. On the simulator PC, close DCS and choose **Exit** in the Round Instruments
   tray menu. Run `round-instruments-0.2.0-test.19-setup.exe` over the existing
   installation. Test.19 uses the Test.18 board firmware.
2. Start the tray. Confirm **Simulator: DCS World** and **Connect automatically**.
   Leave DCS closed while the tray updates the exporter in the previously
   configured Saved Games folder. A first-time DCS installation needs
   **Set up DCS export** once. Existing USB enrollment carries over.
3. Start DCS and enter a powered F-5 cockpit with DEMO off on the board. The
   app uses the live aircraft identity to pick and verify a gauge profile.
   Scanning and choosing a profile are optional. If **Use defaults** was
   explicitly enabled in Test.19, choose **Match aircraft automatically**
   in Aircraft profiles to restore automatic selection.
4. In tray **Status**, confirm the identity and look for the profile and
   airspeed/VSI scales after **confirmed by board**. The bundled F-5E
   profile uses 850 KIAS and a ±6,000 ft/min VSI. Previously saved profiles
   retain their display settings.
5. Check the Altimeter and Turn Coordinator. The full-fidelity F-5E
   (`F-5E-3`, including Remastered) uses the cockpit altimeter and pressure
   drums. Compare both numbers with the cockpit and change the cockpit
   pressure setting to check that the board follows. The Flaming Cliffs
   F-5E (`F-5E-3_FC`) uses estimated pressure altitude and reference pressure.
   In both versions, the turn indication uses heading changes and separately
   displays the simulator's slip-ball value. Compare shallow left and right
   turns and rate recovery after pause.
6. Switch to a different aircraft and back without opening Aircraft profiles.
   Status should show the new aircraft and board-confirmed settings. If an
   aircraft has no tailored profile, standard DCS gauges use the simulator's
   available native readings. Unsupported readings remain unavailable.

The simulator and board still need a one-time connection setup. Afterward,
flight-to-flight selection follows the live aircraft. Live F-5 cockpit agreement
is pending. If a check fails, use **Export diagnostics…** and include the
aircraft identity, expected and observed readings, and Gauge profile from Status.
