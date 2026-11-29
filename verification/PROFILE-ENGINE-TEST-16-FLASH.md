# Test.16 firmware flash — November 26, 2026

User connected the unit and explicitly requested the upgrade. Verified its
enrolled CH343 UART identity on COM5 and its ESP32-S3 MAC before writing.
The UART port was available for flashing.

Installed the validated firmware from the final test.16 package using its
packaged flash helper and existing ESP-IDF Python/esptool 4.13.0. This is the
same firmware image included in test.15; no rebuild was performed.

ELF SHA256: CE50037816B41DE3ECC3E8626FB1440BA1E82EA5D69CECE860B08EE148C9DF90.

All five package firmware hashes passed. Existing partition table matched the
package. Backed up the partition table plus NVS/PHY before flashing. Wrote only
bootloader at 0x0, table at 0x8000 and application at 0x10000. Each esptool write
hash verified. Independent full readback of all three segments then matched
the packaged files byte-for-byte. NVS/PHY at 0x9000–0xffff also matched the
preflash backup byte-for-byte.

The board rebooted successfully and reports `gauge_config=G1 jet_data=J1`.
The enrolled device UUID persisted. Saved Attitude
selection and calibration generation 4 were retained; the complete calibration
status response matches its preflash response. Settings loaded with zero writes,
failures or pending changes. Display is ready, backlight on, advancing at about
31 FPS, with no display failure, deadline blanks or owner timing fault.

Board left on saved Attitude, DEMO off, local simulation source with missing
measurements pending live input. No settings/calibration changes, synthetic
flight test, app installation or live DCS qualification performed. COM5 released.

Evidence:

- `artifacts/test16-board-preflash.json`
- `artifacts/test16-board-persistent-before.bin`
- `artifacts/test16-board-flash.log`
- `artifacts/test16-board-flash-readback.bin`
- `artifacts/test16-board-readback.log`
- `artifacts/test16-board-postflash.json`
