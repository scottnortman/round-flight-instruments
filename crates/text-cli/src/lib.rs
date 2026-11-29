#![no_std]
#![forbid(unsafe_code)]

use core::fmt::{self, Write};
use instrument_core::{App, Command, DisplayCommand, Field, ImuCommand, Instrument};

pub const MAX_LINE: usize = instrument_core::simulator_link::multi::MAX_FRAME;
pub const LINE_TIMEOUT_MS: u64 = 30_000;
pub const MAX_RESPONSE: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Syntax,
    UnknownField,
    UnknownInstrument,
    Number,
    Range,
    TooLong,
    InvalidByte,
    Timeout,
    Checksum,
}
impl Error {
    pub fn name(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::UnknownField => "unknown_field",
            Self::UnknownInstrument => "unknown_instrument",
            Self::Number => "number",
            Self::Range => "range",
            Self::TooLong => "line_too_long",
            Self::InvalidByte => "invalid_byte",
            Self::Timeout => "line_timeout",
            Self::Checksum => "checksum",
        }
    }
}

pub fn parse(line: &str) -> Result<Command, Error> {
    if line.starts_with("G1 ") { return instrument_core::gauge_profile::decode(line).map(Command::GaugeProfile).ok_or(Error::Range); }
    if line.starts_with("T2 ") {
        return instrument_core::simulator_link::multi::Frame::decode(line)
            .map(Command::Telemetry2)
            .map_err(|e| match e {
                instrument_core::simulator_link::Error::Checksum => Error::Checksum,
                instrument_core::simulator_link::Error::Range => Error::Range,
                instrument_core::simulator_link::Error::TooLong => Error::TooLong,
                _ => Error::Syntax,
            });
    }
    if line.starts_with("T1 ") {
        return instrument_core::simulator_link::Frame::decode(line)
            .map(Command::Telemetry)
            .map_err(|e| match e {
                instrument_core::simulator_link::Error::Checksum => Error::Checksum,
                instrument_core::simulator_link::Error::Range => Error::Range,
                instrument_core::simulator_link::Error::TooLong => Error::TooLong,
                _ => Error::Syntax,
            });
    }
    if line.len() > MAX_LINE {
        return Err(Error::TooLong);
    }
    if !line
        .bytes()
        .all(|b| b.is_ascii_graphic() || b == b' ' || b == b'\t')
    {
        return Err(Error::InvalidByte);
    }
    let mut words = [""; 5];
    let mut count = 0;
    for word in line.split_ascii_whitespace() {
        if count == words.len() {
            return Err(Error::Syntax);
        }
        words[count] = word;
        count += 1;
    }
    let number = |s: &str| -> Result<f32, Error> {
        let v: f32 = s.parse().map_err(|_| Error::Number)?;
        if v.is_finite() {
            Ok(v)
        } else {
            Err(Error::Number)
        }
    };
    match &words[..count] {
        ["profile", "status"] => Ok(Command::GaugeProfile(instrument_core::gauge_profile::Command::Status)),
        ["source", "sim"] => Ok(Command::SourceDemo),
        ["source", "imu"] => Ok(Command::SourceImu),
        ["source", "status"] => Ok(Command::SourceStatus),
        ["device", "info"] | ["device", "uuid"] => Ok(Command::Device(instrument_core::device::Command::Info)),
        ["device", "uuid", "set", value] => Ok(Command::Device(instrument_core::device::Command::SetUuid(
            instrument_core::device::Uuid::parse(value).ok_or(Error::Range)?))),
        ["settings", "status"] => Ok(Command::Device(instrument_core::device::Command::SettingsStatus)),
        ["settings", "save"] => Ok(Command::Device(instrument_core::device::Command::Save)),
        ["protocol", "capabilities"] => Ok(Command::Capabilities),
        ["control", "enable", session] => Ok(Command::ControlEnable(
            session.parse().map_err(|_| Error::Range)?,
        )),
        ["control", "poll"] => Ok(Command::ControlPoll),
        ["control", "claim", session, id] => Ok(Command::ControlClaim(
            session.parse().map_err(|_| Error::Number)?,
            id.parse().map_err(|_| Error::Number)?,
        )),
        _ if line.starts_with("R1 ") => Ok(Command::ControlReply(
            instrument_core::simulator_link::control::Reply::decode(line)
                .map_err(|_| Error::Range)?,
        )),
        ["source", "external", provider, session] => Ok(Command::SourceExternal(
            instrument_core::simulator_link::Provider::parse(provider).ok_or(Error::Syntax)?,
            session.parse().map_err(|_| Error::Number)?,
        )),
        ["source", "external2", provider, session] => Ok(Command::SourceExternal2(
            instrument_core::simulator_link::Provider::parse(provider).ok_or(Error::Syntax)?,
            session.parse().map_err(|_| Error::Number)?,
        )),
        ["sim", "takeoff"] => Ok(Command::Takeoff(60)),
        ["sim", "takeoff", "stop"] => Ok(Command::TakeoffStop),
        ["sim", "takeoff", "status"] => Ok(Command::TakeoffStatus),
        ["sim", "takeoff", seconds] => {
            let seconds = seconds.parse::<u32>().map_err(|_| Error::Number)?;
            if !(5..=600).contains(&seconds) {
                return Err(Error::Range);
            }
            Ok(Command::Takeoff(seconds))
        }
        ["display", "sample"] => Ok(Command::Display(DisplayCommand::SampleStatus)),
        ["display", "hold"] | ["display", "hold", "status"] => Ok(Command::Display(DisplayCommand::HoldStatus)),
        ["display", "hold", value] => {
            let n=value.parse::<u32>().map_err(|_|Error::Range)?;
            if n>10 {return Err(Error::Range);}
            Ok(Command::Display(DisplayCommand::HoldMisses(n)))
        }
        ["memory", "status"] => Ok(Command::Display(DisplayCommand::MemoryStatus)),
        ["touch", "status"] => Ok(Command::Display(DisplayCommand::TouchStatus)),
        ["touch", "sound", "on"] => Ok(Command::Display(DisplayCommand::TouchSound(true))),
        ["touch", "sound", "off"] => Ok(Command::Display(DisplayCommand::TouchSound(false))),
        ["touch", "sound", "status"] => Ok(Command::Display(DisplayCommand::TouchSoundStatus)),
        ["touch", "cancel"] => Ok(Command::Display(DisplayCommand::TouchCancel)),
        ["touch", "menu", "hold", value] => {
            let ms = value.parse::<u32>().map_err(|_| Error::Range)?;
            if !(250..=5000).contains(&ms) {
                return Err(Error::Range);
            }
            Ok(Command::Display(DisplayCommand::MenuHold(ms)))
        }
        ["touch", "hold", value] => {
            let ms = value.parse::<u32>().map_err(|_| Error::Range)?;
            if !(250..=5000).contains(&ms) {
                return Err(Error::Range);
            }
            Ok(Command::Display(DisplayCommand::TouchHold(ms)))
        }
        ["sim", "heading"] => Ok(Command::HeadingDemo(60)),
        ["sim", "heading", "stop"] => Ok(Command::HeadingDemoStop),
        ["sim", "heading", "status"] => Ok(Command::HeadingDemoStatus),
        ["sim", "heading", seconds] => {
            let seconds=seconds.parse::<u32>().map_err(|_|Error::Number)?;
            if !(5..=600).contains(&seconds){return Err(Error::Range);}
            Ok(Command::HeadingDemo(seconds))
        }
        ["sim", "vsi"] => Ok(Command::VsiDemo(60)),
        ["sim", "vsi", "stop"] => Ok(Command::VsiDemoStop),
        ["sim", "vsi", "status"] => Ok(Command::VsiDemoStatus),
        ["sim", "vsi", seconds] => {
            let seconds=seconds.parse::<u32>().map_err(|_|Error::Number)?;
            if !(5..=600).contains(&seconds){return Err(Error::Range);}
            Ok(Command::VsiDemo(seconds))
        }
        ["sim", "airspeed"] => Ok(Command::AirspeedDemo(60)),
        ["sim", "airspeed", "stop"] => Ok(Command::AirspeedDemoStop),
        ["sim", "airspeed", "status"] => Ok(Command::AirspeedDemoStatus),
        ["sim", "airspeed", seconds] => {
            let seconds=seconds.parse::<u32>().map_err(|_|Error::Number)?;
            if !(5..=600).contains(&seconds) {return Err(Error::Range);}
            Ok(Command::AirspeedDemo(seconds))
        }
        ["sim", "turn"] => Ok(Command::TurnDemo(60)),
        ["sim", "turn", "stop"] => Ok(Command::TurnDemoStop),
        ["sim", "turn", "status"] => Ok(Command::TurnDemoStatus),
        ["sim", "turn", seconds] => {
            let seconds = seconds.parse::<u32>().map_err(|_| Error::Number)?;
            if !(5..=600).contains(&seconds) {
                return Err(Error::Range);
            }
            Ok(Command::TurnDemo(seconds))
        }
        ["sim", "attitude"] => Ok(Command::AttitudeDemo(60)),
        ["sim", "attitude", "stop"] => Ok(Command::AttitudeDemoStop),
        ["sim", "attitude", "status"] => Ok(Command::AttitudeDemoStatus),
        ["sim", "attitude", seconds] => {
            let seconds = seconds.parse::<u32>().map_err(|_| Error::Number)?;
            if !(5..=600).contains(&seconds) {
                return Err(Error::Range);
            }
            Ok(Command::AttitudeDemo(seconds))
        }
        ["display", "stats"] => Ok(Command::Display(DisplayCommand::Stats)),
        ["display", "stats", "reset"] => Ok(Command::Display(DisplayCommand::StatsReset)),
        ["display", "stats", "stop"] => Ok(Command::Display(DisplayCommand::StatsStop)),
        ["echo", "on"] => Ok(Command::Echo(Some(true))),
        ["echo", "off"] => Ok(Command::Echo(Some(false))),
        ["echo", "status"] => Ok(Command::Echo(None)),
        ["display", "status"] => Ok(Command::Display(DisplayCommand::Status)),
        ["display", "clock", "12"] => Ok(Command::Display(DisplayCommand::PixelClock(12_000_000))),
        ["display", "clock", "18"] => Ok(Command::Display(DisplayCommand::PixelClock(18_000_000))),
        ["display", "calibration"] => Ok(Command::Display(DisplayCommand::Calibration)),
        ["display", "on"] => Ok(Command::Display(DisplayCommand::On)),
        ["display", "off"] => Ok(Command::Display(DisplayCommand::Off)),
        ["display", "pattern"] => Ok(Command::Display(DisplayCommand::Pattern)),
        ["display", "gauge"] => Ok(Command::Display(DisplayCommand::Gauge)),
        ["display", "stall"] => Ok(Command::Display(DisplayCommand::Stall)),
        ["display", "transfer-stall"] => Ok(Command::Display(DisplayCommand::TransferStall)),
        ["display", "recover"] => Ok(Command::Display(DisplayCommand::Recover)),
        ["imu", "calibration", "level"] => Ok(Command::Imu(ImuCommand::CalibrateLevel)),
        ["imu", "calibration", "full"] => Ok(Command::Imu(ImuCommand::CalibrateFull)),
        ["imu", "calibration", "status"] => Ok(Command::Imu(ImuCommand::CalibrationStatus)),
        ["imu", "calibration", "reset"] => Ok(Command::Imu(ImuCommand::CalibrationReset)),
        ["imu", "calibration", action @ ("save" | "cancel"), job] => {
            let job=job.parse::<u32>().map_err(|_| Error::Number)?;
            if job==0 {return Err(Error::Range);}
            Ok(Command::Imu(if *action=="save" {ImuCommand::CalibrationSave(job)}else{ImuCommand::CalibrationCancel(job)}))
        }
        ["imu", "on"] => Ok(Command::Imu(ImuCommand::On)),
        ["imu", "estimator"] => Ok(Command::Imu(ImuCommand::Estimator)),
        ["imu", "audit"] => Ok(Command::Imu(ImuCommand::Audit)),
        ["imu", "selftest"] => Ok(Command::Imu(ImuCommand::SelfTest)),
        ["imu", "off"] => Ok(Command::Imu(ImuCommand::Off)),
        ["imu", "status"] => Ok(Command::Imu(ImuCommand::Status)),
        ["imu", "read"] => Ok(Command::Imu(ImuCommand::Read)),
        ["help"] => Ok(Command::Help),
        ["status"] => Ok(Command::Status),
        ["demo", "on"] => Ok(Command::Demo(Some(true))),
        ["demo", "off"] => Ok(Command::Demo(Some(false))),
        ["demo", "status"] => Ok(Command::Demo(None)),
        ["instrument", "list"] => Ok(Command::Instruments),
        ["instrument", name] => Ok(Command::Select(
            Instrument::parse(name).ok_or(Error::UnknownInstrument)?,
        )),
        ["sim", "pause"] => Ok(Command::Pause),
        ["sim", "resume"] => Ok(Command::Resume),
        ["sim", "preset", "level"] => Ok(Command::LevelPreset),
        ["sim", "clear", name] => Ok(Command::Clear(
            Field::parse(name).ok_or(Error::UnknownField)?,
        )),
        ["sim", "set", name, value] => {
            let f = Field::parse(name).ok_or(Error::UnknownField)?;
            let v = number(value)?;
            if !f.accepts(v) {
                return Err(Error::Range);
            }
            Ok(Command::Set(f, v))
        }
        ["fault", name, flag] if *flag == "on" || *flag == "off" => Ok(Command::Fault(
            Field::parse(name).ok_or(Error::UnknownField)?,
            *flag == "on",
        )),
        ["baro", value] => {
            let v = number(value)?;
            if !(28.1..=31.0).contains(&v) {
                return Err(Error::Range);
            }
            Ok(Command::Baro(v))
        }
        _ => Err(Error::Syntax),
    }
}

