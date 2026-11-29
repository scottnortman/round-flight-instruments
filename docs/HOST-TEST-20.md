# Round Instruments 0.2.0-test.20

1. On the simulator PC, close DCS and exit the Round Instruments tray.
   Run `round-instruments-0.2.0-test.20-setup.exe` over the existing installation.
   Keep the same Test.18 board firmware used by Test.19.
2. Start Round Instruments and load your usual DCS aircraft with DEMO off.
   The tray selects the aircraft profile automatically. Check **Status** for
   the detected aircraft and the profile confirmed by the board.
3. Select **Turn Coordinator**. Fly straight, then make shallow left and
   right turns. Look for a steadier turn needle and check that it follows the
   direction of each turn. The connector averages up to two heading
   intervals over at most 100 ms.
4. Pause for a few seconds and resume in steady flight. Verify that the
   live reading clears during the pause and returns with fresh data.
   Check Altimeter and the Combined panel during the same session.

The Windows update carries over the configured DCS export location and USB
enrollment. For first-time DCS setup, select **Simulator: DCS World** and use
**Set up DCS export** with DCS closed. Select the DCS folder under Saved Games.
