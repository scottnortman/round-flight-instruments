"""Execute the real DCS exporter against Lua 5.1 API/socket doubles.

Optional development dependency: lupa (Lua 5.1 build). No simulator is required.
"""
from pathlib import Path
import tempfile
import unittest

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None

EXPORT = Path(__file__).resolve().parents[1] / 'integrations/dcs/RoundInstrumentsExport.lua'


@unittest.skipIf(LuaRuntime is None, 'Install lupa to execute the Lua 5.1 exporter tests')
class DcsExport(unittest.TestCase):
    def setUp(self):
        self.vm = LuaRuntime(unpack_returned_tuples=True)
        self.vm.execute('''
wall, model, ownship, permitted, name = 2000, 1, true, true, 'TF-51D'
messages, hooks, closed, reads = {}, {start=0, frame=0, stop=0}, 0, 0
package.preload.socket = function()
    return {gettime=function() return wall end, udp=function()
        return {settimeout=function(self, v) assert(v == 0) end,
            setpeername=function(self, host, port) assert(host=='127.0.0.1' and port==7790); return 1 end,
            send=function(self, msg) messages[#messages+1]=msg; return #msg end,
            close=function(self) closed=closed+1 end}
    end}
end
function LuaExportStart() hooks.start=hooks.start+1 end
function LuaExportAfterNextFrame()
    hooks.frame=hooks.frame+1
    if fail_previous then error('existing hook failed') end
end
function LuaExportStop() hooks.stop=hooks.stop+1 end
function LoGetModelTime() return model end
function LoIsOwnshipExportAllowed() return permitted end
function LoGetSelfData() if ownship then return {Name=name} end end
function LoGetADIPitchBankYaw() reads=reads+1; return 0.1, -0.2, 1 end
function LoGetIndicatedAirSpeed() return 51.444444444 end
function LoGetMagneticYaw() return -0.1 end
function LoGetVerticalVelocity() return 5.08 end
''')
        self.vm.execute(EXPORT.read_text(encoding='utf-8'))
        self.vm.globals().LuaExportStart()
        manifest = EXPORT.with_name("RoundInstrumentsProfiles.rfi").read_text(encoding="ascii")
        self.assertTrue(self.vm.globals().RoundInstrumentsExport.load_profiles(manifest))

    def frame(self, advance=True):
        self.vm.execute('wall=wall+0.02')
        if advance:
            self.vm.execute('model=model+0.02')
        self.vm.globals().LuaExportAfterNextFrame()
        messages = self.vm.globals().messages
        return messages[len(messages)].split()

    def test_real_script_emits_bounded_si_packet_and_chains_hooks_once(self):
        fields = self.frame()
        self.assertEqual(len(fields), 18)
        self.assertEqual(fields[0], 'RFI_DCS4')
        self.assertEqual(bytes.fromhex(fields[5]).decode(), 'TF-51D')
        self.assertEqual(fields[6], 'running')
        self.assertAlmostEqual(float(fields[8]), .1)
        self.assertAlmostEqual(float(fields[9]), -.2)
        self.assertAlmostEqual(float(fields[10]), 51.444444444)
        self.assertAlmostEqual(float(fields[12]), 5.08)
        self.assertEqual(self.vm.globals().hooks.start, 1)
        self.assertEqual(self.vm.globals().hooks.frame, 1)
        self.vm.execute(EXPORT.read_text(encoding='utf-8'))  # duplicate dofile is harmless
        self.frame()
        self.assertEqual(self.vm.globals().hooks.frame, 2)

    def test_f15c_exports_reference_pressure_msl_mach_slip_and_true_heading(self):
        self.vm.execute('''
name='F-15C'
function LoGetSelfData() if ownship then return {Name=name, Heading=0.75} end end
function LoGetAltitudeAboveSeaLevel() return 3048 end
function LoGetMachNumber() return 1.25 end
function LoGetSlipBallPosition() return -0.3 end
function LoGetBasicAtmospherePressure() return 735 end
''')
        fields = self.frame()
        self.assertEqual(fields[0], 'RFI_DCS4')
        self.assertEqual(len(fields), 18)
        self.assertEqual(bytes.fromhex(fields[5]).decode(), 'F-15C')
        self.assertEqual([float(v) for v in fields[13:]], [3048, 1.25, -.3, .75, 735])
        self.vm.execute('function LoGetBasicAtmospherePressure() return 760 end')
        self.assertEqual(float(self.frame()[-1]), 760.)
        paused = self.frame(advance=False)
        self.assertEqual(paused[6:], ['paused', fields[7]] + ['-']*10)

    def test_f15c_missing_apis_preserve_working_gauges_and_clear_extensions(self):
        self.vm.execute("name='F-15C'")
        fields = self.frame()
        self.assertEqual(fields[0], 'RFI_DCS4')
        self.assertEqual(fields[13:], ['-']*5)
        self.assertAlmostEqual(float(fields[10]), 51.444444444)

    def test_new_aircraft_and_cockpit_arguments_are_added_as_data_without_lua_changes(self):
        data='RFI_BINDINGS1\nP1 46697874757265204a6574 1234abcd 2 ias a:0:500\n'
        self.assertTrue(self.vm.globals().RoundInstrumentsExport.load_profiles(data))
        self.vm.execute("name='Fixture Jet'; function GetDevice(id) assert(id==0); return {get_argument_value=function(self,arg) assert(arg==500); return 0.6 end} end")
        fields=self.frame()
        self.assertEqual(fields[0], 'RFI_DCS4')
        self.assertEqual(fields[7], '1234abcd')
        self.assertEqual([float(v) for v in fields[8:]], [51.444444444,.6])
        for bad in [data.replace('ias','os.execute'), data.replace('a:0:500','a:256:500'),
                    data+data.splitlines()[1]+'\n', data.replace('1234abcd','abc')]:
            self.assertFalse(self.vm.globals().RoundInstrumentsExport.load_profiles(bad))

    def test_binding_file_reload_starts_a_fresh_epoch_and_invalid_data_clears_the_mapping(self):
        with tempfile.TemporaryDirectory() as tmp:
            scripts=Path(tmp)/'Scripts';scripts.mkdir()
            path=scripts/'RoundInstrumentsProfiles.rfi'
            path.write_text('RFI_BINDINGS1\nP1 462d313543 1234abcd 1 ias\n',encoding='ascii')
            self.vm.globals().profile_root=str(Path(tmp))+'/'
            self.vm.execute("lfs={writedir=function()return profile_root end}; name='F-15C'")
            first=self.frame();self.assertEqual(first[7],'1234abcd')
            path.write_text('RFI_BINDINGS1\nP1 462d313543 abcd1234 1 vsi\n',encoding='ascii')
            self.vm.execute('wall=wall+1.1')
            changed=self.frame();self.assertGreater(int(changed[1]),int(first[1]))
            self.assertEqual(changed[7],'abcd1234');self.assertEqual(float(changed[8]),5.08)
            path.write_text('invalid binding data',encoding='ascii');self.vm.execute('wall=wall+1.1')
            invalid=self.frame();self.assertEqual(invalid[0],'RFI_DCS1')
            self.assertGreater(int(invalid[1]),int(changed[1]))

    def test_pause_and_resume_never_publish_fresh_running_numbers_while_frozen(self):
        running = self.frame()
        paused = self.frame(advance=False)
        self.assertEqual(paused[6:], ['paused', running[7]] + ['-'] * 10)
        self.assertEqual(self.frame()[6], 'running')

    def test_restricted_or_missing_ownship_clears_values_without_sensor_calls(self):
        for setup in ['permitted=false', 'permitted=nil', 'ownship=false']:
            self.vm.execute('permitted=true; ownship=true; ' + setup)
            fields = self.frame()
            self.assertEqual(fields[6:], ['loading', '-', '-', '-', '-', '-'])
        self.assertEqual(self.vm.globals().reads, 0)

    def test_aircraft_and_model_restarts_change_epoch_and_reset_sequence(self):
        first = self.frame()
        self.vm.execute("name='P-51D'")
        changed = self.frame()
        self.assertGreater(int(changed[1]), int(first[1]))
        self.assertEqual(changed[2], '1')
        self.vm.execute('model=0')
        restarted = self.frame()
        self.assertGreater(int(restarted[1]), int(changed[1]))
        self.assertEqual(restarted[2], '1')

    def test_stop_invalidates_and_closes_socket_then_runs_existing_stop(self):
        running = self.frame()
        self.vm.globals().LuaExportStop()
        messages = self.vm.globals().messages
        self.assertEqual(messages[len(messages)].split()[6:], ['disconnected', running[7]] + ['-'] * 10)
        self.assertEqual(self.vm.globals().closed, 1)
        self.assertEqual(self.vm.globals().hooks.stop, 1)

    def test_rate_is_bounded_and_other_hook_errors_do_not_disable_export(self):
        self.vm.execute('fail_previous=true')
        self.frame()
        self.vm.globals().LuaExportAfterNextFrame()
        self.assertEqual(len(self.vm.globals().messages), 1)
        self.assertIn('previous frame', self.vm.globals().RoundInstrumentsExport.lastError)
        self.vm.execute('function LoGetADIPitchBankYaw() return 0/0, -0.2, 0 end')
        self.assertEqual(self.frame()[8], '-')

    def hornet(self):
        self.vm.execute('''
name='FA-18C_hornet'
panel_reads=0
panel_args={[220]=0.1, [219]=0.2, [218]=0.345, [223]=0.6, [222]=0.9, [221]=0.2, [207]=-0.25}
function GetDevice(id)
    assert(id==0) -- never acquire a cockpit actuator/device
    return {get_argument_value=function(self, argument)
        panel_reads=panel_reads+1
        return panel_args[argument]
    end}
end
''')

    def test_hornet_exports_raw_standby_drums_only_for_exact_aircraft(self):
        self.hornet()
        fields = self.frame()
        self.assertEqual(len(fields), 20)
        self.assertEqual(fields[0], 'RFI_DCS4')
        self.assertEqual(bytes.fromhex(fields[5]).decode(), 'FA-18C_hornet')
        self.assertEqual([float(v) for v in fields[13:]], [.1, .2, .345, .6, .9, .2, -.25])
        self.assertEqual(self.vm.globals().panel_reads, 7)
        self.vm.execute("name='FA-18E'")
        self.assertEqual(len(self.frame()), 18)
        self.assertEqual(self.vm.globals().panel_reads, 7)

    def test_f5_uses_cockpit_arguments_only_for_the_full_fidelity_identity(self):
        self.vm.execute('''
name='F-5E-3'
panel_args={[3]=-.35,[11]=.1,[520]=.7,[10]=.345,[56]=.3,[57]=0,[58]=.7,[59]=.2}
panel_reads=0
function LoGetSelfData() return {Name=name,Heading=.75} end
function GetDevice(id)
    assert(id==0)
    return {get_argument_value=function(self,arg) panel_reads=panel_reads+1;return panel_args[arg] end}
end
function LoGetAltitudeAboveSeaLevel() return 3048 end
function LoGetBasicAtmospherePressure() return 735 end
''')
        full = self.frame()
        self.assertEqual(full[0], 'RFI_DCS4')
        self.assertEqual(float(full[13]), -.35)
        self.assertEqual(full[15], '-')
        self.assertEqual([float(v) for v in full[17:]], [.1, .7, .345, .3, 0., .7, .2])
        self.vm.execute("name='F-5E-3_FC'; function LoGetSlipBallPosition() return -.3 end")
        fc = self.frame()
        self.assertNotEqual(full[7], fc[7])
        self.assertEqual(float(fc[13]), 3048.)
        self.assertEqual(float(fc[15]), -.3)
        self.assertEqual(float(fc[-1]), 735.)
        self.assertEqual(self.vm.globals().panel_reads, 8)

    def test_phantom_reads_the_pilot_ball_when_generic_slip_is_unavailable(self):
        self.vm.execute('''
name='F-4E-45MC'
ball=-.35
panel_reads=0
function LoGetSelfData() return {Name=name,Heading=.75} end
function GetDevice(id)
    assert(id==0)
    return {get_argument_value=function(self,arg)
        assert(arg==420)
        panel_reads=panel_reads+1
        return ball
    end}
end
''')
        fields = self.frame()
        self.assertEqual(bytes.fromhex(fields[5]).decode(), 'F-4E-45MC')
        self.assertEqual(float(fields[15]), -.35)
        self.assertEqual(float(fields[16]), .75)
        self.vm.execute("ball=0")
        self.assertEqual(float(self.frame()[15]), 0)
        self.assertEqual(self.frame(advance=False)[15], '-')
        self.vm.execute("name='F-15C'; function LoGetSlipBallPosition() return .2 end")
        self.assertEqual(float(self.frame()[15]), .2)
        self.assertEqual(self.vm.globals().panel_reads, 2)

    def test_hornet_pause_stop_and_missing_panel_clear_cockpit_values(self):
        self.hornet()
        self.frame()
        self.assertEqual(self.frame(advance=False)[8:], ['-'] * 12)
        self.assertEqual(self.vm.globals().panel_reads, 7)
        self.vm.execute('function GetDevice(id) error("panel unavailable") end')
        self.assertEqual(self.frame()[13:], ['-'] * 7)
        self.vm.globals().LuaExportStop()
        messages = self.vm.globals().messages
        self.assertEqual(messages[len(messages)].split()[8:], ['-'] * 12)

    def test_hornet_ownship_restrictions_do_not_read_the_panel(self):
        self.hornet()
        self.vm.execute('permitted=false')
        fields = self.frame()
        self.assertEqual(fields[6], 'loading')
        self.assertEqual(self.vm.globals().panel_reads, 0)


if __name__ == '__main__':
    unittest.main()