/// Incremental, bounded ASCII framing. Errors discard the ENTIRE line.
pub struct Framer {
    bytes: [u8; MAX_LINE],
    len: usize,
    started: Option<u64>,
    error: Option<Error>,
    after_cr: bool,
}
impl Default for Framer {
    fn default() -> Self {
        Self::new()
    }
}
impl Framer {
    pub const fn new() -> Self {
        Self {
            bytes: [0; MAX_LINE],
            len: 0,
            started: None,
            error: None,
            after_cr: false,
        }
    }
    pub fn push(&mut self, b: u8, now: u64) -> Option<Result<Command, Error>> {
        if self.after_cr && b == b'\n' {
            self.after_cr = false;
            return None;
        }
        self.after_cr = false;
        if self.started.is_some_and(|start| {
            now.checked_sub(start)
                .is_none_or(|age| age >= LINE_TIMEOUT_MS)
        }) {
            self.error.get_or_insert(Error::Timeout);
        }
        if b == b'\r' || b == b'\n' {
            self.after_cr = b == b'\r';
            let result = if let Some(e) = self.error {
                Some(Err(e))
            } else if self.len == 0
                || self.bytes[..self.len]
                    .iter()
                    .all(|b| *b == b' ' || *b == b'\t')
            {
                None
            } else {
                Some(
                    core::str::from_utf8(&self.bytes[..self.len])
                        .map_err(|_| Error::InvalidByte)
                        .and_then(parse),
                )
            };
            self.len = 0;
            self.started = None;
            self.error = None;
            return result;
        }
        self.started.get_or_insert(now);
        if !(b.is_ascii_graphic() || b == b' ' || b == b'\t') {
            self.error.get_or_insert(Error::InvalidByte);
        }
        if self.len == MAX_LINE {
            self.error.get_or_insert(Error::TooLong);
        } else {
            self.bytes[self.len] = b;
            self.len += 1;
        }
        None
    }
}

