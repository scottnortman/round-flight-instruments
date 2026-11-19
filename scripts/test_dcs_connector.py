"""Native loopback UDP -> connector -> desktop T2 receiver integration."""
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import threading
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
BIN = Path(os.environ.get('RFI_NATIVE_BIN', ROOT / 'target/debug')).resolve()
SUFFIX = '.exe' if os.name == 'nt' else ''


class DcsConnector(unittest.TestCase):
    def run_stream(self, stale=False, hornet=False):
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as reserve:
            reserve.bind(('127.0.0.1', 0))
            port = reserve.getsockname()[1]
        stop = threading.Event()

        def send():
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as udp:
                seq = 0
                while not stop.is_set():
                    seq += 1
                    wall = int(time.time()*1000) - (2000 if stale else 0)
                    packet = f'RFI_DCS1 1234 {seq} {wall} {seq*20} 54462d353144 running 0.1 -0.2 51.444444444 -0.1 5.08'
                    if hornet:
                        packet = f'RFI_DCS2 1234 {seq} {wall} {seq*20} 46412d3138435f686f726e6574 running 0.1 -0.2 51.444444444 -0.1 5.08 0.1 0.2 0.345 0.6 0.9 0.2 -0.25'
                    udp.sendto(packet.encode(), ('127.0.0.1', port))
                    stop.wait(.02)

        worker = threading.Thread(target=send, daemon=True)
        worker.start()
        try:
            with tempfile.TemporaryDirectory(prefix='rfi-dcs-test-') as tmp:
                result = subprocess.run([str(BIN / ('instrument-connector'+SUFFIX)), 'run',
                    '--desktop', str(BIN / ('desktop-cli'+SUFFIX)), '--dcs', f'127.0.0.1:{port}',
                    '--sixpack', '--duration', '1', '--log-dir', tmp],
                    capture_output=True, text=True, timeout=10)
                self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
                folder = next(Path(tmp).iterdir())
                summary = json.loads((folder/'summary.json').read_text())
                records = [json.loads(line) for p in folder.glob('events-*.jsonl')
                           for line in p.read_text().splitlines()]
                return summary, records
        finally:
            stop.set()
            worker.join(timeout=2)

    def test_udp_data_reaches_existing_t2_receiver_with_unavailable_cockpit_values(self):
        summary, records = self.run_stream()
        self.assertEqual(summary['end'], 'stopped')
        frames = [r['frame'].split() for r in records if 'frame' in r]
        running = [f for f in frames if f[4] == 'running']
        self.assertGreater(len(running), 10)
        for frame in running:
            fields = {int(v.split(':')[0]): v.split(':')[3] for v in frame[5:-1]}
            self.assertAlmostEqual(float(fields[6]), 100., places=2)
            self.assertAlmostEqual(float(fields[8]), 1000., places=2)
            for key in [1, 2, 3, 9, 10]:
                # T2 is a complete snapshot: omitted keys explicitly clear the
                # receiver field, just like an encoded Missing value.
                self.assertEqual(fields.get(key, '-'), '-')
        self.assertEqual(frames[-1][4], 'disconnected')
        self.assertFalse(any('control_request' in r for r in records))

    def test_old_udp_packets_never_become_valid_board_readings(self):
        _, records = self.run_stream(stale=True)
        frames = [r['frame'].split() for r in records if 'frame' in r]
        self.assertFalse(any(f[4] == 'running' for f in frames))

    def test_writeback_is_rejected_before_device_open(self):
        result = subprocess.run([str(BIN / ('instrument-connector'+SUFFIX)), 'run',
            '--desktop', 'does-not-exist', '--dcs', '127.0.0.1:7790', '--sixpack', '--writeback'],
            capture_output=True, text=True, timeout=5)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('writeback requires MSFS', result.stderr)

    def test_hornet_standby_altitude_qnh_and_slip_reach_the_t2_receiver(self):
        _, records = self.run_stream(hornet=True)
        frames = [r['frame'].split() for r in records if 'frame' in r]
        running = [f for f in frames if f[4] == 'running']
        self.assertGreater(len(running), 10)
        for frame in running:
            fields = {int(v.split(':')[0]): v.split(':')[3] for v in frame[5:-1]}
            self.assertEqual(float(fields[1]), 12345.)
            self.assertAlmostEqual(float(fields[3]), 29.92, places=3)
            self.assertEqual(float(fields[10]), -.25)
            self.assertEqual(fields.get(2, '-'), '-')
            self.assertEqual(fields.get(9, '-'), '-')
        self.assertEqual(frames[-1][4], 'disconnected')
        self.assertFalse(any('control_request' in r for r in records))


if __name__ == '__main__':
    unittest.main()
