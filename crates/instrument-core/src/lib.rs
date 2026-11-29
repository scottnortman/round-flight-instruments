#![no_std]
#![forbid(unsafe_code)]
pub mod attitude_demo;
mod baro_control;
pub mod external;
pub mod imu_attitude;
pub mod takeoff;
pub mod turn_demo;
pub mod airspeed_demo;
pub mod scalar_demo;
pub mod device;
pub mod gauge_profile;
pub mod screen_demo;
pub use simulator_link;
pub use attitude_estimator::calibration;

/// Bench verification limits, not validated aircraft operating limits.
// Generate bench-source samples at 100 Hz to budget acquisition age separately
// from rendering and confirmed LCD transfer. External timestamps are unchanged.
pub const SOURCE_PERIOD_MS: u64 = 10;
pub const MAX_UPDATE_GAP_MS: u64 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Altimeter,
    Attitude,
    Airspeed,
    Heading,
    Turn,
    Vsi,
    Consolidated,
    Debug,
}
impl Instrument {
    pub const ALL: [Self; 8] = [
        Self::Altimeter,
        Self::Attitude,
        Self::Airspeed,
        Self::Heading,
        Self::Turn,
        Self::Vsi,
        Self::Consolidated,
        Self::Debug,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Altimeter => "altimeter",
            Self::Attitude => "attitude",
            Self::Airspeed => "airspeed",
            Self::Heading => "heading",
            Self::Turn => "turn",
            Self::Vsi => "vsi",
            Self::Consolidated => "consolidated",
            Self::Debug => "debug",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|i| i.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Field {
    PressureAltitudeFt,
    PitchDeg,
    RollDeg,
    HeadingDeg,
    IasKt,
    TurnDps,
    Ball,
    VsiFpm,
}
impl Field {
    pub const ALL: [Self; 8] = [
        Self::PressureAltitudeFt,
        Self::PitchDeg,
        Self::RollDeg,
        Self::HeadingDeg,
        Self::IasKt,
        Self::TurnDps,
        Self::Ball,
        Self::VsiFpm,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::PressureAltitudeFt => "pressure_altitude_ft",
            Self::PitchDeg => "pitch_deg",
            Self::RollDeg => "roll_deg",
            Self::HeadingDeg => "heading_deg",
            Self::IasKt => "ias_kt",
            Self::TurnDps => "turn_dps",
            Self::Ball => "ball",
            Self::VsiFpm => "vsi_fpm",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == s)
    }
    pub fn accepts(self, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        match self {
            Self::PressureAltitudeFt => (-2000.0..=60000.0).contains(&value),
            Self::PitchDeg => (-90.0..=90.0).contains(&value),
            Self::RollDeg => (-180.0..=180.0).contains(&value),
            Self::HeadingDeg => (0.0..360.0).contains(&value),
            Self::IasKt => (0.0..=200.0).contains(&value),
            Self::TurnDps => (-30.0..=30.0).contains(&value),
            Self::Ball => (-1.0..=1.0).contains(&value),
            Self::VsiFpm => (-6000.0..=6000.0).contains(&value),
        }
    }
    pub fn stale_after_ms(self) -> u64 {
        match self {
            Self::PitchDeg | Self::RollDeg | Self::TurnDps | Self::Ball => 100,
            Self::HeadingDeg => 250,
            _ => 1000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Missing,
    Valid,
    Stale,
    Failed,
    TimingFault,
}
impl Quality {
    pub fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Valid => "valid",
            Self::Stale => "stale",
            Self::Failed => "failed",
            Self::TimingFault => "timing_fault",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub value: Option<f32>,
    pub quality: Quality,
    pub age_ms: Option<u64>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    value: f32,
    at_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImuCommand {
    CalibrateLevel,
    CalibrateFull,
    CalibrationReset,
    CalibrationStatus,
    CalibrationSave(u32),
    CalibrationCancel(u32),
    Estimator,
    Audit,
    SelfTest,
    On,
    Off,
    Status,
    Read,
}

#[derive(Clone, Copy, Debug, PartialEq)]
// Bounded by-value packets keep the no_std core allocation-free. The console
// reserves its queue and parser stack once; no allocation occurs per sample.
#[allow(clippy::large_enum_variant)]
pub enum Command {
    Demo(Option<bool>),
    Device(device::Command),
    ControlClaim(u64, u64),
    Capabilities,
    SourceDemo,
    SourceImu,
    SourceExternal(simulator_link::Provider, u64),
    SourceExternal2(simulator_link::Provider, u64),
    GaugeProfile(gauge_profile::Command),
    SourceStatus,
    Telemetry(simulator_link::Frame),
    Telemetry2(simulator_link::multi::Frame),
    TurnDemo(u32),
    TurnDemoStop,
    TurnDemoStatus,
    AirspeedDemo(u32),
    AirspeedDemoStop,
    AirspeedDemoStatus,
    HeadingDemo(u32),
    HeadingDemoStop,
    HeadingDemoStatus,
    VsiDemo(u32),
    VsiDemoStop,
    VsiDemoStatus,
    AttitudeDemo(u32),
    AttitudeDemoStop,
    AttitudeDemoStatus,
    Takeoff(u32),
    TakeoffStop,
    TakeoffStatus,
    Echo(Option<bool>),
    Display(DisplayCommand),
    Imu(ImuCommand),
    Help,
    Status,
    Instruments,
    Select(Instrument),
    Set(Field, f32),
    Clear(Field),
    Pause,
    Resume,
    LevelPreset,
    Fault(Field, bool),
    Baro(f32),
    ControlEnable(u64),
    ControlPoll,
    ControlReply(simulator_link::control::Reply),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DisplayCommand {
    Calibration,
    HoldMisses(u32),
    HoldStatus,
    MemoryStatus,
    TouchSound(bool),
    TouchSoundStatus,
    TouchStatus,
    SampleStatus,
    TouchHold(u32),
    MenuHold(u32),
    TouchCancel,
    Stats,
    StatsReset,
    StatsStop,
    PixelClock(u32),
    Status,
    On,
    Off,
    Pattern,
    Gauge,
    Stall,
    TransferStall,
    Recover,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyError {
    NotReady,
    OutOfRange,
    Unsupported,
}

/// Single-writer application state. A renderer receives readings, never raw stale values.
pub struct App {
    calibration_overlay: bool,
    gauge_profile: Option<gauge_profile::Profile>,
    screen_demo: Option<u64>,
    imu_bench: bool,
    imu_attitude: imu_attitude::Receiver,
    external: Option<external::External>,
    highest_session: u64,
    control: baro_control::BaroControl,
    takeoff: takeoff::Takeoff,
    attitude_demo: attitude_demo::Demo,
    turn_demo: turn_demo::Demo,
    airspeed_demo: airspeed_demo::Demo,
    heading_demo: scalar_demo::Demo,
    vsi_demo: scalar_demo::Demo,
    selected: Instrument,
    running: bool,
    baro_inhg: f32,
    timing_fault: bool,
    max_update_gap_ms: u64,
    tick_count: u64,
    held: [Option<f32>; 8],
    samples: [Option<Sample>; 8],
    faults: [bool; 8],
    last_tick: Option<u64>,
    publish_phase_ms: Option<u64>,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
impl App {
    /// Local calibration cannot hide an aircraft write already in dispatch.
    /// Unsent edits are cancelled before the modal calibration view opens.
    pub fn gauge_profile(&self) -> Option<gauge_profile::Profile> { self.gauge_profile }
    pub fn set_calibration_overlay(&mut self, open: bool) -> bool {
        if open && self.control_dispatch_in_progress() { return false; }
        if open { self.control.pending = None; }
        self.calibration_overlay = open;
        true
    }
    pub fn demo_active(&self) -> bool { self.screen_demo.is_some() }
    pub fn demo_uses_imu(&self) -> bool {
        self.demo_active() && matches!(self.selected, Instrument::Attitude | Instrument::Turn | Instrument::Consolidated)
    }
    pub fn demo_frame(&self) -> Option<screen_demo::Frame> {
        let mut frame = screen_demo::frame(self.now_ms().saturating_sub(self.screen_demo?));
        if self.demo_uses_imu() {
            let pitch = self.imu_attitude.read(Field::PitchDeg, self.now_ms(), None);
            let roll = self.imu_attitude.read(Field::RollDeg, self.now_ms(), None);
            if pitch.quality == Quality::Valid && roll.quality == Quality::Valid {
                frame.using_imu = true;
                frame.readings[Field::PitchDeg as usize] = pitch;
                frame.readings[Field::RollDeg as usize] = roll;
                // Tilt-driven demonstration controls, not measured flight turn/slip.
                frame.readings[Field::TurnDps as usize] = Reading {value: roll.value.map(|v| (v / 10.).clamp(-6.,6.)), ..roll};
                frame.readings[Field::Ball as usize] = Reading {value: roll.value.map(|v| (v / 45.).clamp(-1.,1.)), ..roll};
            }
        }
        if self.timing_fault {
            for r in &mut frame.readings { r.value=None; r.quality=Quality::TimingFault; }
        }
        Some(frame)
    }
    pub fn imu_bench(&self) -> bool {
        self.imu_bench
    }
    pub fn imu_last_good(&self) -> Option<imu_attitude::Retained> {
        self.imu_bench
            .then(|| self.imu_attitude.last_good(self.now_ms()))
            .flatten()
    }
    pub fn accept_imu(&mut self, mut input: imu_attitude::Input) {
        if self.imu_bench || self.demo_uses_imu() {
            // A faulted axis makes the pair unusable, including for display
            // retention. Still consume its receipt watermark to prevent replay.
            if self.timing_fault {
                input.quality = Quality::TimingFault;
            } else if self.imu_bench && (self.faults[Field::PitchDeg as usize] || self.faults[Field::RollDeg as usize])
            {
                input.quality = Quality::Failed;
            }
            self.imu_attitude.accept(input, self.now_ms());
        }
    }
    pub fn turn_demo(&self) -> &turn_demo::Demo {
        &self.turn_demo
    }
    pub fn airspeed_demo(&self) -> &airspeed_demo::Demo {
        &self.airspeed_demo
    }
    pub fn heading_demo(&self)->&scalar_demo::Demo {&self.heading_demo}
    pub fn vsi_demo(&self)->&scalar_demo::Demo {&self.vsi_demo}
    fn stop_demos(&mut self,fault:bool){
        self.takeoff.stop(fault);self.attitude_demo.stop(fault);self.turn_demo.stop(fault);
        self.airspeed_demo.stop(fault);self.heading_demo.stop(fault);self.vsi_demo.stop(fault);
    }
    pub fn attitude_demo(&self) -> attitude_demo::Demo {
        self.attitude_demo
    }
    pub fn external(&self) -> Option<&external::External> {
        self.external.as_ref()
    }
    pub fn source_name(&self) -> &'static str {
        if self.imu_bench {
            return "imu_bench";
        }
        self.external.as_ref().map_or("sim", |e| e.provider.name())
    }
    pub fn source_label(&self) -> &'static str {
        if self.imu_bench {
            return "IMU BENCH";
        }
        if self.control_data_ready() {
            match self.control_status() {
                Some(simulator_link::control::Status::Sent) => return "BARO PENDING",
                Some(simulator_link::control::Status::Timeout) => return "BARO TIMEOUT",
                Some(simulator_link::control::Status::Rejected) => return "BARO REJECTED",
                _ => (),
            }
        }
        self.external.as_ref().map_or("SIM INPUT", |e| {
            if e.stale(self.now_ms()) {
                return "LINK STALE";
            }
            match e.state() {
                simulator_link::Lifecycle::Loading => "LOADING",
                simulator_link::Lifecycle::Paused => "PAUSED",
                simulator_link::Lifecycle::Disconnected => "NO LINK",
                simulator_link::Lifecycle::Running => match e.provider {
                    simulator_link::Provider::Synthetic => "TEST INPUT",
                    simulator_link::Provider::Replay => "REPLAY",
                    simulator_link::Provider::Msfs2020 => "MSFS 2020",
                    simulator_link::Provider::Dcs => "DCS WORLD",
                },
            }
        })
    }
    fn external_fault(&self, field: Option<Field>) -> Option<Quality> {
        if self.timing_fault {
            Some(Quality::TimingFault)
        } else if field.is_some_and(|f| self.faults[f as usize]) {
            Some(Quality::Failed)
        } else {
            None
        }
    }
    pub fn altimeter_reading(&self, now: u64) -> Reading {
        if let Some(e) = &self.external {
            if e.multi_profile {
                return e.read_quantity(
                    now,
                    self.external_fault(Some(Field::PressureAltitudeFt)),
                    simulator_link::measurements::Quantity::IndicatedAltitudeFt,
                );
            }
            e.read(
                now,
                self.external_fault(Some(Field::PressureAltitudeFt)),
                |f| f.indicated_ft,
            )
        } else {
            self.reading(Field::PressureAltitudeFt, now)
        }
    }
    pub fn external_baro(&self, now: u64) -> Option<Reading> {
        self.external.as_ref().map(|e| {
            if e.multi_profile {
                e.read_quantity(
                    now,
                    self.external_fault(None),
                    simulator_link::measurements::Quantity::BarometerInHg,
                )
            } else {
                e.read(now, self.external_fault(None), |f| f.baro_inhg)
            }
        })
    }
    /// Optional extended T2 data, with the same faults and acquisition ages as
    /// the original gauges. Absence is distinct from an explicit missing value.
    pub fn external_quantity(&self, quantity: simulator_link::measurements::Quantity, now: u64) -> Option<Reading> {
        use simulator_link::measurements::Quantity::{PressureAltitudeFt, SeaLevelAltitudeFt};
        let field = matches!(quantity, PressureAltitudeFt | SeaLevelAltitudeFt)
            .then_some(Field::PressureAltitudeFt);
        self.external.as_ref().filter(|e| e.multi_profile)
            .map(|e| e.read_quantity(now, self.external_fault(field), quantity))
            .filter(|r| r.age_ms.is_some())
    }
    pub fn takeoff(&self) -> takeoff::Takeoff {
        self.takeoff
    }
    pub fn now_ms(&self) -> u64 {
        self.last_tick.unwrap_or(0)
    }
    pub fn selected(&self) -> Instrument {
        self.selected
    }
    pub fn running(&self) -> bool {
        self.running
    }
    pub fn baro_inhg(&self) -> f32 {
        self.baro_inhg
    }
    pub fn timing_fault(&self) -> bool {
        self.timing_fault
    }
    pub fn max_update_gap_ms(&self) -> u64 {
        self.max_update_gap_ms
    }
    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }
    pub const fn new() -> Self {
        Self {
            screen_demo: None,
            calibration_overlay: false,
            gauge_profile: None,
            imu_bench: false,
            imu_attitude: imu_attitude::Receiver::new(),
            external: None,
            highest_session: 0,
            control: baro_control::BaroControl {
                enabled: false,
                next_id: 0,
                pending: None,
            },
            takeoff: takeoff::Takeoff::new(),
            attitude_demo: attitude_demo::Demo::new(),
            turn_demo: turn_demo::Demo::new(),
            airspeed_demo: airspeed_demo::Demo::new(),
            heading_demo: scalar_demo::Demo::heading(),
            vsi_demo: scalar_demo::Demo::vsi(),
            selected: Instrument::Altimeter,
            running: true,
            baro_inhg: 29.92,
            timing_fault: false,
            max_update_gap_ms: 0,
            tick_count: 0,
            held: [None; 8],
            samples: [None; 8],
            faults: [false; 8],
            last_tick: None,
            publish_phase_ms: None,
        }
    }
    pub fn tick(&mut self, now: u64) {
        if let Some(last) = self.last_tick {
            match now.checked_sub(last) {
                Some(gap) => {
                    self.max_update_gap_ms = self.max_update_gap_ms.max(gap);
                    if gap > MAX_UPDATE_GAP_MS {
                        self.timing_fault = true;
                    }
                }
                None => self.timing_fault = true,
            }
        }
        self.last_tick = Some(now);
        self.refresh_control();
        self.tick_count = self.tick_count.saturating_add(1);
        if self.timing_fault || !self.running || self.external.is_some() || self.imu_bench {
            self.stop_demos(self.timing_fault);
            return;
        }
        if let Some([rate, ball]) = self.turn_demo.advance(now) {
            self.held[Field::TurnDps as usize] = Some(rate);
            self.held[Field::Ball as usize] = Some(ball);
        }
        if let Some(ias) = self.airspeed_demo.advance(now) {
            self.held[Field::IasKt as usize] = Some(ias);
        }
        if let Some(h)=self.heading_demo.advance(now){self.held[Field::HeadingDeg as usize]=Some(h);}
        if let Some(v)=self.vsi_demo.advance(now){self.held[Field::VsiFpm as usize]=Some(v);}
        if let Some([pitch, roll]) = self.attitude_demo.advance(now) {
            self.held[Field::PitchDeg as usize] = Some(pitch);
            self.held[Field::RollDeg as usize] = Some(roll);
        }
        if let Some(altitude) = self.takeoff.advance(now) {
            self.held[Field::PressureAltitudeFt as usize] = Some(altitude);
        }
        if self
            .publish_phase_ms
            .is_none_or(|last| now.saturating_sub(last) >= SOURCE_PERIOD_MS)
        {
            for f in Field::ALL {
                let i = f as usize;
                if !self.faults[i] {
                    self.samples[i] = self.held[i].map(|value| Sample { value, at_ms: now });
                }
            }
            // Preserve cadence across scheduler jitter. Publish only the current
            // sample, stamped above with actual acquisition time; never replay
            // missed slots or backdate data to this scheduling phase.
            let phase = self.publish_phase_ms.unwrap_or(now);
            self.publish_phase_ms = Some(now - (now - phase) % SOURCE_PERIOD_MS);
        }
    }
    pub fn reading(&self, field: Field, now: u64) -> Reading {
        if self.imu_bench {
            return self
                .imu_attitude
                .read(field, now, self.external_fault(Some(field)));
        }
        if let Some(e) = &self.external {
            if e.multi_profile {
                use simulator_link::measurements::Quantity as Q;
                let q = match field {
                    Field::PressureAltitudeFt => Q::PressureAltitudeFt,
                    Field::PitchDeg => Q::PitchDeg,
                    Field::RollDeg => Q::RollDeg,
                    Field::HeadingDeg => Q::MagneticHeadingDeg,
                    Field::IasKt => Q::IndicatedAirspeedKt,
                    Field::TurnDps => Q::TurnRateDps,
                    Field::Ball => Q::SlipBall,
                    Field::VsiFpm => Q::VerticalSpeedFpm,
                };
                return e.read_quantity(now, self.external_fault(Some(field)), q);
            }
            return e.read(now, self.external_fault(Some(field)), |f| {
                if field == Field::PressureAltitudeFt {
                    f.pressure_ft
                } else {
                    simulator_link::Datum::Missing
                }
            });
        }
        let i = field as usize;
        let age = self.samples[i].and_then(|s| now.checked_sub(s.at_ms));
        let quality = if self.timing_fault || self.samples[i].is_some_and(|s| now < s.at_ms) {
            Quality::TimingFault
        } else if self.faults[i] {
            Quality::Failed
        } else if self.samples[i].is_none() {
            Quality::Missing
        } else if age.is_some_and(|a| a >= field.stale_after_ms()) {
            Quality::Stale
        } else {
            Quality::Valid
        };
        Reading {
            value: if quality == Quality::Valid {
                self.samples[i].map(|s| s.value)
            } else {
                None
            },
            quality,
            age_ms: age,
        }
    }
    pub fn apply(&mut self, command: Command) -> Result<(), ApplyError> {
        self.refresh_control();
        if (self.external.is_some() || self.imu_bench)
            && matches!(
                command,
                Command::TurnDemo(_)
                    | Command::AirspeedDemo(_)
                    | Command::AirspeedDemoStop
                    | Command::HeadingDemo(_)
                    | Command::HeadingDemoStop
                    | Command::VsiDemo(_)
                    | Command::VsiDemoStop
                    | Command::TurnDemoStop
                    | Command::AttitudeDemo(_)
                    | Command::AttitudeDemoStop
                    | Command::Takeoff(_)
                    | Command::TakeoffStop
                    | Command::Set(..)
                    | Command::Clear(_)
                    | Command::Pause
                    | Command::Resume
                    | Command::LevelPreset
            )
        {
            return Err(ApplyError::Unsupported);
        }
        match command {
            Command::Demo(None) => (),
            Command::Demo(Some(enabled)) => {
                if enabled && (self.timing_fault || self.control_dispatch_in_progress()) {
                    return Err(ApplyError::NotReady);
                }
                if enabled && !self.demo_active() {
                    self.control.pending = None;
                    self.screen_demo = Some(self.now_ms());
                    if !self.imu_bench { self.imu_attitude = Default::default(); }
                } else if !enabled { self.screen_demo = None; }
            }
            Command::SourceStatus => (),
            Command::SourceDemo => {
                self.gauge_profile = None;
                self.imu_bench = false;
                self.imu_attitude = Default::default();
                self.external = None;
                self.control = Default::default();
                self.samples = [None; 8];
                self.held = [None; 8];
                self.publish_phase_ms = None;
                self.running = true;
                self.stop_demos(false);
            }
            Command::SourceImu => {
                self.gauge_profile = None;
                if self.timing_fault {
                    return Err(ApplyError::NotReady);
                }
                self.imu_bench = true;
                self.imu_attitude = Default::default();
                self.external = None;
                self.control = Default::default();
                self.samples = [None; 8];
                self.held = [None; 8];
                self.stop_demos(false);
                self.running = false;
                self.selected = Instrument::Attitude;
            }
            Command::SourceExternal(provider, session)
            | Command::SourceExternal2(provider, session) => {
                if self.timing_fault {
                    return Err(ApplyError::NotReady);
                }
                if session == 0 || session <= self.highest_session {
                    return Err(ApplyError::OutOfRange);
                }
                self.highest_session = session;
                self.gauge_profile = None;
                self.imu_bench = false;
                self.imu_attitude = Default::default();
                self.external = Some(external::External::new_at(provider, session, self.now_ms()));
                self.external.as_mut().unwrap().multi_profile =
                    matches!(command, Command::SourceExternal2(..));
                self.control = Default::default();
                self.samples = [None; 8];
                self.held = [None; 8];
                self.stop_demos(false);
            }
            Command::Telemetry2(frame) => {
                if self.timing_fault {
                    return Err(ApplyError::NotReady);
                }
                let now = self.now_ms();
                self.external
                    .as_mut()
                    .ok_or(ApplyError::Unsupported)?
                    .accept_multi(frame, now)?;
                if let Some(v) = self.external_baro(now).and_then(|r| r.value) {
                    self.baro_inhg = v;
                }
            }
            Command::Telemetry(frame) => {
                if self.timing_fault {
                    return Err(ApplyError::NotReady);
                }
                let now = self.now_ms();
                self.external
                    .as_mut()
                    .ok_or(ApplyError::Unsupported)?
                    .accept(frame, now)?;
                if let simulator_link::Datum::Value(v) = frame.baro_inhg {
                    self.baro_inhg = v;
                }
            }
            Command::AirspeedDemo(seconds)|Command::HeadingDemo(seconds)|Command::VsiDemo(seconds) => {
                let(field,instrument,initial)=match command {
                    Command::HeadingDemo(_)=>(Field::HeadingDeg,Instrument::Heading,350.),
                    Command::VsiDemo(_)=>(Field::VsiFpm,Instrument::Vsi,0.),
                    _=>(Field::IasKt,Instrument::Airspeed,0.),
                };
                if !(5..=600).contains(&seconds) {return Err(ApplyError::OutOfRange);}
                if self.timing_fault || self.faults[field as usize] {return Err(ApplyError::NotReady);}
                self.stop_demos(false);
                let now=self.now_ms();
                match instrument {Instrument::Heading=>self.heading_demo.start(now,seconds),Instrument::Vsi=>self.vsi_demo.start(now,seconds),_=>self.airspeed_demo.start(now,seconds)}
                self.selected=instrument;
                self.running=true;
                self.held[field as usize]=Some(initial);
                self.samples[field as usize]=None;
                self.publish_phase_ms=None;
            }
            Command::AirspeedDemoStop => self.airspeed_demo.stop(false),
            Command::AirspeedDemoStatus => (),
            Command::HeadingDemoStop=>self.heading_demo.stop(false),
            Command::HeadingDemoStatus=>(),
            Command::VsiDemoStop=>self.vsi_demo.stop(false),
            Command::VsiDemoStatus=>(),
            Command::TurnDemo(seconds) => {
                if !(5..=600).contains(&seconds) {
                    return Err(ApplyError::OutOfRange);
                }
                if self.timing_fault
                    || self.faults[Field::TurnDps as usize]
                    || self.faults[Field::Ball as usize]
                {
                    return Err(ApplyError::NotReady);
                }
                self.stop_demos(false);
                self.turn_demo.start(self.now_ms(), seconds);
                self.selected = Instrument::Turn;
                self.running = true;
                for f in [Field::TurnDps, Field::Ball] {
                    self.held[f as usize] = Some(0.);
                    self.samples[f as usize] = None;
                }
                self.publish_phase_ms = None;
            }
            Command::TurnDemoStop => self.turn_demo.stop(false),
            Command::TurnDemoStatus => (),
            Command::AttitudeDemo(seconds) => {
                if !(5..=600).contains(&seconds) {
                    return Err(ApplyError::OutOfRange);
                }
                if self.timing_fault
                    || self.faults[Field::PitchDeg as usize]
                    || self.faults[Field::RollDeg as usize]
                {
                    return Err(ApplyError::NotReady);
                }
                self.stop_demos(false);
                self.attitude_demo.start(self.now_ms(), seconds);
                self.selected = Instrument::Attitude;
                self.running = true;
                for field in [Field::PitchDeg, Field::RollDeg] {
                    self.held[field as usize] = Some(0.);
                    self.samples[field as usize] = None;
                }
                self.publish_phase_ms = None;
            }
            Command::AttitudeDemoStop => self.attitude_demo.stop(false),
            Command::AttitudeDemoStatus => (),
            Command::Takeoff(seconds) => {
                if !(5..=600).contains(&seconds) {
                    return Err(ApplyError::OutOfRange);
                }
                if self.timing_fault || self.faults[Field::PressureAltitudeFt as usize] {
                    return Err(ApplyError::NotReady);
                }
                self.stop_demos(false);
                self.takeoff.start(self.now_ms(), seconds);
                self.selected = Instrument::Altimeter;
                self.baro_inhg = 29.92;
                self.running = true;
                self.held[Field::PressureAltitudeFt as usize] = Some(0.);
                // Never present the previous altitude as the new sweep's zero.
                self.samples[Field::PressureAltitudeFt as usize] = None;
                self.publish_phase_ms = None;
            }
            Command::TakeoffStop => self.takeoff.stop(false),
            Command::TakeoffStatus => (),
            Command::Echo(_) | Command::Imu(_) | Command::Display(_) | Command::Device(_) => {
                return Err(ApplyError::Unsupported)
            }
            Command::Select(i) => {
                if i != self.selected {
                    // A host that claimed a write owns this view until its
                    // bounded confirmation completes. No write starts hidden.
                    if self.control_dispatch_in_progress() {
                        return Err(ApplyError::NotReady);
                    }
                    // A hidden gauge cannot retain an unsent edit or accept a
                    // delayed confirmation after the user switches back. Keep
                    // request IDs monotonic within the current source session.
                    self.control.pending = None;
                }
                self.selected = i;
            }
            Command::Set(f, v) => {
                if !f.accepts(v) {
                    return Err(ApplyError::OutOfRange);
                }
                if f==Field::HeadingDeg{self.heading_demo.stop(false);}
                if f==Field::VsiFpm{self.vsi_demo.stop(false);}
                if f == Field::IasKt {self.airspeed_demo.stop(false);}
                if f == Field::PressureAltitudeFt {
                    self.takeoff.stop(false);
                }
                if matches!(f, Field::PitchDeg | Field::RollDeg) {
                    self.attitude_demo.stop(false);
                }
                if matches!(f, Field::TurnDps | Field::Ball) {
                    self.turn_demo.stop(false);
                }
                self.held[f as usize] = Some(v);
            }
            Command::Clear(f) => {
                if f==Field::HeadingDeg{self.heading_demo.stop(false);}
                if f==Field::VsiFpm{self.vsi_demo.stop(false);}
                if f == Field::IasKt {self.airspeed_demo.stop(false);}
                if f == Field::PressureAltitudeFt {
                    self.takeoff.stop(false);
                }
                if matches!(f, Field::PitchDeg | Field::RollDeg) {
                    self.attitude_demo.stop(false);
                }
                if matches!(f, Field::TurnDps | Field::Ball) {
                    self.turn_demo.stop(false);
                }
                self.held[f as usize] = None;
                self.samples[f as usize] = None;
            }
            Command::Pause => {
                self.stop_demos(false);
                self.running = false;
            }
            Command::Resume => self.running = true,
            Command::LevelPreset => {
                self.stop_demos(false);
                self.held = [
                    Some(4520.0),
                    Some(0.0),
                    Some(0.0),
                    Some(0.0),
                    Some(120.0),
                    Some(0.0),
                    Some(0.0),
                    Some(0.0),
                ];
            }
            Command::Fault(f, active) => {
                if f==Field::HeadingDeg && active{self.heading_demo.stop(true);}
                if f==Field::VsiFpm && active{self.vsi_demo.stop(true);}
                if f == Field::IasKt && active {self.airspeed_demo.stop(true);}
                if active && matches!(f, Field::TurnDps | Field::Ball) {
                    self.turn_demo.stop(true);
                }
                if self.imu_bench && matches!(f, Field::PitchDeg | Field::RollDeg) {
                    self.imu_attitude.accept(
                        imu_attitude::Input::unavailable(Quality::Failed),
                        self.now_ms(),
                    );
                }
                if f == Field::PressureAltitudeFt {
                    if let Some(external) = &mut self.external {
                        external.clear_altitude();
                    }
                }
                if f == Field::PressureAltitudeFt && active {
                    self.takeoff.stop(true);
                }
                if matches!(f, Field::PitchDeg | Field::RollDeg) && active {
                    self.attitude_demo.stop(true);
                }
                self.faults[f as usize] = active;
                self.samples[f as usize] = None;
            }
            Command::ControlEnable(session) => self.enable_control(session)?,
            Command::ControlClaim(session, id) => self.claim_control(session, id)?,
            Command::ControlPoll => (),
            Command::ControlReply(reply) => self.control_reply(reply)?,
            Command::GaugeProfile(command) => match command {
                gauge_profile::Command::Status => (),
                gauge_profile::Command::Set(session,p) => {
                    if !p.valid() { return Err(ApplyError::OutOfRange); }
                    let e=self.external.as_ref().ok_or(ApplyError::NotReady)?;
                    if e.session!=session || !e.multi_profile || e.sequence()!=0 || self.control_request().is_some() {return Err(ApplyError::NotReady);}
                    self.gauge_profile=Some(p);
                }
            },
            Command::Baro(v) => {
                if self.demo_active() || self.calibration_overlay { return Err(ApplyError::NotReady); }
                if self.external.is_some() {
                    return self.request_baro(v);
                }
                if !v.is_finite() || !(28.1..=31.0).contains(&v) {
                    return Err(ApplyError::OutOfRange);
                }
                self.baro_inhg = v;
            }
            Command::Help | Command::Status | Command::Instruments | Command::Capabilities => (),
        }
        if matches!(command, Command::SourceDemo | Command::SourceImu | Command::SourceExternal(..)
            | Command::SourceExternal2(..) | Command::Takeoff(_) | Command::AttitudeDemo(_)
            | Command::TurnDemo(_) | Command::AirspeedDemo(_) | Command::HeadingDemo(_) | Command::VsiDemo(_)) {
            self.screen_demo = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn scalar_demos_are_exclusive_atomic_and_stop_only_for_owned_fields() {
        use super::*;
        let mut app=App::new();app.tick(0);
        for (start, field, instrument) in [(Command::HeadingDemo(5),Field::HeadingDeg,Instrument::Heading),(Command::VsiDemo(5),Field::VsiFpm,Instrument::Vsi)] {
            app.apply(start).unwrap();
            assert_eq!(app.selected(),instrument);
            for bad in [Command::HeadingDemo(4),Command::VsiDemo(601),Command::AttitudeDemo(0)] {
                assert_eq!(app.apply(bad),Err(ApplyError::OutOfRange));
                assert_eq!(app.selected(),instrument);
                assert!(if instrument==Instrument::Heading {app.heading_demo().running()}else{app.vsi_demo().running()});
            }
            let now=app.now_ms();
            for t in (now+10..=now+5000).step_by(10) {
                app.tick(t);let v=app.reading(field,t).value.unwrap();
                assert!(if instrument==Instrument::Heading {(0.0..360.).contains(&v)}else{(-2000.0..=2000.).contains(&v)});
            }
            assert_eq!(app.reading(field,app.now_ms()).value,Some(if instrument==Instrument::Heading{350.}else{0.}));
            app.apply(start).unwrap();
            app.apply(Command::Set(Field::TurnDps,1.)).unwrap();
            assert!(if instrument==Instrument::Heading {app.heading_demo().running()}else{app.vsi_demo().running()});
            app.apply(Command::Set(field,0.)).unwrap();
            assert!(!app.heading_demo().running()&&!app.vsi_demo().running());
        }
        for start in [Command::Takeoff(5),Command::AttitudeDemo(5),Command::TurnDemo(5),Command::AirspeedDemo(5),Command::HeadingDemo(5),Command::VsiDemo(5)] {
            app.apply(start).unwrap();
            let count=[app.takeoff().running(),app.attitude_demo().running(),app.turn_demo().running(),app.airspeed_demo().running(),app.heading_demo().running(),app.vsi_demo().running()].into_iter().filter(|v|*v).count();
            assert_eq!(count,1);
        }
        app.apply(Command::Pause).unwrap();assert!(!app.vsi_demo().running());
        app.apply(Command::SourceExternal2(simulator_link::Provider::Synthetic,1)).unwrap();
        for start in [Command::HeadingDemo(5),Command::VsiDemo(5)] {assert_eq!(app.apply(start),Err(ApplyError::Unsupported));}
    }
    #[test]
    fn airspeed_demo_is_bounded_exclusive_and_cannot_override_external_input() {
        use super::*;
        let mut app=App::new();app.tick(0);
        for seconds in [0,4,601,u32::MAX] {assert_eq!(app.apply(Command::AirspeedDemo(seconds)),Err(ApplyError::OutOfRange));}
        app.apply(Command::AirspeedDemo(5)).unwrap();
        assert_eq!(app.selected(),Instrument::Airspeed);
        let mut max=0.0_f32;
        for now in (10..=5000).step_by(10) {
            app.tick(now);let value=app.reading(Field::IasKt,now).value.unwrap();
            assert!((0.0..=200.).contains(&value));max=max.max(value);
        }
        assert!(max>199.);assert_eq!(app.airspeed_demo().state,takeoff::State::Complete);
        assert_eq!(app.reading(Field::IasKt,5000).value,Some(85.));
        app.apply(Command::AirspeedDemo(5)).unwrap();
        app.apply(Command::Set(Field::PitchDeg,5.)).unwrap();assert!(app.airspeed_demo().running());
        app.apply(Command::Set(Field::IasKt,100.)).unwrap();assert!(!app.airspeed_demo().running());
        app.apply(Command::AirspeedDemo(5)).unwrap();app.apply(Command::TurnDemo(5)).unwrap();assert!(!app.airspeed_demo().running());
        app.apply(Command::AirspeedDemo(5)).unwrap();app.apply(Command::Fault(Field::IasKt,true)).unwrap();
        assert_eq!(app.airspeed_demo().state,takeoff::State::Faulted);
        assert_eq!(app.apply(Command::AirspeedDemo(5)),Err(ApplyError::NotReady));
        app.apply(Command::SourceExternal2(simulator_link::Provider::Synthetic,1)).unwrap();
        assert_eq!(app.apply(Command::AirspeedDemo(5)),Err(ApplyError::Unsupported));
        assert_eq!(app.reading(Field::IasKt,app.now_ms()).value,None);
    }
    #[test]
    fn turn_demo_is_bounded_and_never_overrides_external_or_manual_controls() {
        use super::*;
        let mut app = App::new();
        app.tick(0);
        for seconds in [0, 4, 601, u32::MAX] {
            assert_eq!(
                app.apply(Command::TurnDemo(seconds)),
                Err(ApplyError::OutOfRange)
            );
        }
        app.apply(Command::TurnDemo(5)).unwrap();
        assert_eq!(app.selected(), Instrument::Turn);
        let mut saw_left = false;
        let mut saw_right = false;
        let mut saw_ball = false;
        for now in (10..=5000).step_by(10) {
            app.tick(now);
            let rate = app.reading(Field::TurnDps, now).value.unwrap();
            let ball = app.reading(Field::Ball, now).value.unwrap();
            assert!((-3.0..=3.0).contains(&rate) && (-0.75..=0.75).contains(&ball));
            saw_left |= rate < -2.9;
            saw_right |= rate > 2.9;
            saw_ball |= ball.abs() > 0.7;
        }
        assert!(saw_left && saw_right && saw_ball);
        assert_eq!(app.turn_demo().state, takeoff::State::Complete);
        assert_eq!(app.reading(Field::TurnDps, 5000).value, Some(0.));
        app.apply(Command::TurnDemo(5)).unwrap();
        app.apply(Command::Set(Field::PitchDeg, 5.)).unwrap();
        assert!(app.turn_demo().running());
        app.apply(Command::Set(Field::Ball, 0.2)).unwrap();
        assert!(!app.turn_demo().running());
        app.apply(Command::TurnDemo(5)).unwrap();
        app.apply(Command::Pause).unwrap();
        assert!(!app.turn_demo().running());
        app.apply(Command::TurnDemo(5)).unwrap();
        app.apply(Command::Fault(Field::Ball, true)).unwrap();
        assert_eq!(app.turn_demo().state, takeoff::State::Faulted);
        assert_eq!(app.apply(Command::TurnDemo(5)), Err(ApplyError::NotReady));
        app.apply(Command::SourceExternal2(
            simulator_link::Provider::Synthetic,
            1,
        ))
        .unwrap();
        assert_eq!(
            app.apply(Command::TurnDemo(5)),
            Err(ApplyError::Unsupported)
        );
    }
    #[test]
    fn imu_fault_freezes_retained_pair_until_new_post_fault_input() {
        let mut app = App::new();
        app.apply(Command::SourceImu).unwrap();
        let input = imu_attitude::Input {
            received_us: 1,
            age_ms: 0,
            pitch_roll_deg: Some([10., 20.]),
            quality: Quality::Valid,
        };
        app.accept_imu(input);
        app.apply(Command::Fault(Field::RollDeg, true)).unwrap();
        let newer = imu_attitude::Input {
            received_us: 2,
            pitch_roll_deg: Some([30., 40.]),
            ..input
        };
        app.accept_imu(newer);
        assert_eq!(app.imu_last_good().unwrap().pitch_roll_deg, [10., 20.]);
        assert_eq!(app.reading(Field::PitchDeg, app.now_ms()).value, None);
        app.apply(Command::Fault(Field::RollDeg, false)).unwrap();
        app.accept_imu(newer);
        assert_eq!(app.imu_last_good().unwrap().pitch_roll_deg, [10., 20.]);
        app.accept_imu(imu_attitude::Input {
            received_us: 3,
            ..newer
        });
        assert_eq!(app.imu_last_good().unwrap().pitch_roll_deg, [30., 40.]);
    }
    #[test]
    fn imu_selection_is_explicit_isolated_and_never_renews_or_falls_back() {
        use super::*;
        let mut a = App::new();
        a.apply(Command::LevelPreset).unwrap();
        a.tick(0);
        a.apply(Command::SourceImu).unwrap();
        assert_eq!(a.selected(), Instrument::Attitude);
        assert_eq!(a.source_label(), "IMU BENCH");
        assert_eq!(a.reading(Field::PitchDeg, 0).value, None);
        let input = imu_attitude::Input {
            received_us: 123,
            age_ms: 30,
            pitch_roll_deg: Some([5., 20.]),
            quality: Quality::Valid,
        };
        a.accept_imu(input);
        for cmd in [
            Command::LevelPreset,
            Command::Set(Field::PitchDeg, 0.),
            Command::AttitudeDemo(60),
            Command::Takeoff(60),
            Command::Resume,
        ] {
            assert_eq!(a.apply(cmd), Err(ApplyError::Unsupported));
        }
        a.tick(69);
        a.accept_imu(imu_attitude::Input { age_ms: 0, ..input });
        assert_eq!(a.reading(Field::PitchDeg, 69).age_ms, Some(99));
        assert_eq!(a.reading(Field::RollDeg, 70).quality, Quality::Stale);
        assert_eq!(a.altimeter_reading(69).value, None);
        a.apply(Command::Fault(Field::PitchDeg, true)).unwrap();
        a.apply(Command::Fault(Field::PitchDeg, false)).unwrap();
        a.accept_imu(input);
        assert_eq!(a.reading(Field::PitchDeg, 69).value, None);
        a.accept_imu(imu_attitude::Input {
            received_us: 124,
            age_ms: 0,
            ..input
        });
        assert_eq!(a.reading(Field::PitchDeg, 69).value, Some(5.));
        a.apply(Command::SourceExternal(simulator_link::Provider::Replay, 1))
            .unwrap();
        assert!(!a.imu_bench());
        a.accept_imu(input);
        assert_eq!(a.reading(Field::PitchDeg, 69).value, None);
        a.apply(Command::SourceDemo).unwrap();
        a.tick(70);
        assert_eq!(a.source_name(), "sim");
        assert_eq!(a.reading(Field::RollDeg, 70).value, None);
    }
    use super::*;
    #[test]
    fn source_jitter_preserves_cadence_and_actual_acquisition_age() {
        let mut app = App::new();
        app.apply(Command::Set(Field::PitchDeg, 0.)).unwrap();
        app.tick(0);
        app.apply(Command::Set(Field::PitchDeg, 9.)).unwrap();
        app.tick(9);
        assert_eq!(app.reading(Field::PitchDeg, 9).value, Some(0.));
        for now in [19, 29, 39, 59, 69] {
            app.apply(Command::Set(Field::PitchDeg, now as f32))
                .unwrap();
            app.tick(now);
            let reading = app.reading(Field::PitchDeg, now + 1);
            assert_eq!(reading.value, Some(now as f32));
            assert_eq!(reading.age_ms, Some(1));
        }
        app.apply(Command::Pause).unwrap();
        app.tick(79);
        assert_eq!(app.reading(Field::PitchDeg, 79).age_ms, Some(10));
        app.tick(89);
        assert_eq!(app.reading(Field::PitchDeg, 89).age_ms, Some(20));
        app.apply(Command::Resume).unwrap();
        app.tick(99);
        assert_eq!(app.reading(Field::PitchDeg, 99).age_ms, Some(0));
    }
    #[test]
    fn attitude_demo_is_bounded_and_manual_pause_fault_and_source_changes_stop_it() {
        let mut a = App::new();
        a.tick(0);
        for seconds in [0, 4, 601, u32::MAX] {
            assert_eq!(
                a.apply(Command::AttitudeDemo(seconds)),
                Err(ApplyError::OutOfRange)
            );
        }
        a.apply(Command::AttitudeDemo(5)).unwrap();
        for now in (20..=5000).step_by(20) {
            a.tick(now);
            let pitch = a.reading(Field::PitchDeg, now).value.unwrap();
            let roll = a.reading(Field::RollDeg, now).value.unwrap();
            assert!((-6.001..=8.001).contains(&pitch) && (-30.001..=30.001).contains(&roll));
        }
        assert_eq!(a.attitude_demo().state, takeoff::State::Complete);
        assert_eq!(a.reading(Field::PitchDeg, 5000).value, Some(0.));
        assert_eq!(a.reading(Field::RollDeg, 5000).value, Some(0.));
        for command in [
            Command::Set(Field::PitchDeg, 5.),
            Command::Clear(Field::RollDeg),
            Command::Pause,
            Command::LevelPreset,
        ] {
            a.apply(Command::AttitudeDemo(5)).unwrap();
            a.apply(command).unwrap();
            assert!(!a.attitude_demo().running());
        }
        a.apply(Command::AttitudeDemo(5)).unwrap();
        a.apply(Command::Set(Field::RollDeg, f32::NAN)).unwrap_err();
        assert!(a.attitude_demo().running());
        a.apply(Command::Fault(Field::RollDeg, true)).unwrap();
        assert_eq!(a.attitude_demo().state, takeoff::State::Faulted);
        assert_eq!(a.apply(Command::AttitudeDemo(5)), Err(ApplyError::NotReady));
        a.apply(Command::Fault(Field::RollDeg, false)).unwrap();
        a.apply(Command::AttitudeDemo(5)).unwrap();
        a.apply(Command::SourceExternal(simulator_link::Provider::Replay, 1))
            .unwrap();
        assert!(!a.attitude_demo().running());
        assert_eq!(
            a.apply(Command::AttitudeDemo(5)),
            Err(ApplyError::Unsupported)
        );
        assert!(a.reading(Field::PitchDeg, 5000).value.is_none());
        let mut a = App::new();
        a.tick(0);
        a.apply(Command::AttitudeDemo(5)).unwrap();
        a.tick(101);
        assert_eq!(a.attitude_demo().state, takeoff::State::Faulted);
    }
    #[test]
    fn takeoff_has_ground_hold_monotonic_climb_and_exact_endpoint() {
        let mut a = App::new();
        a.tick(0);
        a.apply(Command::Takeoff(5)).unwrap();
        assert_eq!(
            a.reading(Field::PressureAltitudeFt, 0).quality,
            Quality::Missing
        );
        let mut previous = 0.;
        for now in (20..=6200).step_by(20) {
            a.tick(now);
            let value = a.reading(Field::PressureAltitudeFt, now).value.unwrap();
            assert!(value >= previous && value <= 10_000.);
            if now <= 1000 {
                assert_eq!(value, 0.);
            }
            if now == 3500 {
                assert_eq!(value, 5000.);
            }
            if now >= 6000 {
                assert_eq!(value, 10_000.);
            }
            previous = value;
        }
        assert_eq!(a.takeoff().state, takeoff::State::Complete);
        assert_eq!(a.takeoff().elapsed_ms, 6000);
        assert!(!a.timing_fault());
    }
    #[test]
    fn takeoff_stop_manual_override_and_pause_do_not_restart_the_ramp() {
        let mut a = App::new();
        a.tick(0);
        a.apply(Command::Takeoff(5)).unwrap();
        for now in (20..=2000).step_by(20) {
            a.tick(now);
        }
        a.apply(Command::TakeoffStop).unwrap();
        let held = a.reading(Field::PressureAltitudeFt, 2000).value;
        a.tick(2020);
        assert_eq!(a.reading(Field::PressureAltitudeFt, 2020).value, held);
        assert_eq!(a.takeoff().state, takeoff::State::Stopped);
        a.apply(Command::Takeoff(5)).unwrap();
        assert!(a
            .apply(Command::Set(Field::PressureAltitudeFt, f32::NAN))
            .is_err());
        assert!(a.takeoff().running());
        a.apply(Command::Set(Field::PressureAltitudeFt, 8500.))
            .unwrap();
        a.tick(2040);
        assert_eq!(
            a.reading(Field::PressureAltitudeFt, 2040).value,
            Some(8500.)
        );
        assert!(!a.takeoff().running());
        a.apply(Command::Takeoff(5)).unwrap();
        a.tick(2060);
        a.apply(Command::Pause).unwrap();
        assert_eq!(
            a.reading(Field::PressureAltitudeFt, 3060).quality,
            Quality::Stale
        );
        a.apply(Command::Resume).unwrap();
        a.tick(2080);
        assert!(!a.takeoff().running());
    }
    #[test]
    fn takeoff_preserves_faults_and_rejects_invalid_start_atomically() {
        let mut a = App::new();
        a.tick(0);
        a.apply(Command::Set(Field::PressureAltitudeFt, 8500.))
            .unwrap();
        a.apply(Command::Baro(30.12)).unwrap();
        for seconds in [0, 4, 601, u32::MAX] {
            assert_eq!(
                a.apply(Command::Takeoff(seconds)),
                Err(ApplyError::OutOfRange)
            );
        }
        a.tick(20);
        assert_eq!(a.reading(Field::PressureAltitudeFt, 20).value, Some(8500.));
        assert_eq!(a.baro_inhg(), 30.12);
        a.apply(Command::Fault(Field::PressureAltitudeFt, true))
            .unwrap();
        assert_eq!(a.apply(Command::Takeoff(5)), Err(ApplyError::NotReady));
        a.apply(Command::Fault(Field::PressureAltitudeFt, false))
            .unwrap();
        a.apply(Command::Takeoff(5)).unwrap();
        a.tick(40);
        a.apply(Command::Fault(Field::PressureAltitudeFt, true))
            .unwrap();
        assert_eq!(a.takeoff().state, takeoff::State::Faulted);
        assert_eq!(a.reading(Field::PressureAltitudeFt, 40).value, None);
        a.apply(Command::Fault(Field::PressureAltitudeFt, false))
            .unwrap();
        a.apply(Command::Takeoff(5)).unwrap();
        a.tick(141);
        assert_eq!(a.takeoff().state, takeoff::State::Faulted);
        assert_eq!(a.apply(Command::Takeoff(5)), Err(ApplyError::NotReady));
    }
    #[test]
    fn missing_is_not_zero_and_boundary_is_stale() {
        let mut a = App::new();
        assert_eq!(a.reading(Field::PitchDeg, 0).quality, Quality::Missing);
        a.apply(Command::Set(Field::PitchDeg, 0.0)).unwrap();
        a.tick(0);
        assert_eq!(a.reading(Field::PitchDeg, 99).value, Some(0.0));
        assert_eq!(a.reading(Field::PitchDeg, 100).value, None);
        assert_eq!(a.reading(Field::PitchDeg, 100).quality, Quality::Stale);
    }
    #[test]
    fn pause_expires_fields_independently_and_reading_never_refreshes() {
        let mut a = App::new();
        a.apply(Command::LevelPreset).unwrap();
        a.tick(0);
        a.apply(Command::Pause).unwrap();
        assert_eq!(a.reading(Field::PitchDeg, 100).quality, Quality::Stale);
        assert_eq!(
            a.reading(Field::PressureAltitudeFt, 100).quality,
            Quality::Valid
        );
        assert_eq!(
            a.reading(Field::PressureAltitudeFt, 1000).quality,
            Quality::Stale
        );
        assert_eq!(a.reading(Field::PitchDeg, 1001).age_ms, Some(1001));
    }
    #[test]
    fn invalid_values_cannot_change_previous_input() {
        let mut a = App::new();
        a.apply(Command::Set(Field::IasKt, 120.0)).unwrap();
        a.tick(0);
        for v in [f32::NAN, f32::INFINITY, -1.0, 201.0] {
            assert_eq!(
                a.apply(Command::Set(Field::IasKt, v)),
                Err(ApplyError::OutOfRange)
            );
        }
        a.tick(20);
        assert_eq!(a.reading(Field::IasKt, 20).value, Some(120.0));
        assert!(a.apply(Command::Baro(f32::NAN)).is_err());
        assert_eq!(a.baro_inhg, 29.92);
    }
    #[test]
    fn fault_recovery_requires_new_sample_and_preserves_other_fields() {
        let mut a = App::new();
        a.apply(Command::LevelPreset).unwrap();
        a.tick(0);
        a.apply(Command::Fault(Field::PitchDeg, true)).unwrap();
        a.tick(20);
        assert_eq!(a.reading(Field::PitchDeg, 20).quality, Quality::Failed);
        assert_eq!(a.reading(Field::IasKt, 20).quality, Quality::Valid);
        a.apply(Command::Fault(Field::PitchDeg, false)).unwrap();
        assert_eq!(a.reading(Field::PitchDeg, 20).quality, Quality::Missing);
        a.tick(40);
        assert_eq!(a.reading(Field::PitchDeg, 40).quality, Quality::Valid);
    }
    #[test]
    fn scheduling_fault_latches_and_cannot_be_cleared_by_resume() {
        let mut a = App::new();
        a.apply(Command::LevelPreset).unwrap();
        a.tick(0);
        a.tick(101);
        assert!(a.timing_fault);
        a.apply(Command::Resume).unwrap();
        a.tick(121);
        assert_eq!(a.reading(Field::IasKt, 121).quality, Quality::TimingFault);
        let mut b = App::new();
        b.tick(20);
        b.tick(19);
        assert!(b.timing_fault);
    }
    #[test]
    fn view_switch_does_not_reset_source_or_references() {
        let mut a = App::new();
        a.apply(Command::LevelPreset).unwrap();
        a.tick(0);
        a.apply(Command::Baro(30.12)).unwrap();
        a.apply(Command::Select(Instrument::Attitude)).unwrap();
        assert_eq!(a.reading(Field::PressureAltitudeFt, 10).value, Some(4520.0));
        assert_eq!(a.baro_inhg, 30.12);
    }
    #[test]
    fn field_envelopes_accept_boundaries_and_reject_invalid_neighbors() {
        for (field, low, high) in [
            (Field::PressureAltitudeFt, -2000.0, 60000.0),
            (Field::PitchDeg, -90.0, 90.0),
            (Field::RollDeg, -180.0, 180.0),
            (Field::IasKt, 0.0, 200.0),
            (Field::TurnDps, -30.0, 30.0),
            (Field::Ball, -1.0, 1.0),
            (Field::VsiFpm, -6000.0, 6000.0),
        ] {
            assert!(field.accepts(low));
            assert!(field.accepts(high));
            for invalid in [
                low - 1.0,
                high + 1.0,
                f32::NAN,
                f32::NEG_INFINITY,
                f32::INFINITY,
            ] {
                assert!(!field.accepts(invalid), "{field:?}: {invalid}");
            }
        }
        assert!(Field::HeadingDeg.accepts(0.0));
        assert!(Field::HeadingDeg.accepts(359.999));
        assert!(!Field::HeadingDeg.accepts(360.0));
        assert!(!Field::HeadingDeg.accepts(-0.001));
    }
}