pub struct Response {
    bytes: [u8; MAX_RESPONSE],
    len: usize,
}
impl Default for Response {
    fn default() -> Self {
        Self::new()
    }
}
impl Response {
    pub const fn new() -> Self {
        Self {
            bytes: [0; MAX_RESPONSE],
            len: 0,
        }
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(self.as_bytes()).unwrap_or("ERR internal\n")
    }
}
impl Write for Response {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.len + s.len() > self.bytes.len() {
            return Err(fmt::Error);
        }
        self.bytes[self.len..self.len + s.len()].copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}
pub fn error_response(error: Error) -> Response {
    let mut r = Response::new();
    let _ = writeln!(r, "ERR {}", error.name());
    r
}
pub fn reply(args: fmt::Arguments<'_>) -> Response {
    let mut r = Response::new();
    if r.write_fmt(args).and_then(|_| r.write_char('\n')).is_err() {
        let mut fallback = Response::new();
        let _ = fallback.write_str("ERR internal_response_overflow\n");
        return fallback;
    }
    r
}
pub fn ready() -> Response {
    let mut r = Response::new();
    let _ = writeln!(
        r,
        "READY protocol=1 source=sim display=off commands=help,status"
    );
    r
}

pub fn execute(app: &mut App, request: Result<Command, Error>, now: u64) -> Response {
    execute_with_display(app, request, now, "off")
}
/// Display state is supplied by the platform; "managed" means consult display status.
pub fn execute_with_display(
    app: &mut App,
    request: Result<Command, Error>,
    now: u64,
    display: &str,
) -> Response {
    let cmd = match request {
        Ok(c) => c,
        Err(e) => return error_response(e),
    };
    if matches!(cmd, Command::Echo(_)) {
        return reply(format_args!("ERR echo_requires_console"));
    }
    if matches!(cmd, Command::Imu(_)) {
        return reply(format_args!("ERR imu_unsupported_target"));
    }
    if matches!(cmd, Command::Display(_)) {
        return reply(format_args!("ERR display_unsupported_target"));
    }
    if matches!(cmd, Command::Device(_)) {
        return reply(format_args!("ERR device_unsupported_target"));
    }
    if let Err(error) = app.apply(cmd) {
        if error == instrument_core::ApplyError::Unsupported {
            return reply(format_args!("ERR unsupported source_or_target"));
        }
        return if error == instrument_core::ApplyError::NotReady {
            reply(format_args!("ERR not_ready timing_or_altitude_fault=true"))
        } else {
            error_response(Error::Range)
        };
    }
    let mut r = Response::new();
    let result = match cmd {
        Command::Demo(_) => writeln!(r,"OK demo active={} screen={} input={} live_source={} writeback=false",app.demo_active(),app.selected().name(),app.demo_frame().map_or("none",|f|if f.using_imu {"imu"} else {"automatic"}),app.source_name()),
        Command::GaugeProfile(_) => {
            if let Some(p)=app.gauge_profile() {writeln!(r,"OK gauge_profile id={} revision={} session={} airspeed_max={} linear={} limits={} vsi_max={}",p.id,p.revision,app.external().map_or(0,|e|e.session),p.airspeed_max,p.linear,p.limits.is_some(),p.vsi_max)}
            else {writeln!(r,"OK gauge_profile id=none")}
        },
        Command::Capabilities => writeln!(r,"OK capabilities protocols=T1,T2 max_line=512 gauges=altimeter,attitude,turn,airspeed,heading,vsi,consolidated,debug controls=barometer active_only=true control_claim=true gauge_config=G1 jet_data=J1 atmosphere_data=A1"),
        Command::SourceImu | Command::SourceStatus if app.imu_bench() => {
            let p=app.reading(Field::PitchDeg,now); let roll=app.reading(Field::RollDeg,now);
            let held=app.imu_last_good();
            let holding=held.is_some() && (p.quality != instrument_core::Quality::Valid || roll.quality != instrument_core::Quality::Valid);
            writeln!(r,"OK source=imu_bench state=bench_only pitch_deg={:?} roll_deg={:?} quality={} age_ms={:?} holding={} held_pitch_roll_deg={:?} held_age_ms={:?} calibration=unverified timebase=receipt writeback=false",p.value,roll.value,p.quality.name(),p.age_ms,holding,held.map(|h|h.pitch_roll_deg),held.map(|h|h.age_ms))
        }
        Command::SourceImu => unreachable!(),
        Command::SourceDemo | Command::SourceExternal(..) | Command::SourceExternal2(..) | Command::SourceStatus=> {
            let e=app.external();let altitude=app.altimeter_reading(now);let baro=app.external_baro(now);
            writeln!(r,"OK source={} session={} sequence={} state={} age_ms={:?} indicated_ft={:?} altitude_quality={} baro_inhg={:?} baro_quality={} writeback={} now_ms={}",app.source_name(),e.map_or(0,|e|e.session),e.map_or(0,|e|e.sequence()),e.map_or("demo",|e|e.state().name()),e.and_then(|e|e.age(now)),if e.is_some(){altitude.value}else{None},altitude.quality.name(),baro.and_then(|b|b.value),baro.map_or("local",|b|b.quality.name()),app.control_enabled(),now)
        }
        Command::ControlEnable(_) => writeln!(r,"OK control enabled=true"),
        Command::ControlClaim(session,id) => writeln!(r,"OK control claimed session={session} id={id}"),
        Command::ControlReply(_) => writeln!(r,"OK control result"),
        Command::ControlPoll => {
            if let Some(request)=app.control_request() {
                match request.encode() { Ok(line) => writeln!(r,"OK control {}",line.as_str()), Err(_) => writeln!(r,"ERR control encoding") }
            } else { writeln!(r,"OK control none status={}",app.control_status().map_or("idle",|s|s.name())) }
        }
        Command::Telemetry(f)=>writeln!(r,"OK telemetry session={} seq={} now_ms={} control={}",f.session,f.sequence,now,app.control_request().map_or(0,|r|r.id)),
        Command::Telemetry2(f)=>writeln!(r,"OK telemetry session={} seq={} now_ms={} control={} instrument={}",f.session,f.sequence,now,app.control_request().map_or(0,|r|r.id),app.selected().name()),
        Command::Takeoff(_) | Command::TakeoffStop | Command::TakeoffStatus => {
            let sweep = app.takeoff();
            writeln!(r, "OK takeoff state={} elapsed_ms={} total_ms={} climb_ms={} from_ft=0 to_ft=10000 ground_hold_ms=1000 source=sim render_stats=display_stats", sweep.state.name(), sweep.elapsed_ms, sweep.total_ms(), sweep.climb_ms)
        }
        Command::Echo(_) | Command::Imu(_) | Command::Display(_) | Command::Device(_) => unreachable!(),
        Command::Help => writeln!(r, "OK help commands: demo on|off|status; source sim|imu|status|external PROVIDER SESSION; touch status|cancel|hold MS; touch menu hold MS; touch sound on|off|status; status; sim takeoff [SECONDS|stop|status]; sim heading|vsi|airspeed|turn|attitude [SECONDS|stop|status]; device info|uuid set UUID; settings status|save; display stats [reset|stop]; display hold [0..10|status]; echo on|off|status; memory status; display status|on|off|pattern|gauge|stall|transfer-stall|recover; imu on|off|status|read|selftest|audit|estimator; imu calibration level|full|reset|status|save JOB|cancel JOB; instrument list|altimeter|attitude|airspeed|heading|turn|vsi|consolidated|debug; sim preset level; sim set FIELD VALUE; sim clear FIELD; sim pause|resume; fault FIELD on|off; baro INHG. fields: pressure_altitude_ft,pitch_deg,roll_deg,heading_deg,ias_kt,turn_dps,ball,vsi_fpm. Local sim requires source sim."),
        Command::HeadingDemo(_)|Command::HeadingDemoStop|Command::HeadingDemoStatus=>{
            let d=app.heading_demo();writeln!(r,"OK heading_demo state={} elapsed_ms={} duration_ms={} source=sim",d.state.name(),d.elapsed_ms,d.duration_ms)
        }
        Command::VsiDemo(_)|Command::VsiDemoStop|Command::VsiDemoStatus=>{
            let d=app.vsi_demo();writeln!(r,"OK vsi_demo state={} elapsed_ms={} duration_ms={} source=sim",d.state.name(),d.elapsed_ms,d.duration_ms)
        }
        Command::AirspeedDemo(_) | Command::AirspeedDemoStop | Command::AirspeedDemoStatus => {
            let d=app.airspeed_demo();
            writeln!(r,"OK airspeed_demo state={} elapsed_ms={} duration_ms={} source=sim",d.state.name(),d.elapsed_ms,d.duration_ms)
        }
        Command::TurnDemo(_) | Command::TurnDemoStop | Command::TurnDemoStatus => {
            let d = app.turn_demo();
            writeln!(r,"OK turn_demo state={} elapsed_ms={} duration_ms={} source=sim",d.state.name(),d.elapsed_ms,d.duration_ms)
        }
        Command::AttitudeDemo(_) | Command::AttitudeDemoStop | Command::AttitudeDemoStatus => {
            let d=app.attitude_demo();
            writeln!(r,"OK attitude_demo state={} elapsed_ms={} duration_ms={} source=sim",d.state.name(),d.elapsed_ms,d.duration_ms)
        }
        Command::Instruments => writeln!(r, "OK instruments altimeter attitude airspeed heading turn vsi consolidated renderers=altimeter,attitude,turn,airspeed,heading,vsi,consolidated"),
        Command::Status => status(&mut r, app, now,display),
        Command::Set(f, _) => writeln!(r, "OK sim field={} applies=next_sample", f.name()),
        Command::Clear(f) => writeln!(r, "OK sim field={} cleared=true", f.name()),
        Command::Fault(f, active) => writeln!(r, "OK fault field={} active={}", f.name(), active),
        Command::Select(i) => writeln!(r, "OK instrument={} display={}", i.name(),display),
        Command::Pause => writeln!(r, "OK sim=paused"), Command::Resume => writeln!(r, "OK sim=running"),
        Command::LevelPreset => writeln!(r, "OK preset=level applies=next_sample faults=unchanged"),
        Command::Baro(_) if app.external().is_some() => writeln!(r,"OK baro pending=true"),
        Command::Baro(v) => writeln!(r, "OK baro_inhg={:.2} pressure_altitude=unchanged", v),
    };
    if result.is_err() {
        let mut failure = Response::new();
        let _ = writeln!(failure, "ERR internal_response_overflow");
        failure
    } else {
        r
    }
}
fn status(r: &mut Response, app: &App, now: u64, display: &str) -> fmt::Result {
    write!(r, "OK status protocol=1 source={} display={} instrument={} sim={} baro_inhg={:.2} timing_fault={} max_gap_ms={} ticks={}", app.source_name(),display,app.selected().name(), if app.running() {"running"} else {"paused"}, app.baro_inhg(), app.timing_fault(), app.max_update_gap_ms(), app.tick_count())?;
    for f in Field::ALL {
        let sample = app.reading(f, now);
        write!(r, " {}=", f.name())?;
        if let Some(v) = sample.value {
            write!(r, "{:.3}", v)?;
        } else {
            r.write_str("-")?;
        }
        write!(r, ":{}:", sample.quality.name())?;
        if let Some(age) = sample.age_ms {
            write!(r, "{}ms", age)?;
        } else {
            r.write_str("none")?;
        }
    }
    r.write_char('\n')
}

