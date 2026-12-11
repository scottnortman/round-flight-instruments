# Round Flight Instruments

Round Flight Instruments turns a **Waveshare ESP32-S3-Touch-LCD-2.8C (SKU 29086)** into a USB
instrument for **Microsoft Flight Simulator 2020** or **DCS World**. The 480 × 480 touchscreen
shows one face at a time. With Test.26, one Windows tray app can drive up to **16 gauges** from the
same simulator session, so six displays can form a full six-pack.

**[Download the public v0.3.0 installer and firmware](https://github.com/scottnortman/round-flight-instruments/releases/tag/v0.3.0)** · [v0.3.0 installation instructions](docs/releases/v0.3.0.md#installation) · [Test.26 source](https://github.com/scottnortman/round-flight-instruments/tree/v0.3.1-test.26)

**For simulators and bench use only.**

## Gauge faces

| Airspeed | Attitude | Altimeter |
| :---: | :---: | :---: |
| <img src="docs/images/test26/airspeed.png" width="240" alt="Indicated airspeed dial with colored speed bands"> | <img src="docs/images/test26/attitude.png" width="240" alt="Artificial horizon in a climbing right bank"> | <img src="docs/images/test26/altimeter.png" width="240" alt="Three-pointer altimeter with a numeric altitude readout and pressure window"> |
| **Turn Coordinator** | **Magnetic Heading** | **Vertical Speed (VSI)** |
| <img src="docs/images/test26/turn-coordinator.png" width="240" alt="Turn coordinator with a right turn and an offset slip ball"> | <img src="docs/images/test26/heading.png" width="240" alt="Rotating magnetic heading card indicating east"> | <img src="docs/images/test26/vertical-speed.png" width="240" alt="Vertical speed dial indicating a climb, with UP and DN beside the zero tick"> |

| Combined | DEBUG |
| :---: | :---: |
| <img src="docs/images/test26/combined.png" width="240" alt="Combined flight panel with an artificial horizon and five instrument readouts"> | <img src="docs/images/test26/debug.png" width="240" alt="Telemetry debug screen with values, sample ages and validity"> |

*The Test.26 renderer produced these 480 × 480 previews from simulated readings. Instrument
lettering by Leonardo Di Lena / MS33558C.*

## Install on the simulator PC

- **Public release.** Download the **v0.3.0** installer, complete firmware bundle, and
  `SHA256SUMS.txt` from the release page. Windows shows the installer as `0.2.0-test.20`. Follow
  the [v0.3.0 installation guide](docs/releases/v0.3.0.md#installation) for that build's tray menus.
- **Test.26.** The multi-gauge setup below applies to `0.3.1-test.26`. GitHub has the
  [tagged source](https://github.com/scottnortman/round-flight-instruments/tree/v0.3.1-test.26). If
  you already have the test bundle, use `round-instruments-0.3.1-test.26-setup.exe` and its bundled
  setup and firmware instructions. [Test.26 setup and acceptance checklist](docs/HOST-TEST-26.md).

Close the simulator, exit any running Round Instruments tray app, and run the installer over the
existing installation. It includes the SimConnect runtime for MSFS 2020. For a gauge that needs a
firmware update, extract the complete matching bundle and follow its `FLASH-INSTRUCTIONS.md`.
Test.26 also works with the Test.25 VSI centerline firmware.

## Connect and fly with Test.26

1. **Connect the gauges.** Use a data cable from each gauge's **UART USB** port. Use a powered USB
   hub for several gauges. Close any serial terminal or other connector using the ports. The default
   is **Options → Settings → Gauges → All connected gauges**. To use one specific unit, select its
   port from the same menu.
2. **Open Round Instruments.** Click its icon by the Windows clock or open it from **Start**. The
   main window shows **Simulator**, **Aircraft**, **Gauges**, and **Profile**.
   **Options → Settings → Simulator → Automatic** is the default. That menu also lets you choose
   **MSFS 2020** or **DCS World** directly.
3. **Set up DCS export on first use.** If prompted, close DCS to let Round Instruments finish the
   setup. If it asks you to **Choose DCS folder**, select the DCS folder under **Saved Games** that
   contains `Config` and `Logs`. You can also open **Options → Settings → Set up DCS export**. The
   export setup preserves existing integrations.
4. **Choose a face on each unit.** Hold the dial center for one second, release, and tap a face. The
   unit remembers its selection. For live readings, open the menu and turn **DEMO** off if its
   caption is visible.
5. **Enter an active cockpit.** The window should say **Gauges live**, with a count such as
   **6 of 6 live** for a six-pack. Check the displayed aircraft and profile.
   **Options → Diagnostics → Connection details** shows the port, instrument, and profile status for
   each gauge. Use **Export diagnostics** in the same menu if a gauge fails to connect or
   acknowledge a profile.

Closing the window with **X** keeps the connection running in the tray. Use
**Options → Pause connection** to pause it, **Resume connection** to reconnect, or **Exit** to stop
the app. **Settings → Start with Windows** controls startup at sign-in.

### Aircraft profiles

Open **Aircraft profiles** from the main window to browse installed aircraft and see their airspeed
and VSI ranges. Choose **Edit profiles** to adjust and preview a profile. **Refresh list** scans
known installations and **Scan folder** scans a folder you choose. Use
**Match aircraft automatically** to follow the aircraft in the simulator, **Use selected profile**
for an override, or **Use defaults** for standard scales. Check **Profile** in the main window and
**Connection details** for confirmation.
[Aircraft matching and profile format](docs/AIRCRAFT-PROFILE-BINDINGS.md).

### MSFS and DCS controls

- **MSFS 2020** supports optional barometer writeback from the active Altimeter or Combined face.
  Choose **Options → Settings → MSFS read-only** to disable it. When writeback is enabled, **Apply**
  sends the draft to MSFS and the gauges follow the simulator's confirmed setting.
- **DCS World** connections are read-only. Available instrument readings depend on the aircraft and
  its export bindings. The **DEBUG** face shows which readings are arriving, their age, and their
  validity. [DEBUG guide](docs/DEBUG.md).

Test.26 has passed a live single-gauge check and a multi-gauge fixture test. The physical six-gauge
cockpit check is pending. [Six-gauge test checklist](docs/HOST-TEST-26.md).

## Touch controls and standalone use

| Gauge menu | Barometer editor |
| :---: | :---: |
| <img src="docs/images/test26/gauge-menu.png" width="240" alt="Touch menu showing eight faces plus Calibrate, Demo, Info, and Cancel"> | <img src="docs/images/test26/barometer-editor.png" width="240" alt="Barometer editor with minus, 29.92, plus, Cancel, and Apply buttons"> |

- **Barometer.** Hold the Altimeter pressure window for about **0.25 seconds**, then release. On
  **Combined**, tap **QNH**. Use **−/+** for 0.01 inHg steps, **29.92** to reset the draft, and
  **Apply** to commit. **Cancel** discards the draft. Pressure editing is available in local
  simulation or with MSFS writeback enabled and valid data.
  [Barometer touch controls](docs/TOUCH.md).
- **Altimeter readout.** Tap the outlined numeric altitude window to hide or show its digits.
  [Combined and altimeter controls](docs/CONSOLIDATED.md).
- **DEMO.** Open the gauge menu and tap **DEMO** to exercise the faces without a simulator. Tap it
  again to return to normal readings. [Demo controls](docs/DEMO.md).
- **INFO and CALIBRATE.** Use **INFO** to find the firmware revision and device UUID. **CALIBRATE**
  opens the onboard IMU's LEVEL and FULL 24 routines for bench use.
  [Device info](docs/DEVICE-SETTINGS.md) · [IMU calibration](docs/IMU-CALIBRATION.md).

For serial bench use, exit the tray and open the board's UART at
**921600 baud, 8N1, no flow control**, with local echo off. Try `source sim`, `sim preset level`,
and `sim takeoff 60`. Close the terminal before restarting the tray. [CLI reference](docs/CLI.md).

## Explore the project

- [Run the interactive browser gauges or the Rust desktop simulator](docs/GETTING-STARTED.md)
- [Display architecture and firmware development](docs/DISPLAY.md)
- [License](LICENSE) · [Third-party notices](THIRD-PARTY-NOTICES.md)

Developed with OpenAI ChatGPT and Codex under Scott Nortman's direction.
