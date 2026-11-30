"""Native loopback UDP -> connector -> desktop T2 receiver integration."""
import json
import math
import shutil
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
    @staticmethod
    def profile(simulator='dcs'):
        return {'schema_version': 1, 'profile_uuid': '00000000-0000-4000-8000-000000000014',
                'revision': 1, 'name': 'DCS fixture scales',
                'aircraft': {'simulator': simulator, 'package': 'FA-18C_hornet', 'variant': 'stock'},
                'gauges': {'airspeed': {'full_scale_kias': 600, 'scale': 'linear',
                                       'limits': None, 'limits_reference': ''},
                           'altimeter': {'altitude_unit': 'feet', 'pressure_unit': 'inhg'},
                           'attitude': {'angle_unit': 'degrees'},
                           'heading': {'reference': 'magnetic'},
                           'turn': {'standard_rate_deg_per_sec': 3},
                           'vertical_speed': {'full_scale_fpm': 6000}}}

    def run_stream(self, stale=False, hornet=False, profile=False, eagle=False, pressure=False, tiger=None, phantom=False):
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as reserve:
            reserve.bind(('127.0.0.1', 0))
            port = reserve.getsockname()[1]
        stop = threading.Event()
        plans = {fields[1]: fields[2] for fields in (
            line.split() for line in (ROOT / 'integrations/dcs/RoundInstrumentsProfiles.rfi')
            .read_text(encoding='ascii').splitlines()[1:])}

        def send():
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as udp:
                seq = 0
                while not stop.is_set():
                    seq += 1
                    wall = int(time.time()*1000) - (2000 if stale else 0)
                    packet = f'RFI_DCS1 1234 {seq} {wall} {seq*20} 54462d353144 running 0.1 -0.2 51.444444444 -0.1 5.08'
                    if hornet:
                        packet = f'RFI_DCS2 1234 {seq} {wall} {seq*20} 46412d3138435f686f726e6574 running 0.1 -0.2 51.444444444 -0.1 5.08 0.1 0.2 0.345 0.6 0.9 0.2 -0.25'
                    if eagle:
                        heading = math.radians((359.9 + seq*.06) % 360)
                        packet = f'RFI_DCS3 1234 {seq} {wall} {seq*20} 462d313543 running 0.1 -0.2 231.5 -0.1 5.08 3048 1.25 -0.3 {heading}'
                        if pressure:
                            packet = f'RFI_DCS4 1234 {seq} {wall} {seq*20} 462d313543 running {plans["462d313543"]} 0.1 -0.2 231.5 -0.1 5.08 3048 1.25 -0.3 {heading} 735'
                    if tiger:
                        aircraft = tiger.encode().hex()
                        heading = math.radians((359.9 + seq*.06) % 360)
                        if tiger == 'F-5E-3':
                            instruments = f'-.35 .85 - {heading} 0.1 0.699999988 0.345 0.3 0 0.699999988 0.2'
                        else:
                            instruments = f'3048 .85 -.3 {heading} 735'
                        packet = f'RFI_DCS4 1234 {seq} {wall} {seq*20} {aircraft} running {plans[aircraft]} 0.1 -0.2 231.5 -0.1 5.08 {instruments}'
                    if phantom:
                        aircraft = 'F-4E-45MC'.encode().hex()
                        heading = math.radians((359.9 + seq*.06) % 360)
                        packet = f'RFI_DCS4 1234 {seq} {wall} {seq*20} {aircraft} running {plans[aircraft]} 0.1 -0.2 231.5 -0.1 5.08 3048 .85 -.35 {heading} 735'
                    udp.sendto(packet.encode(), ('127.0.0.1', port))
                    stop.wait(.02)

        worker = threading.Thread(target=send, daemon=True)
        worker.start()
        try:
            with tempfile.TemporaryDirectory(prefix='rfi-dcs-test-') as tmp:
                extra = []
                if tiger or phantom:
                    extra = ['--profiles', str(Path(tmp) / 'empty-profiles')]
                if profile:
                    path = Path(tmp)/'profile.json'
                    settings = self.profile()
                    if eagle:
                        settings['aircraft']['package'] = 'F-15C'
                        settings['gauges']['airspeed']['full_scale_kias'] = 1000
                    path.write_text(json.dumps(settings), encoding='utf-8')
                    extra = ['--gauge-profile', str(path)]
                result = subprocess.run([str(BIN / ('instrument-connector'+SUFFIX)), 'run',
                    '--desktop', str(BIN / ('desktop-cli'+SUFFIX)), '--dcs', f'127.0.0.1:{port}',
                    '--sixpack', '--duration', '1', '--log-dir', str(Path(tmp)/'logs'), *extra],
                    capture_output=True, text=True, timeout=10)
                self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
                if profile:
                    self.assertIn('PROFILE ', result.stdout)
                    self.assertIn('"applied":true', result.stdout)
                if tiger:
                    self.assertIn('"applied":true', result.stdout)
                    self.assertIn(f'"aircraft":"{tiger}"', result.stdout)
                    self.assertIn('"airspeed_max":850', result.stdout)
                    self.assertIn('"vsi_max":6000', result.stdout)
                folder = next((Path(tmp)/'logs').iterdir())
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

    def test_f15c_msl_mach_slip_and_derived_turn_reach_the_real_receiver(self):
        _, records = self.run_stream(eagle=True, profile=True)
        frames = [r['frame'].split() for r in records if 'frame' in r]
        running = [f for f in frames if f[4] == 'running']
        self.assertGreater(len(running), 10)
        for frame in running:
            fields = {int(v.split(':')[0]): v.split(':')[3] for v in frame[5:-1]}
            self.assertAlmostEqual(float(fields[6]), 450., places=3)
            self.assertEqual(float(fields[15]), 10000.)
            self.assertEqual(float(fields[14]), 1.25)
            self.assertEqual(float(fields[10]), -.3)
            for key in [1, 2, 3]:
                self.assertEqual(fields.get(key, '-'), '-')
        rates = [float(v.split(':')[3]) for f in running for v in f[5:-1]
                 if v.startswith('9:') and v.split(':')[3] not in ['-', '!']]
        self.assertGreater(len(rates), 8)
        self.assertTrue(all(abs(v - 3) < .001 for v in rates))
        self.assertTrue(any('telemetry_ready' in r for r in records))
        self.assertEqual(frames[-1][4], 'disconnected')
        self.assertFalse(any('control_request' in r for r in records))

    def test_dcs_profile_is_acknowledged_before_live_telemetry(self):
        _, records = self.run_stream(hornet=True, profile=True)
        self.assertTrue(any('telemetry_ready' in r for r in records))
        self.assertFalse(any('control_request' in r for r in records))

    def test_phantom_ball_and_turn_rate_reach_the_receiver_together(self):
        _, records = self.run_stream(phantom=True)
        running = [r['frame'].split() for r in records
                   if 'frame' in r and r['frame'].split()[4] == 'running']
        rows = [{int(v.split(':')[0]): v.split(':')[3] for v in f[5:-1]} for f in running]
        self.assertGreater(len(rows), 10)
        self.assertTrue(all(float(row[10]) == -.35 for row in rows))
        rates = [float(row[9]) for row in rows if row.get(9, '-') not in ('-', '!')]
        self.assertGreater(len(rates), 8)
        self.assertTrue(all(abs(rate - 3) < .001 for rate in rates))
        self.assertFalse(any('control_request' in r for r in records))

    def test_both_f5_editions_configure_from_live_identity_with_no_saved_profile(self):
        for aircraft in ('F-5E-3', 'F-5E-3_FC'):
            with self.subTest(aircraft=aircraft):
                _, records = self.run_stream(tiger=aircraft)
                frames = [r['frame'].split() for r in records if 'frame' in r]
                running = [f for f in frames if f[4] == 'running']
                self.assertGreater(len(running), 10)
                rows = [{int(v.split(':')[0]): v.split(':')[3] for v in f[5:-1]} for f in running]
                slip = -.35 if aircraft == 'F-5E-3' else -.3
                self.assertTrue(all(float(row[10]) == slip for row in rows))
                rates = [float(row[9]) for row in rows if row.get(9, '-') not in ('-', '!')]
                self.assertGreater(len(rates), 8)
                self.assertTrue(all(abs(rate - 3) < .001 for rate in rates))
                if aircraft == 'F-5E-3':
                    self.assertTrue(all(float(row[1]) == 17345. for row in rows))
                    self.assertTrue(all(abs(float(row[3]) - 30.72) < .001 for row in rows))
                else:
                    self.assertTrue(all(float(row[2]) > 10854. for row in rows))
                    self.assertTrue(all(abs(float(row[16]) - 28.937) < .001 for row in rows))

    def test_f15c_reference_and_pressure_altitude_estimate_reach_the_t2_receiver(self):
        _, records = self.run_stream(eagle=True, pressure=True)
        frames = [r['frame'].split() for r in records if 'frame' in r]
        running = [f for f in frames if f[4] == 'running']
        self.assertGreater(len(running), 10)
        for frame in running:
            fields = {int(v.split(':')[0]): v.split(':')[3] for v in frame[5:-1]}
            self.assertAlmostEqual(float(fields[2]), 10854.44, places=2)
            self.assertAlmostEqual(float(fields[16]), 28.937, places=3)
            self.assertEqual(float(fields[15]), 10000.)
            for key in (1, 3):
                self.assertEqual(fields.get(key, '-'), '-')

    def test_third_aircraft_profile_drives_generic_lua_and_real_t2_receiver(self):
        try:
            from lupa.lua51 import LuaRuntime
        except ImportError:
            self.skipTest('lupa.lua51 needed for actual exporter-to-connector test')
        tools=Path(os.environ.get('RFI_DCS_TOOLS',ROOT/'integrations/dcs'))
        with tempfile.TemporaryDirectory(prefix='rfi-profile-only-') as tmp:
            root=Path(tmp);saved=root/'DCS';scripts=saved/'Scripts';scripts.mkdir(parents=True)
            (saved/'Config').mkdir();(saved/'Logs').mkdir()
            shutil.copy2(tools/'RoundInstrumentsExport.lua',scripts/'RoundInstrumentsExport.lua')
            profiles=root/'profiles';profiles.mkdir()
            p=self.profile();p['schema_version']=2;p['name']='Fixture Jet'
            p['aircraft']['package']='Fixture Jet';p['aircraft']['variant']='offline fixture'
            p['bindings']={'identifiers':['Fixture Jet'],'reference':'OFFLINE FIXTURE; no aircraft qualification asserted',
                'sources':[{'reader':{'kind':'dcs_export','name':name}} for name in ['pitch','bank','ias','magnetic_heading','vsi']]
                    +[{'reader':{'kind':'dcs_argument','device':0,'argument':arg}} for arg in [500,501]],
                'mappings':[{'quantity':q,'operation':{'kind':'linear','input':i,'factor':factor,'offset':offset,**({'wrap':360} if q=='magnetic_heading_deg' else {})}}
                    for q,i,factor,offset in [('pitch_deg',0,180/math.pi,0),('roll_deg',1,180/math.pi,0),
                        ('indicated_airspeed_kt',2,3600/1852,0),('magnetic_heading_deg',3,180/math.pi,0),
                        ('vertical_speed_fpm',4,60/.3048,0),('indicated_altitude_ft',5,10000,0),('barometer_inhg',6,2,28)]]}
            (profiles/(p['profile_uuid']+'.json')).write_text(json.dumps(p),encoding='utf-8')
            with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as reserve:
                reserve.bind(('127.0.0.1',0));port=reserve.getsockname()[1]
            stop=threading.Event();errors=[]
            def sender():
                try:
                    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp:
                        vm=LuaRuntime(unpack_returned_tuples=True)
                        vm.globals().wall=time.time
                        vm.globals().emit=lambda msg:udp.sendto(msg.encode(),('127.0.0.1',port))
                        vm.globals().rootdir=str(saved)+'/'
                        vm.execute('''
model=1
lfs={writedir=function()return rootdir end}
package.preload.socket=function()return {gettime=function()return wall()end,udp=function()return {
settimeout=function()end,setpeername=function()return 1 end,send=function(self,msg)return emit(msg)end,close=function()end}end}end
function LoGetModelTime()return model end
function LoIsOwnshipExportAllowed()return true end
function LoGetSelfData()return {Name='Fixture Jet',Heading=.2}end
function LoGetADIPitchBankYaw()return .1,-.2,0 end
function LoGetIndicatedAirSpeed()return 51.444444444 end
function LoGetMagneticYaw()return -.1 end
function LoGetVerticalVelocity()return 5.08 end
function GetDevice(id)assert(id==0);return {get_argument_value=function(self,arg)if arg==500 then return .6 elseif arg==501 then return .5 end end}end
''')
                        vm.execute((tools/'RoundInstrumentsExport.lua').read_text(encoding='utf-8'))
                        vm.globals().LuaExportStart()
                        while not stop.is_set():
                            vm.execute('model=model+.02');vm.globals().LuaExportAfterNextFrame();stop.wait(.02)
                except Exception as e:
                    errors.append(repr(e))
            thread=threading.Thread(target=sender,daemon=True);thread.start()
            try:
                result=subprocess.run([str(BIN/('instrument-connector'+SUFFIX)),'run','--desktop',str(BIN/('desktop-cli'+SUFFIX)),
                    '--dcs',f'127.0.0.1:{port}','--sixpack','--duration','2','--profiles',str(profiles),
                    '--dcs-saved-games',str(saved),'--log-dir',str(root/'logs')],capture_output=True,text=True,timeout=12)
            finally:
                stop.set();thread.join(timeout=2)
            self.assertFalse(errors,errors)
            self.assertEqual(result.returncode,0,result.stdout+result.stderr)
            self.assertIn('"applied":true',result.stdout)
            self.assertIn('"aircraft":"Fixture Jet"',result.stdout)
            folder=next((root/'logs').iterdir())
            frames=[json.loads(line)['frame'].split() for f in folder.glob('events-*.jsonl')
                    for line in f.read_text().splitlines() if 'frame' in json.loads(line)]
            running=[f for f in frames if f[4]=='running'];self.assertGreater(len(running),10)
            for frame in running:
                fields={int(v.split(':')[0]):v.split(':')[3] for v in frame[5:-1]}
                self.assertEqual(float(fields[1]),6000.)
                self.assertEqual(float(fields[3]),29.)
                self.assertAlmostEqual(float(fields[6]),100.,places=3)
                self.assertNotIn(14,fields);self.assertNotIn(15,fields)
            self.assertEqual(frames[-1][4],'disconnected')

    def test_other_simulator_profile_is_rejected_before_opening_a_device(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'profile.json'
            path.write_text(json.dumps(self.profile('msfs2020')), encoding='utf-8')
            result = subprocess.run([str(BIN/('instrument-connector'+SUFFIX)), 'run',
                '--desktop', 'does-not-exist', '--dcs', '127.0.0.1:7790', '--sixpack',
                '--gauge-profile', str(path)], capture_output=True, text=True, timeout=5)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('Gauge profile simulator does not match', result.stderr)

    def test_status_reports_waiting_when_no_export_exists(self):
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as reserve:
            reserve.bind(('127.0.0.1', 0))
            port = reserve.getsockname()[1]
        with tempfile.TemporaryDirectory() as tmp:
            result = subprocess.run([str(BIN/('instrument-connector'+SUFFIX)), 'run',
                '--desktop', str(BIN/('desktop-cli'+SUFFIX)), '--dcs', f'127.0.0.1:{port}',
                '--sixpack', '--app-status', '--duration', '2', '--log-dir', tmp],
                capture_output=True, text=True, timeout=8)
            self.assertEqual(result.returncode, 0, result.stdout+result.stderr)
            statuses = [json.loads(line.removeprefix('STATUS '))
                        for line in result.stdout.splitlines() if line.startswith('STATUS ')]
            self.assertTrue(statuses, result.stdout)
            self.assertTrue(all(s['state'] == 'waiting_for_export' for s in statuses))
            self.assertTrue(all(s['writeback'] is False for s in statuses))


if __name__ == '__main__':
    unittest.main()
