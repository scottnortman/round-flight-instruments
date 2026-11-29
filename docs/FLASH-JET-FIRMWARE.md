# Round Instruments display firmware update

Follow the update instructions in your bundle's START-HERE guide. Test.16
reuses the test.15 image. Test.17 adds a new image for reference pressure and
estimated pressure altitude. These updates preserve existing calibration.

For Waveshare ESP32-S3-Touch-LCD-2.8C SKU 29086, 16 MiB. This is a new local test
image; the accepted v0.2.0 firmware does not decode the new Mach/MSL quantities.
Windows setup leaves firmware flashing to the package helper.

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

Keep the previous v0.2.0 firmware bundle for rollback. Follow its existing flash
instructions to restore the accepted image if this test shows a regression.
