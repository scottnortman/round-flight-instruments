# Round Instruments display firmware update

The bundle's START-HERE guide identifies when a firmware update is needed.
The update preserves existing calibration.

For Waveshare ESP32-S3-Touch-LCD-2.8C SKU 29086, 16 MiB. Windows setup installs
the tray app. Use the included helper to update the instrument.

Extract the complete test package, including `manifest.json`, `firmware` and
`scripts`. Close the Round Instruments tray and all serial terminals. Connect
the board's UART USB and find its COM number in Windows Device Manager.

Use Python/esptool as with the previous firmware bundle. If needed:

```powershell
py -m pip install esptool
```

From the extracted package directory, replace COMx with your board's COM port:

```powershell
py scripts/flash_test_firmware.py --port COMx
```

The helper validates hashes and partition layout before opening the port. It
writes only bootloader, partition table and application, preserving NVS device
UUID, saved gauge and IMU calibration. Do not erase flash/NVS. CLI remains
921600/8N1. Restart the tray after the board restarts.

Use the previous release's firmware bundle and its flash instructions if you
need to restore that firmware.
