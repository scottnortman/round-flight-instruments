"""Exercise remote-PC helpers in isolated folders and on real loopback UDP."""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import threading
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
TOOLS = Path(os.environ.get('RFI_DCS_TOOLS', ROOT / 'integrations/dcs')).resolve()
POWERSHELL = shutil.which('powershell')


@unittest.skipUnless(os.name == 'nt' and POWERSHELL, 'Windows PowerShell helpers')
class DcsTools(unittest.TestCase):
    def invoke(self, name, *args, **kwargs):
        return subprocess.run([POWERSHELL, '-NoProfile', '-NonInteractive', '-File',
                               str(TOOLS/name), *map(str, args)], capture_output=True,
                              text=True, timeout=12, **kwargs)

    def install(self, directory):
        return self.invoke('Install-DCS-Export.ps1', '-SavedGamesDirectory', directory)

    def test_installer_backs_up_and_preserves_original_bytes_and_is_idempotent(self):
        with tempfile.TemporaryDirectory(prefix='rfi-export tools ') as tmp:
            saved = Path(tmp)/'DCS'
            scripts = saved/'Scripts'
            scripts.mkdir(parents=True)
            original = b'-- existing UTF-8 export: \xc3\xa9\r\nLuaExportStart = function() end'
            export = scripts/'Export.lua'
            export.write_bytes(original)
            old_adapter = b'-- previous adapter bytes\n'
            (scripts/'RoundInstrumentsExport.lua').write_bytes(old_adapter)
            result = self.install(saved)
            self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
            updated = export.read_bytes()
            self.assertTrue(updated.startswith(original))
            self.assertEqual(updated.count(b'dofile('), 1)
            backups = list((scripts/'RoundInstruments-backups').iterdir())
            self.assertEqual(len(backups), 1)
            self.assertEqual((backups[0]/'Export.lua').read_bytes(), original)
            self.assertEqual((backups[0]/'RoundInstrumentsExport.lua').read_bytes(), old_adapter)
            self.assertEqual((scripts/'RoundInstrumentsExport.lua').read_bytes(),
                             (TOOLS/'RoundInstrumentsExport.lua').read_bytes())
            result = self.install(saved)
            self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
            self.assertEqual(export.read_bytes(), updated)

    def test_installer_creates_export_for_a_new_scripts_directory(self):
        with tempfile.TemporaryDirectory() as tmp:
            saved = Path(tmp)/'DCS'
            saved.mkdir()
            result = self.install(saved)
            self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
            self.assertIn(b'dofile(', (saved/'Scripts/Export.lua').read_bytes())

    def test_startup_refresh_updates_existing_adapter_and_leaves_disabled_hook_disabled(self):
        with tempfile.TemporaryDirectory() as tmp:
            saved = Path(tmp) / 'DCS'
            scripts = saved / 'Scripts'
            scripts.mkdir(parents=True)
            export = scripts / 'Export.lua'
            adapter = scripts / 'RoundInstrumentsExport.lua'
            adapter.write_bytes(b'-- old Round Instruments adapter')
            original = b'-- other integrations\r\ndofile(lfs.writedir() .. "Scripts/RoundInstrumentsExport.lua")\r\n'
            export.write_bytes(original)
            result = self.invoke('Install-DCS-Export.ps1', '-SavedGamesDirectory', saved, '-RefreshExisting')
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual(export.read_bytes(), original)
            self.assertEqual(adapter.read_bytes(), (TOOLS / adapter.name).read_bytes())
            export.write_bytes(b'-- other integrations')
            result = self.invoke('Install-DCS-Export.ps1', '-SavedGamesDirectory', saved, '-RefreshExisting')
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(export.read_bytes(), b'-- other integrations')

    def test_installer_preserves_existing_imported_aircraft_binding_data(self):
        with tempfile.TemporaryDirectory() as tmp:
            saved=Path(tmp)/'DCS';scripts=saved/'Scripts';scripts.mkdir(parents=True)
            data=b'RFI_BINDINGS1\nP1 46697874757265 abcdef12 1 ias\n'
            (scripts/'RoundInstrumentsProfiles.rfi').write_bytes(data)
            result=self.install(saved)
            self.assertEqual(result.returncode,0,result.stdout+result.stderr)
            self.assertEqual((scripts/'RoundInstrumentsProfiles.rfi').read_bytes(),data)

    def test_tray_setup_rejects_wrong_folder_before_creating_scripts(self):
        with tempfile.TemporaryDirectory() as tmp:
            wrong = Path(tmp)/'game installation'
            wrong.mkdir()
            result = self.invoke('Install-DCS-Export.ps1', '-SavedGamesDirectory', wrong,
                                 '-RequireDcsDirectory')
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('Choose the DCS folder inside Saved Games', result.stderr)
            self.assertFalse((wrong/'Scripts').exists())

    def test_tray_setup_accepts_a_realistic_saved_games_folder(self):
        with tempfile.TemporaryDirectory() as tmp:
            saved = Path(tmp)/'DCS custom folder'
            (saved/'Config').mkdir(parents=True)
            (saved/'Logs').mkdir()
            result = self.invoke('Install-DCS-Export.ps1', '-SavedGamesDirectory', saved,
                                 '-RequireDcsDirectory')
            self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
            self.assertIn('Export installed in', result.stdout)
            self.assertIn(b'dofile(', (saved/'Scripts/Export.lua').read_bytes())

    def test_installer_recognizes_an_existing_manual_loader(self):
        with tempfile.TemporaryDirectory() as tmp:
            saved = Path(tmp)/'DCS'
            (saved/'Scripts').mkdir(parents=True)
            export = saved/'Scripts/Export.lua'
            original = b"-- user's other export\ndofile( lfs.writedir() .. 'Scripts/RoundInstrumentsExport.lua' )\n"
            export.write_bytes(original)
            result = self.install(saved)
            self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
            self.assertEqual(export.read_bytes(), original)

    def test_installer_rejects_utf16_without_modifying_existing_export(self):
        with tempfile.TemporaryDirectory() as tmp:
            saved = Path(tmp)/'DCS'
            (saved/'Scripts').mkdir(parents=True)
            export = saved/'Scripts/Export.lua'
            original = '-- old script'.encode('utf-16')
            export.write_bytes(original)
            result = self.install(saved)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(export.read_bytes(), original)
            self.assertFalse((saved/'Scripts/Export.lua.tmp').exists())

    def test_installer_recognizes_utf8_bom_before_the_first_loader(self):
        with tempfile.TemporaryDirectory() as tmp:
            saved = Path(tmp)/'DCS'
            (saved/'Scripts').mkdir(parents=True)
            export = saved/'Scripts/Export.lua'
            original = b'\xef\xbb\xbfdofile(lfs.writedir() .. "Scripts/RoundInstrumentsExport.lua")\r\n'
            export.write_bytes(original)
            result = self.install(saved)
            self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
            self.assertEqual(export.read_bytes(), original)

    def capture(self, path, send=True, max_bytes=8192, eagle=False):
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as reserve:
            reserve.bind(('127.0.0.1', 0))
            port = reserve.getsockname()[1]
        stop = threading.Event()
        packet = 'RFI_DCS2 10 1 1000 1 46412d3138435f686f726e6574 running 0.1 -0.2 51.444444444 -0.1 5.08 0.1 0.2 0.345 0.6 0.9 0.2 -0.25'
        if eagle:
            packet = 'RFI_DCS3 10 1 1000 1 462d313543 running 0.1 -0.2 231.5 -0.1 5.08 3048 1.25 -0.3 0.75'

        def sender():
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as udp:
                while not stop.is_set():
                    udp.sendto(b'unrelated', ('127.0.0.1', port))
                    udp.sendto(packet.encode(), ('127.0.0.1', port))
                    stop.wait(.01)

        worker = threading.Thread(target=sender, daemon=True)
        if send:
            worker.start()
        try:
            result = self.invoke('Capture-DCS-Export.ps1', '-Port', port,
                                 '-DurationSeconds', 1, '-MaxBytes', max_bytes,
                                 '-OutputPath', path)
            return result, packet
        finally:
            stop.set()
            if send:
                worker.join(timeout=2)

    def test_capture_preserves_raw_packets_filters_other_data_and_is_bounded(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'capture.jsonl'
            result, packet = self.capture(path, max_bytes=1024)
            self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
            self.assertLessEqual(path.stat().st_size, 1024)
            records = [json.loads(line) for line in path.read_text().splitlines()]
            self.assertGreater(len(records), 0)
            self.assertTrue(all(r['packet'] == packet for r in records))
            self.assertTrue(all(isinstance(r['capture_utc_ms'], int) for r in records))

    def test_capture_never_overwrites_previous_evidence(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'capture.jsonl'
            path.write_text('previous evidence')
            result, _ = self.capture(path, send=False)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(path.read_text(), 'previous evidence')

    def test_capture_keeps_the_new_f15c_payload(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'f15c.jsonl'
            result, packet = self.capture(path, max_bytes=1024, eagle=True)
            self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
            records = [json.loads(line) for line in path.read_text().splitlines()]
            self.assertTrue(records)
            self.assertTrue(all(r['packet'] == packet for r in records))

    def test_capture_reports_silence_instead_of_claiming_success(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'capture.jsonl'
            result, _ = self.capture(path, send=False)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('No DCS export received', result.stderr)
            self.assertEqual(path.stat().st_size, 0)


if __name__ == '__main__':
    unittest.main()