#[cfg(test)]
mod tests {
    #[test]
    fn screen_demo_commands_are_strict_and_status_does_not_restart_the_sequence() {
        assert_eq!(parse("demo on"),Ok(Command::Demo(Some(true))));
        assert_eq!(parse("demo off"),Ok(Command::Demo(Some(false))));
        assert_eq!(parse("demo status"),Ok(Command::Demo(None)));
        for bad in ["demo","demo 1","demo toggle","demo on extra"] {assert!(parse(bad).is_err());}
        let mut app=App::new();app.tick(0);
        assert!(execute(&mut app,parse("demo on"),0).as_str().contains("active=true"));
        assert!(execute(&mut app,parse("demo status"),0).as_str().contains("input=automatic"));
        assert!(execute(&mut app,parse("demo off"),0).as_str().contains("active=false"));
    }
    #[test]
    fn consolidated_is_selectable_and_advertised_with_existing_streams() {
        assert_eq!(parse("instrument consolidated"),Ok(Command::Select(Instrument::Consolidated)));
        let mut app=App::new();
        let response=execute(&mut app,parse("instrument consolidated"),0);
        assert!(response.as_str().starts_with("OK"));
        assert_eq!(app.selected(),Instrument::Consolidated);
        assert!(execute(&mut app,parse("instrument list"),0).as_str().contains("consolidated"));
        assert!(execute(&mut app,parse("protocol capabilities"),0).as_str().contains("vsi,consolidated"));
    }
    #[test]
    fn device_settings_commands_are_strict_and_do_not_fabricate_desktop_identity() {
        use instrument_core::device::{Command as Device, Uuid};
        assert_eq!(parse("device info"),Ok(Command::Device(Device::Info)));
        assert_eq!(parse("settings save"),Ok(Command::Device(Device::Save)));
        assert_eq!(parse("settings status"),Ok(Command::Device(Device::SettingsStatus)));
        let id=Uuid::parse("11223344-5566-4788-9aab-ccddeeff0011").unwrap();
        assert_eq!(parse("device uuid set 11223344-5566-4788-9aab-ccddeeff0011"),Ok(Command::Device(Device::SetUuid(id))));
        for bad in ["device uuid set nil","device uuid set 00000000-0000-0000-0000-000000000000",
            "device uuid set 11223344-5566-4788-9aab-ccddeeff0011 extra","settings reset"] {assert!(parse(bad).is_err());}
        let mut app=App::new();
        assert_eq!(execute(&mut app,parse("device info"),0).as_str(),"ERR device_unsupported_target\n");
    }
    extern crate std;
    #[test]
    fn bounded_display_hold_has_strict_limits_and_is_hardware_specific() {
        for n in 0..=10 {
            assert_eq!(parse(&std::format!("display hold {n}")),Ok(Command::Display(DisplayCommand::HoldMisses(n))));
        }
        for invalid in ["display hold 11","display hold -1","display hold NaN","display hold 3 extra"] {assert!(parse(invalid).is_err());}
        assert_eq!(parse("display hold"),Ok(Command::Display(DisplayCommand::HoldStatus)));
        assert_eq!(parse("display hold status"),Ok(Command::Display(DisplayCommand::HoldStatus)));
        let mut app=App::new();
        assert_eq!(execute(&mut app,parse("display hold 3"),0).as_str(),"ERR display_unsupported_target\n");
        let help=execute(&mut app,Ok(Command::Help),0);
        assert!(help.as_str().starts_with("OK help")&&help.as_str().contains("display hold [0..10|status]"));
        assert!(help.as_str().ends_with("source sim.\n"));
        assert!(help.as_str().contains("imu calibration level|full|reset|status|save JOB|cancel JOB"));
    }
    #[test]
    fn heading_and_vsi_demos_are_strict_bounded_and_report_state() {
        for (name,start,stop,status) in [("heading",Command::HeadingDemo(60),Command::HeadingDemoStop,Command::HeadingDemoStatus),("vsi",Command::VsiDemo(60),Command::VsiDemoStop,Command::VsiDemoStatus)] {
            assert_eq!(parse(&std::format!("sim {name}")),Ok(start));
            assert_eq!(parse(&std::format!("sim {name} stop")),Ok(stop));
            assert_eq!(parse(&std::format!("sim {name} status")),Ok(status));
            for suffix in ["4","601","NaN","-1","60 extra"] {assert!(parse(&std::format!("sim {name} {suffix}")).is_err());}
            let mut app=App::new();app.tick(0);
            assert!(execute(&mut app,Ok(start),0).as_str().starts_with("OK "));
            assert!(execute(&mut app,Ok(status),0).as_str().contains("running"));
        }
    }
    #[test]
    fn airspeed_demo_cli_has_bounded_duration_and_explicit_state() {
        assert_eq!(parse("sim airspeed"),Ok(Command::AirspeedDemo(60)));
        assert_eq!(parse("sim airspeed 5"),Ok(Command::AirspeedDemo(5)));
        assert_eq!(parse("sim airspeed stop"),Ok(Command::AirspeedDemoStop));
        assert_eq!(parse("sim airspeed status"),Ok(Command::AirspeedDemoStatus));
        for command in ["sim airspeed 0","sim airspeed 601","sim airspeed -5","sim airspeed NaN","sim airspeed 5.5","sim airspeed 5 extra"] {assert!(parse(command).is_err());}
    }
    #[test]
    fn memory_diagnostics_are_query_only_and_hardware_specific() {
        use super::*;
        assert_eq!(parse("memory status"), Ok(Command::Display(DisplayCommand::MemoryStatus)));
        for line in ["memory", "memory reset", "memory status extra"] { assert!(parse(line).is_err()); }
        let mut app = App::new();
        assert_eq!(execute(&mut app, parse("memory status"), 0).as_str(), "ERR display_unsupported_target\n");
        let help = execute(&mut app, parse("help"), 0);
        assert!(help.as_str().contains("memory status"));
        assert!(help.as_str().ends_with('\n'));
    }
    #[test]
    fn turn_demo_cli_has_strict_duration_and_explicit_state() {
        use super::*;
        assert_eq!(parse("sim turn"), Ok(Command::TurnDemo(60)));
        assert_eq!(parse("sim turn 5"), Ok(Command::TurnDemo(5)));
        assert_eq!(parse("sim turn stop"), Ok(Command::TurnDemoStop));
        assert_eq!(parse("sim turn status"), Ok(Command::TurnDemoStatus));
        for command in [
            "sim turn 0",
            "sim turn 4",
            "sim turn 601",
            "sim turn NaN",
            "sim turn 5 extra",
        ] {
            assert!(parse(command).is_err());
        }
    }
    #[test]
    fn calibration_commands_are_explicit_strict_and_desktop_cannot_calibrate() {
        for (line,expected) in [("imu calibration level",ImuCommand::CalibrateLevel),("imu calibration full",ImuCommand::CalibrateFull),
            ("imu calibration reset",ImuCommand::CalibrationReset),("imu calibration status",ImuCommand::CalibrationStatus),
            ("imu calibration save 12",ImuCommand::CalibrationSave(12)),("imu calibration cancel 12",ImuCommand::CalibrationCancel(12))] {
            assert_eq!(parse(line),Ok(Command::Imu(expected)));
        }
        for line in ["imu calibration save 0","imu calibration save -1","imu calibration save","imu calibration level extra","imu calibration cancel 4294967296"] {
            assert!(parse(line).is_err());
        }
    }
    #[test]
    fn menu_hold_is_independent_and_bounded() {
        assert_eq!(
            parse("touch menu hold 3000"),
            Ok(Command::Display(DisplayCommand::MenuHold(3000)))
        );
        for s in [
            "touch menu hold 0",
            "touch menu hold 249",
            "touch menu hold 5001",
            "touch menu hold NaN",
            "touch menu hold 3000 extra",
        ] {
            assert!(parse(s).is_err(), "{s}");
        }
    }
    #[test]
    fn attitude_demo_cli_is_strict_and_reports_bounded_state() {
        assert_eq!(parse("sim attitude"), Ok(Command::AttitudeDemo(60)));
        assert_eq!(parse("sim attitude 5"), Ok(Command::AttitudeDemo(5)));
        assert_eq!(parse("sim attitude 600"), Ok(Command::AttitudeDemo(600)));
        assert_eq!(parse("sim attitude stop"), Ok(Command::AttitudeDemoStop));
        assert_eq!(
            parse("sim attitude status"),
            Ok(Command::AttitudeDemoStatus)
        );
        for input in [
            "sim attitude 4",
            "sim attitude 601",
            "sim attitude -1",
            "sim attitude NaN",
            "sim attitude 1.5",
            "sim attitude 5 extra",
        ] {
            assert!(parse(input).is_err());
        }
        let mut app = App::new();
        app.tick(0);
        let result = execute_with_display(&mut app, parse("sim attitude 5"), 0, "off");
        assert!(result
            .as_str()
            .contains("state=running elapsed_ms=0 duration_ms=5000 source=sim"));
    }
    #[test]
    fn touch_controls_are_bounded_and_desktop_cannot_fabricate_touch() {
        assert_eq!(
            parse("touch sound on"),
            Ok(Command::Display(DisplayCommand::TouchSound(true)))
        );
        assert_eq!(
            parse("touch sound off"),
            Ok(Command::Display(DisplayCommand::TouchSound(false)))
        );
        assert_eq!(
            parse("touch sound status"),
            Ok(Command::Display(DisplayCommand::TouchSoundStatus))
        );
        assert!(parse("touch sound on extra").is_err());
        assert!(parse("touch sound loud").is_err());
        use super::*;
        assert_eq!(
            parse("touch status"),
            Ok(Command::Display(DisplayCommand::TouchStatus))
        );
        assert_eq!(
            parse("touch cancel"),
            Ok(Command::Display(DisplayCommand::TouchCancel))
        );
        assert_eq!(
            parse("touch hold 2000"),
            Ok(Command::Display(DisplayCommand::TouchHold(2000)))
        );
        for line in [
            "touch hold 249",
            "touch hold 5001",
            "touch hold NaN",
            "touch hold -1",
            "touch hold 2000 extra",
            "touch press 338 235",
        ] {
            assert!(parse(line).is_err());
        }
        let mut app = App::new();
        assert_eq!(
            execute(&mut app, parse("touch status"), 0).as_str(),
            "ERR display_unsupported_target\n"
        );
        assert_eq!(app.baro_inhg(), 29.92);
    }
    use super::*;
    #[test]
    fn takeoff_duration_and_status_are_bounded_and_explicit() {
        assert_eq!(parse("sim takeoff"), Ok(Command::Takeoff(60)));
        assert_eq!(parse("sim takeoff 5"), Ok(Command::Takeoff(5)));
        assert_eq!(parse("sim takeoff 600"), Ok(Command::Takeoff(600)));
        assert_eq!(parse("sim takeoff stop"), Ok(Command::TakeoffStop));
        for input in [
            "sim takeoff 0",
            "sim takeoff 601",
            "sim takeoff NaN",
            "sim takeoff 5.5",
            "sim takeoff -5",
            "sim takeoff 5 extra",
        ] {
            assert!(parse(input).is_err(), "{input}");
        }
        let mut app = App::new();
        app.tick(0);
        assert!(execute(&mut app, parse("sim takeoff 5"), 0)
            .as_str()
            .contains("total_ms=6000"));
        assert!(execute(&mut app, parse("sim takeoff stop"), 0)
            .as_str()
            .contains("state=stopped"));
        app.apply(Command::Fault(Field::PressureAltitudeFt, true))
            .unwrap();
        assert!(execute(&mut app, parse("sim takeoff"), 0)
            .as_str()
            .starts_with("ERR not_ready"));
        assert!(execute(&mut app, parse("help"), 0)
            .as_str()
            .contains("sim takeoff"));
    }
    #[test]
    fn strict_parsing_rejects_ambiguous_or_nonfinite_commands() {
        for line in [
            "sim set ias_kt NaN",
            "sim set ias_kt inf",
            "sim set pitch_deg 1 extra",
            "baro 29.92 extra",
            "status;sim pause",
            "sim set heading_deg 360",
            "sim set ias_kt -1",
            "baro 31.01",
            "fault pitch_deg yes",
            "sim set pitch 2",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
        assert_eq!(
            parse("sim set ias_kt 0"),
            Ok(Command::Set(Field::IasKt, 0.0))
        );
    }
    #[test]
    fn framing_handles_crlf_and_discards_overflow_until_delimiter() {
        let mut f = Framer::new();
        for b in b"status" {
            assert!(f.push(*b, 0).is_none());
        }
        assert_eq!(f.push(b'\r', 0), Some(Ok(Command::Status)));
        assert!(f.push(b'\n', 0).is_none());
        for _ in 0..=MAX_LINE {
            f.push(b' ', 0);
        }
        for b in b"sim pause" {
            f.push(*b, 0);
        }
        assert_eq!(f.push(b'\n', 0), Some(Err(Error::TooLong)));
        for b in b"status" {
            f.push(*b, 1);
        }
        assert_eq!(f.push(b'\n', 1), Some(Ok(Command::Status)));
    }
    #[test]
    fn invalid_bytes_and_partial_line_timeout_cannot_execute_suffix() {
        let mut f = Framer::new();
        f.push(0xff, 0);
        for b in b"sim pause" {
            f.push(*b, 1);
        }
        assert_eq!(f.push(b'\n', 1), Some(Err(Error::InvalidByte)));
        for b in b"sim " {
            f.push(*b, 10);
        }
        for b in b"pause" {
            f.push(*b, 10 + LINE_TIMEOUT_MS);
        }
        assert_eq!(
            f.push(b'\n', 10 + LINE_TIMEOUT_MS),
            Some(Err(Error::Timeout))
        );
    }
    #[test]
    fn rejected_requests_do_not_mutate_state_and_status_has_no_nan() {
        let mut app = App::new();
        let r = execute(&mut app, parse("baro NaN"), 0);
        assert!(r.as_str().starts_with("ERR"));
        assert_eq!(app.baro_inhg(), 29.92);
        execute(&mut app, parse("sim preset level"), 0);
        app.tick(0);
        let r = execute(&mut app, parse("status"), 100);
        assert!(r.as_str().contains("pitch_deg=-:stale:100ms"));
        assert!(r
            .as_str()
            .contains("pressure_altitude_ft=4520.000:valid:100ms"));
        assert!(r.as_bytes().len() < MAX_RESPONSE);
    }
    #[test]
    fn all_input_bytes_are_bounded_and_recover_at_newline() {
        for byte in 0..=255u8 {
            let mut framer = Framer::new();
            for _ in 0..300 {
                framer.push(byte, 0);
            }
            framer.push(b'\n', 1);
            for b in b"status" {
                framer.push(*b, 2);
            }
            assert_eq!(
                framer.push(b'\n', 2),
                Some(Ok(Command::Status)),
                "byte {byte}"
            );
        }
    }
    #[test]
    fn status_fits_with_maximum_age_and_all_quantities() {
        let mut app = App::new();
        app.apply(Command::LevelPreset).unwrap();
        app.tick(0);
        app.apply(Command::Pause).unwrap();
        let result = execute(&mut app, Ok(Command::Status), u64::MAX);
        assert!(result.as_str().starts_with("OK status"));
        assert!(result
            .as_str()
            .contains("vsi_fpm=-:stale:18446744073709551615ms"));
        assert!(result.as_bytes().ends_with(b"\n"));
        assert!(result.as_bytes().len() < MAX_RESPONSE);
    }
    #[test]
    fn display_clock_diagnostics_accept_only_verified_choices() {
        assert_eq!(
            parse("display clock 12"),
            Ok(Command::Display(DisplayCommand::PixelClock(12_000_000)))
        );
        assert_eq!(
            parse("display clock 18"),
            Ok(Command::Display(DisplayCommand::PixelClock(18_000_000)))
        );
        for invalid in [
            "display clock 0",
            "display clock 19",
            "display clock -12",
            "display clock NaN",
            "display clock 12 extra",
        ] {
            assert!(parse(invalid).is_err(), "{invalid}");
        }
        let mut app = App::new();
        assert_eq!(
            execute(&mut app, parse("display clock 12"), 0).as_str(),
            "ERR display_unsupported_target\n"
        );
    }
    #[test]
    fn imu_commands_are_strict_and_desktop_cannot_fabricate_a_sensor() {
        assert_eq!(parse("imu on"), Ok(Command::Imu(ImuCommand::On)));
        assert_eq!(
            parse("imu estimator"),
            Ok(Command::Imu(ImuCommand::Estimator))
        );
        assert_eq!(parse("imu audit"), Ok(Command::Imu(ImuCommand::Audit)));
        assert!(parse("imu estimator kalman").is_err());
        assert_eq!(
            parse("imu selftest"),
            Ok(Command::Imu(ImuCommand::SelfTest))
        );
        for invalid in [
            "imu on extra",
            "imu read 2",
            "imu write 3 4",
            "imu calibrate",
        ] {
            assert!(parse(invalid).is_err());
        }
        let mut app = App::new();
        assert_eq!(
            execute(&mut app, parse("imu read"), 0).as_str(),
            "ERR imu_unsupported_target\n"
        );
        assert_eq!(
            app.reading(Field::PitchDeg, 0).quality,
            instrument_core::Quality::Missing
        );
    }
}
