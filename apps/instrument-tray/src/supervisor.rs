//! Windows presentation supervisor. The connector owns all simulator/USB work.
use crate::{aircraft_scan, discovery};
use aircraft_profiles::store::DiscoveryResult;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read},
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc::{Receiver, TryRecvError}, Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Msfs2020,
    Dcs,
}
impl Source {
    pub fn name(self) -> &'static str {
        match self { Self::Msfs2020 => "MSFS 2020", Self::Dcs => "DCS World" }
    }
    pub fn simulator(self) -> aircraft_profiles::Simulator {
        match self { Self::Msfs2020 => aircraft_profiles::Simulator::Msfs2020, Self::Dcs => aircraft_profiles::Simulator::Dcs }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub version: u32,
    pub dll: Option<PathBuf>,
    #[serde(default = "bundled_default")]
    pub use_bundled_runtime: bool,
    pub writeback: bool,
    pub connect: bool,
    #[serde(default)]
    pub source: Source,
    #[serde(default = "bundled_default")]
    pub detect_simulator: bool,
    #[serde(default)]
    pub dcs_saved_games: Option<PathBuf>,
    /// Advanced override. Existing single-gauge enrollments remain available.
    #[serde(default)]
    pub single_gauge: bool,
}
fn bundled_default() -> bool { true }
impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            dll: None,
            use_bundled_runtime: true,
            writeback: true,
            connect: true,
            source: Source::default(),
            detect_simulator: true,
            dcs_saved_games: None,
            single_gauge: false,
        }
    }
}
#[derive(Default)]
struct Message {
    text: String,
    profile: Option<String>,
    simulator: Option<String>,
    telemetry: Option<TelemetryStatus>,
    confirmed_profile: Option<(String, Option<String>)>,
}

struct TelemetryStatus {
    state: FlightState,
    aircraft: Option<String>,
    at: Instant,
    panel: Option<PanelStatus>,
}

struct PanelStatus {
    detected: usize,
    live: u64,
    connected: u64,
    confirmed: u64,
    standard: u64,
    profile: Option<String>,
}

impl PanelStatus {
    fn from_json(value: &serde_json::Value) -> Option<Self> {
        Some(Self {
            detected: value["gauges"].as_array()?.len(),
            live: value["live_gauges"].as_u64()?,
            connected: value["connected_gauges"].as_u64()?,
            confirmed: value["confirmed_gauges"].as_u64()?,
            standard: value["standard_gauges"].as_u64()?,
            profile: value["active_profile"]["name"].as_str().map(str::to_owned),
        })
    }

    fn gauge_summary(&self) -> String {
        if self.live > 0 {
            format!("{} of {} live", self.live, self.detected)
        } else {
            format!("{} of {} connected", self.connected, self.detected)
        }
    }

    fn profile_summary(&self, has_aircraft: bool) -> String {
        if let Some(name) = &self.profile {
            return format!("{name} · {}/{} confirmed", self.confirmed, self.detected);
        }
        if self.standard > 0 {
            "Standard gauges".into()
        } else if has_aircraft {
            "Waiting for confirmation".into()
        } else {
            "Waiting for aircraft".into()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlightState {
    Waiting,
    Live,
    Paused,
}

impl TelemetryStatus {
    fn from_json(value: &serde_json::Value) -> Self {
        let state = match value["state"].as_str() {
            Some("running") => FlightState::Live,
            Some("paused") => FlightState::Paused,
            _ => FlightState::Waiting,
        };
        let aircraft = value["aircraft"].as_str()
            .filter(|id| !id.trim().is_empty() && id.len() <= 1024 && !id.chars().any(char::is_control))
            .map(str::to_owned);
        Self { state, aircraft, at: Instant::now(), panel: PanelStatus::from_json(value) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetupAction {
    Resume,
    ChooseGauge,
    SetUpDcs,
    ChooseRuntime,
}

#[derive(PartialEq, Eq)]
pub(crate) struct Overview {
    pub heading: &'static str,
    pub hint: &'static str,
    pub simulator: &'static str,
    pub aircraft: Option<String>,
    pub gauge: String,
    pub profile: String,
    pub action: Option<SetupAction>,
}
/// Retain the seven latest completed process sessions before starting an eighth.
/// Only direct, numeric session folders under our canonical app log root qualify.
fn prune_logs(root: &Path) -> io::Result<()> {
    fs::create_dir_all(root)?;
    if fs::symlink_metadata(root)?.file_attributes() & 0x400 != 0 {
        return Err(io::Error::other("Log root must not be a reparse point"));
    }
    let root = root.canonicalize()?;
    let mut sessions = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(id) = name
            .strip_prefix("session-")
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        let metadata = fs::symlink_metadata(entry.path())?;
        if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
            continue;
        }
        sessions.push((id, entry.path()));
    }
    sessions.sort_by_key(|(id, _)| *id);
    for (_, path) in sessions.iter().take(sessions.len().saturating_sub(7)) {
        let resolved = path.canonicalize()?;
        if resolved.parent() != Some(root.as_path()) {
            return Err(io::Error::other("Log cleanup escaped app directory"));
        }
        fs::remove_dir_all(resolved)?;
    }
    Ok(())
}
fn simulator_identity(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line.strip_prefix("SIMULATOR ")?.trim()).ok()?;
    let name = v["name"].as_str()?;
    if name.len() > 1024 || name.chars().any(char::is_control) { return None; }
    let version = |key: &str| -> Option<String> {
        let fields = v[key].as_array()?;
        if fields.len() != 4 { return None; }
        fields.iter().map(|n| n.as_u64().filter(|n| *n <= u32::MAX as u64).map(|n|n.to_string()))
            .collect::<Option<Vec<_>>>().map(|v|v.join("."))
    };
    Some(format!("{} {} (SimConnect {})",name,version("application_version")?,version("simconnect_version")?))
}
fn gauge_name(instrument: Option<&str>) -> &'static str {
    match instrument {
        Some("altimeter") => "Altimeter",
        Some("attitude") => "Attitude",
        Some("airspeed") => "Airspeed",
        Some("heading") => "Magnetic heading",
        Some("turn") => "Turn coordinator",
        Some("vsi") => "Vertical speed",
        Some("consolidated") => "Combined flight panel",
        Some("debug") => "Telemetry debug",
        _ => "Not reported",
    }
}
fn connector_status(v: &serde_json::Value, source: Source) -> String {
    let screen = gauge_name(v["instrument"].as_str());
    let state = match v["state"].as_str().unwrap_or("unknown") {
        "waiting_for_export" if source == Source::Dcs => "Waiting for DCS export or a running cockpit",
        "running" => "Receiving live simulator data",
        "paused" => "Simulator paused; live readings unavailable",
        "waiting" => "Waiting for live readings",
        other => other,
    };
    let jet = if source == Source::Dcs && v["jet_data"].as_bool() == Some(false) {
        "\r\nMach/MSL: board firmware update needed. Other supported gauges remain available."
    } else { "" };
    let aircraft = v["aircraft"].as_str().unwrap_or("Waiting for aircraft identity");
    if let (Some(panel), Some(gauges)) = (PanelStatus::from_json(v), v["gauges"].as_array()) {
        let mut details = format!("{} data stream: {state}\r\nAircraft identity: {aircraft}\r\nGauges: {}",
                                  source.name(), panel.gauge_summary());
        for gauge in gauges {
            details.push_str(&format!("\r\n{} · {} · {} · profile {}",
                gauge["port"].as_str().unwrap_or("USB"),
                gauge_name(gauge["instrument"].as_str()),
                gauge["state"].as_str().unwrap_or("unknown"),
                gauge["profile"].as_str().unwrap_or("waiting")));
        }
        if let Some(ignored) = v["ignored_gauges"].as_u64().filter(|n| *n > 0) {
            details.push_str(&format!("\r\n{ignored} additional gauges beyond the panel limit."));
        }
        return details;
    }
    format!("{} data stream: {state}\r\nAircraft identity: {aircraft}\r\nDevice screen: {screen}\r\nReceived frames: {}{jet}",
        source.name(), v["frames"])
}
pub struct Supervisor {
    pub root: PathBuf,
    pub bin: PathBuf,
    pub settings: Settings,
    child: Option<Child>,
    stop_at: Option<Instant>,
    retry: Instant,
    failures: u32,
    message: Arc<Mutex<Message>>,
    active_profile: Option<aircraft_profiles::Profile>,
    automatic_profiles: bool,
    catalog_stamp: Vec<(std::ffi::OsString,u64,Option<std::time::SystemTime>)>,
    profile_check: Instant,
    profile_blocked: bool,
    dcs_install: Option<Child>,
    dcs_install_directory: Option<PathBuf>,
    discovery: SetupDiscovery,
}

struct SetupDiscovery {
    scan_at: Instant,
    scan: Option<Receiver<io::Result<DiscoveryResult>>>,
    catalog_status: String,
    setup_at: Instant,
    simulator_running: Option<bool>,
    saved_games: Vec<PathBuf>,
    dcs_attempted: Option<PathBuf>,
    dcs_status: String,
    dcs_needs_folder: bool,
    dcs_needs_restart: bool,
    catalog_revision: u64,
}

impl Default for SetupDiscovery {
    fn default() -> Self {
        Self {
            scan_at: Instant::now(),
            scan: None,
            catalog_status: "Scanning installed aircraft".into(),
            setup_at: Instant::now(),
            simulator_running: None,
            saved_games: Vec::new(),
            dcs_attempted: None,
            dcs_status: "Finding DCS Saved Games".into(),
            dcs_needs_folder: false,
            dcs_needs_restart: false,
            catalog_revision: 0,
        }
    }
}
impl Supervisor {
    pub fn open() -> io::Result<Self> {
        let root = PathBuf::from(
            std::env::var_os("LOCALAPPDATA")
                .ok_or_else(|| io::Error::other("LOCALAPPDATA unavailable"))?,
        )
        .join("RoundFlightInstruments");
        fs::create_dir_all(&root)?;
        let bin = std::env::current_exe()?
            .parent()
            .ok_or_else(|| io::Error::other("application directory unavailable"))?
            .to_owned();
        let settings_path = root.join("settings.json");
        let mut settings: Settings = if settings_path.exists() {
            let mut bytes = Vec::new();
            fs::File::open(settings_path)?
                .take(8193)
                .read_to_end(&mut bytes)?;
            if bytes.len() > 8192 {
                return Err(io::Error::other("settings too large"));
            }
            serde_json::from_slice(&bytes)?
        } else {
            Settings::default()
        };
        if settings.version != 1 {
            return Err(io::Error::other("unsupported settings version"));
        }
        if settings.use_bundled_runtime && bin.join("SimConnect.dll").is_file() {
            settings.dll = Some(bin.join("SimConnect.dll"));
        } else if settings.dll.as_ref().is_none_or(|p| !p.is_file()) {
            settings.dll = [
                bin.join("SimConnect.dll"),
                PathBuf::from(r"C:\MSFS SDK\SimConnect SDK\lib\SimConnect.dll"),
            ]
            .into_iter()
            .find(|p| p.is_file());
        }
        Ok(Self::new(root, bin, settings))
    }
    fn new(root: PathBuf, bin: PathBuf, settings: Settings) -> Self {
        Self {
            root,
            bin,
            settings,
            child: None,
            stop_at: None,
            retry: Instant::now(),
            failures: 0,
            message: Arc::default(),
            active_profile: None,
            automatic_profiles:false,catalog_stamp:Vec::new(),
            profile_check: Instant::now(),
            profile_blocked: false,
            dcs_install: None,
            dcs_install_directory: None,
            discovery: SetupDiscovery::default(),
        }
    }
    pub fn save(&self) -> io::Result<()> {
        let temp = self.root.join("settings.tmp");
        fs::write(&temp, serde_json::to_vec_pretty(&self.settings)?)?;
        fs::rename(temp, self.root.join("settings.json"))
    }
    fn note(&self, text: impl Into<String>) {
        if let Ok(mut m) = self.message.lock() {
            m.text = text.into();
        }
    }
    pub fn status(&self) -> String {
        let m = self.message.lock().unwrap();
        let dcs = self.settings.source == Source::Dcs;
        let mut source_details = String::new();
        if let Some(simulator) = &m.simulator {
            source_details.push_str(&format!("Connected simulator: {simulator}\r\n"));
        }
        if dcs || self.settings.dcs_saved_games.is_some() || !self.discovery.saved_games.is_empty() {
            source_details.push_str(&format!("DCS setup: {}\r\n", self.discovery.dcs_status));
            if let Some(folder) = &self.settings.dcs_saved_games {
                source_details.push_str(&format!("DCS export folder: {}\r\n", folder.display()));
            }
        }
        let simulator = if self.settings.detect_simulator {
            if self.discovery.simulator_running == Some(false) {
                "Automatic, waiting for simulator".into()
            } else {
                format!("{} (automatic)", self.settings.source.name())
            }
        } else {
            format!("{} (manual)", self.settings.source.name())
        };
        let connection = if self.settings.connect { "Enabled" } else { "Paused" };
        let profile = m.profile.as_deref().unwrap_or("Waiting for aircraft");
        let controls = if dcs { "Read-only (DCS controls are not enabled)" }
            else if self.settings.writeback { "Active gauge actions permitted" } else { "Read-only" };
        let device = if !self.settings.single_gauge { "Automatic USB panel" }
            else if self.root.join("device.json").is_file() { "Single gauge enrolled by USB identity" }
            else { "Waiting for a gauge" };
        format!(
            "Round Instruments {}\r\nSimulator: {simulator}\r\nConnection: {connection}\r\nDevice: {device}\r\n\r\n{}\r\n\r\nGauge profile: {profile}\r\nAircraft list: {}\r\nControls: {controls}\r\n{source_details}\r\nTurn DEMO off for live readings.",
            env!("CARGO_PKG_VERSION"), m.text, self.discovery.catalog_status,
        )
    }
    pub(crate) fn overview(&self) -> Overview {
        let message = self.message.lock().unwrap();
        let telemetry = message.telemetry.as_ref().filter(|status| {
            self.settings.connect && self.child.is_some() && self.stop_at.is_none()
                && status.at.elapsed() < Duration::from_secs(4)
        });
        let simulator_idle = self.settings.detect_simulator && self.discovery.simulator_running != Some(true);
        let dcs = self.settings.source == Source::Dcs;
        let enrolled = self.root.join("device.json").is_file();
        let state = telemetry.map(|status| status.state);
        let panel = telemetry.and_then(|status| status.panel.as_ref());
        let aircraft = telemetry.and_then(|status| status.aircraft.clone());
        let confirmed = message.confirmed_profile.as_ref().filter(|(_, identity)| {
            telemetry.is_some() && identity.as_ref().is_none_or(|id| aircraft.as_ref() == Some(id))
        });
        let (heading, hint, action) = if !self.settings.connect {
            ("Connection paused", "Resume when you’re ready to fly.", Some(SetupAction::Resume))
        } else if state == Some(FlightState::Live) {
            ("Gauges live", "", None)
        } else if state == Some(FlightState::Paused) {
            ("Simulator paused", "Resume the flight to get live readings.", None)
        } else if self.settings.single_gauge && !enrolled {
            ("Choose a gauge", "Use automatic USB discovery or select one gauge.", Some(SetupAction::ChooseGauge))
        } else if self.dcs_install.is_some() && (dcs || simulator_idle) {
            ("Setting up DCS", "Open DCS once export setup is ready.", None)
        } else if (dcs || simulator_idle) && self.discovery.dcs_needs_folder {
            ("DCS setup needs a folder", "Close DCS and choose its Saved Games folder.", Some(SetupAction::SetUpDcs))
        } else if (dcs || simulator_idle) && self.discovery.dcs_needs_restart {
            ("Close DCS to finish setup", "The tray will prepare the exporter after DCS closes.", None)
        } else if simulator_idle {
            ("Ready for a simulator", "Start DCS World or MSFS 2020 and enter a cockpit.", None)
        } else if !dcs && self.settings.dll.as_ref().is_none_or(|path| !path.is_file()) {
            ("MSFS setup needs SimConnect", "Choose SimConnect.dll from your MSFS installation or SDK.", Some(SetupAction::ChooseRuntime))
        } else if panel.is_some_and(|panel| panel.detected == 0) {
            ("Connect your gauges", "Plug the UART USB cables into your powered hub.", None)
        } else if telemetry.is_some() {
            ("Waiting for a flight", "Enter a cockpit with the simulation running.", None)
        } else {
            ("Waiting for a connection", "Check that the simulator and gauge are ready.", None)
        };
        let profile = if let Some(panel) = panel {
            panel.profile_summary(aircraft.is_some())
        } else if let Some((name, _)) = confirmed {
            format!("{name} · Confirmed")
        } else if telemetry.is_some() && (message.profile.as_deref().is_some_and(|profile| profile.starts_with("Default gauges"))
            || (!self.automatic_profiles && self.active_profile.is_none()))
        {
            "Standard gauges".into()
        } else if aircraft.is_some() {
            "Waiting for confirmation".into()
        } else {
            "Waiting for aircraft".into()
        };
        Overview {
            heading,
            hint,
            simulator: if simulator_idle { "Automatic" } else { self.settings.source.name() },
            aircraft,
            gauge: if let Some(panel) = panel {
                panel.gauge_summary()
            } else if !self.settings.single_gauge && telemetry.is_none() {
                "Automatic USB discovery".into()
            } else if telemetry.is_some() {
                "Connected".into()
            } else if enrolled {
                "Remembered".into()
            } else {
                "Waiting for USB".into()
            },
            profile,
            action,
        }
    }
    pub(crate) fn catalog_revision(&self) -> u64 {
        self.discovery.catalog_revision
    }
    pub fn select_source(&mut self, source: Source) -> io::Result<()> {
        let previous = self.settings.clone();
        self.settings.source = source;
        self.settings.detect_simulator = false;
        if let Err(error) = self.save() {
            self.settings = previous;
            return Err(error);
        }
        if previous.source != source {
            self.source_changed();
        }
        self.discovery.setup_at = Instant::now();
        Ok(())
    }
    pub fn detect_source(&mut self) -> io::Result<()> {
        let previous = self.settings.detect_simulator;
        self.settings.detect_simulator = true;
        if let Err(error) = self.save() {
            self.settings.detect_simulator = previous;
            return Err(error);
        }
        self.discovery.simulator_running = None;
        self.discovery.setup_at = Instant::now();
        Ok(())
    }
    fn source_changed(&mut self) {
        self.restart();
        if let Ok(mut message) = self.message.lock() {
            *message = Message::default();
        }
        self.note(format!("Connecting to {}", self.settings.source.name()));
    }
    pub fn profile_scan_folders(&self) -> Vec<PathBuf> {
        let mut folders = self.discovery.saved_games.clone();
        if let Some(folder) = &self.settings.dcs_saved_games {
            if !folders.contains(folder) {
                folders.push(folder.clone());
            }
        }
        folders
    }
    fn dcs_folder(&self) -> Result<Option<&PathBuf>, ()> {
        if let Some(folder) = &self.settings.dcs_saved_games {
            return Ok(Some(folder));
        }
        match self.discovery.saved_games.as_slice() {
            [] => Ok(None),
            [folder] => Ok(Some(folder)),
            _ => Err(()),
        }
    }
    pub fn install_dcs_export(&mut self, directory: PathBuf) -> io::Result<()> {
        self.start_dcs_setup(directory, false)
    }
    fn prepare_dcs_export(&mut self, running: bool) {
        if self.dcs_install.is_some() { return; }
        self.discovery.dcs_needs_restart = false;
        let directory = match self.dcs_folder() {
            Ok(Some(directory)) => directory.clone(),
            Ok(None) => {
                self.discovery.dcs_status = "Open and close DCS once to create its Saved Games folder.".into();
                self.discovery.dcs_needs_folder = false;
                return;
            }
            Err(()) => {
                self.discovery.dcs_status = "Multiple Saved Games folders. Choose one under Settings → Set up DCS export.".into();
                self.discovery.dcs_needs_folder = true;
                return;
            }
        };
        let read_adapter = |path: &Path| {
            let file = fs::File::open(path).ok()?;
            let mut text = Vec::new();
            file.take(65_537).read_to_end(&mut text).ok()?;
            (text.len() <= 65_536).then_some(text)
        };
        let old = read_adapter(&directory.join("Scripts/RoundInstrumentsExport.lua"));
        let new = read_adapter(&self.bin.join("dcs/RoundInstrumentsExport.lua"));
        let refresh = old.is_some();
        if self.settings.dcs_saved_games.is_some() {
            if old.is_none() {
                self.discovery.dcs_status = "Export files missing. Use Settings → Set up DCS export.".into();
                self.discovery.dcs_needs_folder = true;
                return;
            }
            if old == new {
                self.discovery.dcs_status = "Export ready".into();
                self.discovery.dcs_needs_folder = false;
                return;
            }
        }
        if self.discovery.dcs_attempted.as_ref() == Some(&directory) {
            return;
        }
        if running {
            self.discovery.dcs_status = "Close DCS once to set up or update its export.".into();
            self.discovery.dcs_needs_restart = true;
            self.discovery.dcs_needs_folder = false;
            return;
        }
        if let Err(error) = self.start_dcs_setup(directory.clone(), refresh) {
            self.discovery.dcs_attempted = Some(directory);
            self.discovery.dcs_status = format!("Could not start export setup: {error}");
            self.discovery.dcs_needs_folder = true;
        }
    }
    fn start_dcs_setup(&mut self, directory: PathBuf, refresh: bool) -> io::Result<()> {
        if self.dcs_install.is_some() { return Err(io::Error::other("DCS export setup is already running. Check Status.")); }
        // The helper validates the directory and backs up/chains existing exports.
        // Run out of process so USB supervision continues during setup.
        let report = fs::File::create(self.root.join("dcs-setup.txt"))?;
        let mut command = Command::new("powershell.exe");
        command.creation_flags(0x08000000)
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(self.bin.join("dcs").join("Install-DCS-Export.ps1"))
            .arg("-SavedGamesDirectory").arg(&directory)
            .arg("-RequireDcsDirectory").arg("-RequireDcsClosed");
        if refresh { command.arg("-RefreshExisting"); }
        let child = command
            .stdin(Stdio::null()).stdout(Stdio::from(report.try_clone()?)).stderr(Stdio::from(report)).spawn()?;
        self.dcs_install = Some(child);
        self.discovery.dcs_attempted = Some(directory.clone());
        self.dcs_install_directory = Some(directory);
        self.discovery.dcs_status = "Setting up DCS export".into();
        self.discovery.dcs_needs_folder = false;
        self.discovery.dcs_needs_restart = false;
        Ok(())
    }
    pub fn devices() -> io::Result<Vec<(String, String)>> {
        Ok(serialport::available_ports()
            .map_err(io::Error::other)?
            .into_iter()
            .filter_map(|p| match p.port_type {
                serialport::SerialPortType::UsbPort(u) if u.vid == 0x1a86 && u.pid == 0x55d3 => {
                    u.serial_number.filter(|id| !id.is_empty() && id.len() <= 128
                        && id.bytes().all(|byte| byte.is_ascii_graphic())).map(|id| (p.port_name, id))
                }
                _ => None,
            })
            .collect())
    }
    pub fn select_device(&mut self, serial: &str) -> io::Result<()> {
        if Self::devices()?.iter().filter(|(_, id)| id == serial).count() != 1 {
            return Err(io::Error::other("Device unavailable or ambiguous"));
        }
        let config = serde_json::json!({"version":1,"profile":"altimeter-v1","usb_vid":0x1a86,"usb_pid":0x55d3,"usb_serial":serial});
        let temp = self.root.join("device.tmp");
        fs::write(&temp, serde_json::to_vec_pretty(&config)?)?;
        fs::rename(temp, self.root.join("device.json"))?;
        self.settings.single_gauge = true;
        self.restart();
        self.save()?;
        Ok(())
    }
    pub fn select_all_gauges(&mut self) -> io::Result<()> {
        self.settings.single_gauge = false;
        self.restart();
        self.save()
    }
    pub fn restart(&mut self) {
        self.stop();
        self.retry = Instant::now();
        self.failures = 0;
    }
    pub fn stop(&mut self) {
        if self.child.is_some() && self.stop_at.is_none() {
            match fs::write(self.root.join("stop.request"), b"stop") {
                Ok(()) => self.stop_at = Some(Instant::now()),
                Err(e) => {
                    self.note(format!("Cannot request clean stop: {e}"));
                    self.stop_at = Some(Instant::now() - Duration::from_secs(8));
                }
            }
        }
    }
    fn discover_setup(&mut self) {
        if Instant::now() < self.discovery.setup_at {
            return;
        }
        self.discovery.setup_at = Instant::now() + Duration::from_secs(3);
        let Ok(running) = discovery::running_simulators() else { return; };
        let simulator_running = running.any_running();
        if self.settings.detect_simulator {
            let source = running.preferred(self.settings.source);
            if source != self.settings.source {
                self.settings.source = source;
                self.source_changed();
            }
            if self.discovery.simulator_running != Some(simulator_running) {
                if simulator_running {
                    self.retry = Instant::now();
                } else {
                    self.stop();
                }
            }
        }
        self.discovery.simulator_running = Some(simulator_running);
        let folders = discovery::saved_games_folders();
        if self.discovery.saved_games != folders {
            self.discovery.saved_games = folders;
            self.discovery.scan_at = Instant::now();
        }
        if self.settings.detect_simulator || self.settings.source == Source::Dcs {
            self.prepare_dcs_export(running.dcs_open);
        }
    }
    fn scan_aircraft(&mut self) {
        if let Some(scan) = &self.discovery.scan {
            let result = match scan.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err(io::Error::other("Aircraft scan stopped")),
            };
            self.discovery.scan = None;
            if result.as_ref().is_ok_and(|found| found.added + found.updated > 0) {
                self.discovery.catalog_revision += 1;
            }
            self.discovery.catalog_status = match result {
                Ok(found) if found.skipped > 0 => format!(
                    "{} discovered profiles available. Catalog full; {} skipped.",
                    found.added + found.existing, found.skipped
                ),
                Ok(found) => format!("{} installed aircraft profiles found", found.added + found.existing),
                Err(error) => format!("Aircraft scan: {error}"),
            };
        }
        if Instant::now() >= self.discovery.scan_at {
            self.discovery.scan_at = Instant::now() + Duration::from_secs(120);
            let saved_games = self.profile_scan_folders();
            match aircraft_scan::start_catalog_scan(self.root.join("profiles"), saved_games, None) {
                Ok(scan) => self.discovery.scan = Some(scan),
                Err(error) => self.discovery.catalog_status = format!("Aircraft scan: {error}"),
            }
        }
    }
    pub fn tick(&mut self) {
        if let Some(install) = self.dcs_install.as_mut() {
            match install.try_wait() {
                Ok(Some(code)) => {
                    self.dcs_install = None;
                    let directory = self.dcs_install_directory.take();
                    if code.success() {
                        if self.settings.dcs_saved_games != directory {
                            self.settings.dcs_saved_games = directory;
                            self.discovery.scan_at = Instant::now();
                        }
                        self.discovery.dcs_status = match self.save() {
                            Ok(()) => "Export ready. Start DCS to load its gauges.".into(),
                            Err(error) => format!("Export installed. Could not save its folder: {error}"),
                        };
                        if self.settings.source == Source::Dcs { self.restart(); }
                    } else if fs::read(self.root.join("dcs-setup.txt")).is_ok_and(|report|
                        String::from_utf8_lossy(&report).contains("Close DCS completely before setting up its export")
                    ) {
                        self.discovery.dcs_attempted = None;
                        self.discovery.dcs_status = "Close DCS once to set up or update its export.".into();
                        self.discovery.dcs_needs_restart = true;
                    } else {
                        self.discovery.dcs_status = "Export setup needs attention. See Diagnostics → Open diagnostics folder for dcs-setup.txt.".into();
                        self.discovery.dcs_needs_folder = true;
                    }
                }
                Err(e) => self.note(format!("Cannot check DCS export setup: {e}")),
                Ok(None) => (),
            }
        }
        if self.settings.connect {
            self.discover_setup();
            self.scan_aircraft();
        }
        if Instant::now() >= self.profile_check {
            self.profile_check=Instant::now()+Duration::from_secs(1);
            match aircraft_profiles::store::Store::open(self.root.join("profiles")).and_then(|s|{
                let (automatic,profile)=match s.selection()? {
                    aircraft_profiles::store::Selection::Automatic=>(true,None),
                    aircraft_profiles::store::Selection::Manual(p)=>{
                        let scoped = p.bindings.as_ref().is_some_and(|b| !b.identifiers.is_empty());
                        (scoped,Some(*p))
                    },
                    aircraft_profiles::store::Selection::Defaults=>(false,None),
                };
                let mut stamp=Vec::new();
                if automatic {for e in fs::read_dir(s.root())? {
                    let e=e?;if e.path().extension().is_some_and(|x|x=="json") {let m=e.metadata()?;stamp.push((e.file_name(),m.len(),m.modified().ok()));}
                    if stamp.len()>aircraft_profiles::MAX_PROFILES {return Err(io::Error::other("Too many aircraft profiles."));}
                }stamp.sort_by(|a,b|a.0.cmp(&b.0));}
                Ok((profile,automatic,stamp))
            }) {
                Ok((profile,automatic,stamp)) => {
                    self.profile_blocked=false;
                    if self.active_profile!=profile || self.automatic_profiles!=automatic || self.catalog_stamp!=stamp {
                        if self.catalog_stamp != stamp {
                            self.discovery.catalog_revision += 1;
                        }
                        self.active_profile=profile;
                        self.automatic_profiles=automatic;self.catalog_stamp=stamp;
                        if let Ok(mut m)=self.message.lock(){m.profile=Some("Selection changed; waiting for board confirmation".into());}
                        if self.stop_at.is_none(){self.stop();}
                        self.retry=Instant::now();
                    }
                }
                Err(e) if e.raw_os_error()==Some(32)=>(),
                Err(e)=> {
                    self.profile_blocked=true;
                    self.note(format!("Profile selection invalid: {e}"));
                    if self.stop_at.is_none(){self.stop();}
                }
            }
        }
        if let Some(child) = self.child.as_mut() {
            if self
                .stop_at
                .is_some_and(|t| t.elapsed() > Duration::from_secs(7))
            {
                let _ = child.kill();
            }
            match child.try_wait() {
                Ok(Some(code)) => {
                    let requested = self.stop_at.take().is_some();
                    self.child = None;
                    self.failures = self.failures.saturating_add(1);
                    self.retry = Instant::now()
                        + Duration::from_secs(if requested {
                            0
                        } else {
                            1u64 << self.failures.min(3)
                        });
                    if requested {
                        self.note("Connection stopped.");
                    } else {
                        self.note(format!("Connector ended ({code}); automatic retry in a few seconds. Open logs for details."));
                    }
                }
                Ok(None) => return,
                Err(e) => {
                    self.note(format!("Connector status error: {e}"));
                    self.stop();
                    return;
                }
            }
        }
        if self.profile_blocked || !self.settings.connect || Instant::now() < self.retry
            || (self.settings.source == Source::Dcs && self.dcs_install.is_some())
        {
            return;
        }
        if self.settings.single_gauge && !self.root.join("device.json").is_file() {
            self.note("Choose a gauge under Settings or use all connected gauges.");
            return;
        }
        if self.settings.detect_simulator && self.discovery.simulator_running == Some(false) {
            self.note("Start DCS World or MSFS 2020. The gauges will follow the aircraft in flight.");
            return;
        }
        if self.settings.source == Source::Msfs2020 && self.settings.dll.as_ref().is_none_or(|p| !p.is_file()) {
            self.note("Choose SimConnect.dll from your working MSFS test package or SDK.");
            self.retry = Instant::now() + Duration::from_secs(5);
            return;
        }
        let stop = self.root.join("stop.request");
        if stop.exists() {
            if let Err(e) = fs::remove_file(&stop) {
                self.note(format!("Cannot clear stop request: {e}"));
                return;
            }
        }
        let mut cmd = Command::new(self.bin.join("instrument-connector.exe"));
        if let Err(e) = prune_logs(&self.root.join("logs")) {
            self.note(format!("Cannot maintain bounded logs: {e}"));
            self.retry = Instant::now() + Duration::from_secs(8);
            return;
        }
        cmd.args(["run", "--sixpack", "--app-status"]);
        if self.settings.single_gauge {
            cmd.arg("--config").arg(self.root.join("device.json"));
        } else {
            cmd.arg("--panel");
        }
        cmd.arg("--log-dir")
            .arg(self.root.join("logs"))
            .arg("--stop-file")
            .arg(stop)
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        self.source_arguments(&mut cmd);
        if self.settings.source==Source::Dcs {
            if let Some(path)=&self.settings.dcs_saved_games {cmd.arg("--dcs-saved-games").arg(path);}
        }
        if self.automatic_profiles {
            cmd.arg("--profiles").arg(self.root.join("profiles"));
        }
        let preferred = self.active_profile.as_ref().filter(|p|p.aircraft.simulator == self.settings.source.simulator());
        if let Some(profile) = preferred {
            cmd.arg("--gauge-profile").arg(self.root.join("profiles").join(format!("{}.json",profile.profile_uuid)));
        } else if !self.automatic_profiles {
            if let Ok(mut m)=self.message.lock(){m.profile=self.active_profile.as_ref().map(|_|"Default gauges; selected profile belongs to the other simulator".into());}
        }
        match cmd.spawn() {
            Ok(mut child) => {
                self.message = Arc::default();
                if self.automatic_profiles || preferred.is_some() {
                    if let Ok(mut m) = self.message.lock() {
                        m.profile = Some("Waiting for board profile confirmation".into());
                    }
                }
                self.note(format!("Connecting to {} and checking USB gauges...",self.settings.source.name()));
                self.capture(child.stdout.take().unwrap());
                self.capture(child.stderr.take().unwrap());
                self.child = Some(child);
            }
            Err(e) => {
                self.note(format!("Cannot start connector: {e}"));
                self.retry = Instant::now() + Duration::from_secs(8);
            }
        }
    }
    fn source_arguments(&self, cmd: &mut Command) {
        match self.settings.source {
            Source::Dcs => { cmd.args(["--dcs", "127.0.0.1:7790"]); }
            Source::Msfs2020 => {
                cmd.args(["--msfs", "--dll"]).arg(self.settings.dll.as_ref().expect("runtime checked before spawn"));
                if self.settings.writeback { cmd.arg("--writeback"); }
            }
        }
    }
    fn capture(&self, input: impl io::Read + Send + 'static) {
        let message = self.message.clone();
        let root = self.root.clone();
        let source = self.settings.source;
        std::thread::spawn(move || {
            let mut reader = BufReader::new(input);
            loop {
                let mut line = String::new();
                // Bound malformed child output even if it never includes a newline.
                match reader.by_ref().take(8193).read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line.len() > 8192 => break,
                    _ => {}
                }
                if let Some(json)=line.strip_prefix("PROFILE ") {
                    if let Ok(v)=serde_json::from_str::<serde_json::Value>(json) {
                        if v["applied"]==false {
                            if let Ok(mut m)=message.lock(){
                                m.confirmed_profile = None;
                                m.profile=Some(v["name"].as_str().unwrap_or("Default gauges; no matching aircraft profile").into());
                            }
                        }else if v["applied"]==true {
                            if let (Some(name),Some(revision))=(v["name"].as_str(),v["revision"].as_u64()) {
                                if name.len()<=400 && !name.chars().any(char::is_control) {
                                    let scales = match (v["airspeed_max"].as_u64(),v["vsi_max"].as_u64()) {
                                        (Some(airspeed),Some(vsi))=>format!(" — {airspeed} KIAS, VSI ±{vsi} ft/min"),
                                        _=>String::new(),
                                    };
                                    if let Ok(mut m)=message.lock(){
                                        m.confirmed_profile = Some((name.into(), v["aircraft"].as_str().map(str::to_owned)));
                                        m.profile=Some(format!("{name} (revision {revision}) confirmed by board{scales}"));
                                    }
                                }
                            }
                        }
                    }
                    continue;
                }
                if let Some(info) = simulator_identity(&line) {
                    if let Ok(mut m) = message.lock() { m.simulator = Some(info); }
                    continue;
                }
                let text = if let Some(json) = line.strip_prefix("STATUS ") {
                    match serde_json::from_str::<serde_json::Value>(json) {
                        Ok(v) => {
                            if let Ok(mut m) = message.lock() {
                                let status = TelemetryStatus::from_json(&v);
                                if let Some(panel) = &status.panel {
                                    m.profile = Some(panel.profile_summary(status.aircraft.is_some()));
                                }
                                m.telemetry = Some(status);
                            }
                            connector_status(&v, source)
                        }
                        Err(_) => "Malformed connector status".into(),
                    }
                } else if line.trim().is_empty() || line.trim_start().starts_with(['{', '}', '"']) {
                    continue;
                } else {
                    line.trim().to_owned()
                };
                let mut latest = text.clone();
                if let Ok(mut m) = message.lock() {
                    m.text = text.clone();
                    if let Some(profile) = &m.profile {
                        latest.push_str("\r\nGauge profile: ");
                        latest.push_str(profile);
                    }
                }
                // One bounded latest-message file; detailed wire logs rotate in the connector.
                let _ = fs::write(root.join("last-message.txt"), latest);
            }
        });
    }
    pub fn choose_dll(&mut self, path: PathBuf) -> io::Result<()> {
        if !path.is_file()
            || path
                .file_name()
                .is_none_or(|n| !n.to_string_lossy().eq_ignore_ascii_case("SimConnect.dll"))
        {
            return Err(io::Error::other("Select SimConnect.dll"));
        }
        self.settings.dll = Some(path.canonicalize()?);
        self.settings.use_bundled_runtime = false;
        self.save()?;
        self.restart();
        Ok(())
    }
    pub fn export(&self) -> io::Result<PathBuf> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_secs();
        let destination = self.root.join(format!("diagnostics-{stamp}.zip"));
        let status = Command::new("powershell.exe")
            .creation_flags(0x08000000)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(self.bin.join("Export-Diagnostics.ps1"))
            .arg("-DataDirectory")
            .arg(&self.root)
            .arg("-Destination")
            .arg(&destination)
            .status()?;
        if !status.success() {
            return Err(io::Error::other("Diagnostic export failed"));
        }
        Ok(destination)
    }
    pub fn running(&self) -> bool {
        self.child.is_some()
    }
    pub fn wait_stopped(&mut self) {
        self.settings.connect = false;
        self.stop();
        while self.running() {
            self.tick();
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}
impl Drop for Supervisor {
    fn drop(&mut self) {
        self.wait_stopped();
    }
}

#[cfg(test)]
mod tests {
    fn isolated(label: &str) -> Supervisor {
        let root=std::env::temp_dir().join(format!("rfi-tray-{label}-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        Supervisor::new(root.clone(), root, Settings { connect: false, ..Settings::default() })
    }
    fn clean(s: Supervisor) {
        let root=s.root.clone();drop(s);
        let resolved=root.canonicalize().unwrap();
        assert_eq!(resolved.parent(),Some(std::env::temp_dir().canonicalize().unwrap().as_path()));
        assert!(resolved.file_name().unwrap().to_string_lossy().starts_with("rfi-tray-"));
        fs::remove_dir_all(resolved).unwrap();
    }
    #[test]
    fn dcs_selection_persists_without_losing_msfs_preferences_and_never_sends_controls() {
        let mut s=isolated("source");
        s.settings.dll=Some(PathBuf::from("custom/SimConnect.dll"));
        s.settings.writeback=true;
        s.select_source(Source::Dcs).unwrap();
        let saved:Settings=serde_json::from_slice(&fs::read(s.root.join("settings.json")).unwrap()).unwrap();
        assert_eq!(saved.source,Source::Dcs);assert!(saved.writeback);
        assert!(!saved.detect_simulator);
        let mut command=Command::new("connector");s.source_arguments(&mut command);
        let args:Vec<_>=command.get_args().map(|a|a.to_string_lossy().into_owned()).collect();
        assert_eq!(args,["--dcs","127.0.0.1:7790"]);
        assert!(s.status().contains("Controls: Read-only (DCS controls are not enabled)"));
        s.select_source(Source::Msfs2020).unwrap();
        let mut command=Command::new("connector");s.source_arguments(&mut command);
        let args:Vec<_>=command.get_args().map(|a|a.to_string_lossy().into_owned()).collect();
        assert_eq!(args,["--msfs","--dll","custom/SimConnect.dll","--writeback"]);
        clean(s);
    }
    #[test]
    fn dcs_launch_does_not_require_a_dll_and_source_switch_stops_the_previous_child() {
        let mut s=isolated("switch");
        fs::copy(std::env::current_exe().unwrap(),s.bin.join("instrument-connector.exe")).unwrap();
        fs::write(s.root.join("device.json"),b"{}").unwrap();
        s.select_source(Source::Dcs).unwrap();
        s.settings.connect=true;
        s.discovery.setup_at = Instant::now() + Duration::from_secs(60);
        s.discovery.scan_at = Instant::now() + Duration::from_secs(60);
        s.tick();assert!(s.running());
        s.select_source(Source::Msfs2020).unwrap();
        assert!(s.stop_at.is_some());assert!(s.root.join("stop.request").is_file());
        s.wait_stopped();assert!(!s.running());
        clean(s);
    }
    #[test]
    fn overview_guides_setup_and_only_confirms_the_current_aircraft() {
        let mut s = isolated("overview");
        assert_eq!(s.overview().heading, "Connection paused");
        s.settings.connect = true;
        s.settings.single_gauge = true;
        assert!(s.overview().action == Some(SetupAction::ChooseGauge));
        fs::write(s.root.join("device.json"), b"{}").unwrap();
        s.settings.source = Source::Dcs;
        s.discovery.dcs_needs_folder = true;
        assert!(s.overview().action == Some(SetupAction::SetUpDcs));

        s.discovery.dcs_needs_folder = false;
        s.discovery.simulator_running = Some(true);
        s.automatic_profiles = true;
        s.child = Some(Command::new("cmd.exe").args(["/C", "exit", "0"])
            .creation_flags(0x08000000).spawn().unwrap());
        {
            let mut message = s.message.lock().unwrap();
            message.telemetry = Some(TelemetryStatus::from_json(&serde_json::json!({
                "state": "running", "aircraft": "F-5E-3"
            })));
            message.confirmed_profile = Some(("Previous aircraft".into(), Some("Different aircraft".into())));
        }
        let overview = s.overview();
        assert_eq!(overview.heading, "Gauges live");
        assert_eq!(overview.aircraft.as_deref(), Some("F-5E-3"));
        assert_eq!(overview.profile, "Waiting for confirmation");
        s.message.lock().unwrap().confirmed_profile = Some(("Tiger II".into(), Some("F-5E-3".into())));
        assert_eq!(s.overview().profile, "Tiger II · Confirmed");
        s.stop();
        assert!(s.overview().aircraft.is_none());
        clean(s);
    }
    #[test]
    fn dcs_status_distinguishes_waiting_from_live_data() {
        let waiting=connector_status(&serde_json::json!({"state":"waiting_for_export","frames":0}),Source::Dcs);
        assert!(waiting.contains("Waiting for DCS export"));assert!(!waiting.contains("MSFS"));
        let live=connector_status(&serde_json::json!({"state":"running","frames":60,"instrument":"debug"}),Source::Dcs);
        assert!(live.contains("Receiving live simulator data"));assert!(live.contains("Telemetry debug"));
        let old:Settings=serde_json::from_str(r#"{"version":1,"dll":null,"connect":true,"writeback":true}"#).unwrap();
        assert_eq!(old.source,Source::Msfs2020);assert!(old.dcs_saved_games.is_none());
    }
    #[test]
    fn tray_export_setup_runs_the_real_helper_and_persists_only_successful_folders() {
        let mut s=isolated("export");
        let helpers=s.bin.join("dcs");fs::create_dir(&helpers).unwrap();
        let source=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../integrations/dcs");
        for name in ["Install-DCS-Export.ps1","RoundInstrumentsExport.lua","RoundInstrumentsProfiles.rfi"] { fs::copy(source.join(name),helpers.join(name)).unwrap(); }
        let saved=s.root.join("DCS fixture");fs::create_dir_all(saved.join("Config")).unwrap();fs::create_dir(saved.join("Logs")).unwrap();
        s.discovery.saved_games = vec![saved.clone(), s.root.join("Other DCS folder")];
        s.prepare_dcs_export(false);
        assert!(s.dcs_install.is_none());
        assert!(s.discovery.dcs_status.starts_with("Multiple"));
        s.discovery.saved_games.pop();
        s.prepare_dcs_export(true);
        assert!(s.dcs_install.is_none());
        assert!(!saved.join("Scripts").exists());
        s.prepare_dcs_export(false);
        assert!(s.dcs_install.is_some());
        assert!(s.install_dcs_export(saved.clone()).is_err());
        let deadline=Instant::now()+Duration::from_secs(10);
        while s.dcs_install.is_some() && Instant::now()<deadline { s.tick();std::thread::sleep(Duration::from_millis(25)); }
        assert!(s.dcs_install.is_none());assert_eq!(s.settings.dcs_saved_games.as_ref(),Some(&saved));
        assert!(fs::read_to_string(saved.join("Scripts/Export.lua")).unwrap().contains("dofile"));
        assert!(fs::read_to_string(s.root.join("dcs-setup.txt")).unwrap().contains("Export installed in"));
        let wrong=s.root.join("wrong folder");fs::create_dir(&wrong).unwrap();s.install_dcs_export(wrong.clone()).unwrap();
        let deadline=Instant::now()+Duration::from_secs(10);
        while s.dcs_install.is_some() && Instant::now()<deadline { s.tick();std::thread::sleep(Duration::from_millis(25)); }
        assert!(s.dcs_install.is_none());assert_eq!(s.settings.dcs_saved_games.as_ref(),Some(&saved));assert!(!wrong.join("Scripts").exists());
        clean(s);
    }
    #[test]
    fn watcher_tracks_manual_selection_revisions_and_default_without_starting_a_connector() {
        let root=std::env::temp_dir().join(format!("rfi-profile-watch-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let store=aircraft_profiles::store::Store::open(root.join("profiles")).unwrap();
        let mut p=aircraft_profiles::Profile::new(instrument_core::device::Uuid::parse("00000000-0000-4000-8000-000000000013").unwrap());
        p.aircraft.package="test".into();p.aircraft.variant="test".into();
        let one=store.save(&p,None).unwrap();store.set_active(&one).unwrap();
        let mut s = Supervisor::new(root.clone(), root.clone(), Settings { connect: false, ..Settings::default() });
        s.tick();assert_eq!(s.active_profile,Some(one.clone()));assert!(s.child.is_none());
        let two=store.save(&one,Some(&one)).unwrap();s.profile_check=Instant::now();s.tick();assert_eq!(s.active_profile,Some(two));
        store.clear_active().unwrap();s.profile_check=Instant::now();s.tick();assert!(s.active_profile.is_none());assert!(!s.profile_blocked);
        fs::write(store.root().join("active.selection"),b"not-a-uuid").unwrap();s.profile_check=Instant::now();s.tick();assert!(s.profile_blocked);assert!(s.child.is_none());
        drop(s);let resolved=root.canonicalize().unwrap();assert_eq!(resolved.parent(),Some(std::env::temp_dir().canonicalize().unwrap().as_path()));assert!(resolved.file_name().unwrap().to_string_lossy().starts_with("rfi-profile-watch-"));fs::remove_dir_all(resolved).unwrap();
    }
    #[test]
    fn reports_server_versions_without_guessing_from_sdk_and_rejects_malformed_identity() {
        assert_eq!(simulator_identity(r#"SIMULATOR {"name":"MSFS fixture","application_version":[1,38,2,0],"simconnect_version":[10,0,0,0]}"#).unwrap(), "MSFS fixture 1.38.2.0 (SimConnect 10.0.0.0)");
        assert!(simulator_identity(r#"SIMULATOR {"name":"bad","application_version":[1],"simconnect_version":[10,0,0,0]}"#).is_none());
        let old: Settings=serde_json::from_str(r#"{"version":1,"dll":null,"connect":true,"writeback":true}"#).unwrap();
        assert!(old.use_bundled_runtime);
        assert!(old.detect_simulator);
    }
    use super::*;
    #[test]
    fn settings_default_to_auto_sync_with_explicit_active_controls() {
        let s = Settings::default();
        assert!(s.connect && s.writeback);
        assert!(!s.single_gauge);
        assert_eq!(s.version, 1);
        assert!(serde_json::from_str::<Settings>(
            r#"{"version":1,"dll":null,"connect":true,"writeback":true,"unknown":1}"#
        )
        .is_err());
    }

    #[test]
    fn panel_status_reports_each_face_and_partial_confirmation() {
        let data = serde_json::json!({
            "state":"running","aircraft":"F-5E-3","live_gauges":1,
            "connected_gauges":1,"confirmed_gauges":1,"standard_gauges":0,
            "active_profile":{"name":"Tiger II"},
            "gauges":[
                {"port":"COM5","instrument":"altimeter","state":"running","profile":"confirmed"},
                {"port":"COM6","instrument":"vsi","state":"reconnecting","profile":"waiting"},
            ],
        });
        let status = TelemetryStatus::from_json(&data);
        let panel = status.panel.unwrap();
        assert_eq!(panel.gauge_summary(), "1 of 2 live");
        assert_eq!(panel.profile_summary(true), "Tiger II · 1/2 confirmed");
        let details = connector_status(&data, Source::Dcs);
        assert!(details.contains("COM5 · Altimeter · running · profile confirmed"));
        assert!(details.contains("COM6 · Vertical speed · reconnecting · profile waiting"));
    }
    #[test]
    fn exited_child_is_retried_and_pause_stops_restarts() {
        let root = std::env::temp_dir().join(format!(
            "rfi-supervisor-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        // The test harness rejects the connector's CLI arguments and exits.
        // It never opens hardware or loads a simulator runtime.
        fs::copy(
            std::env::current_exe().unwrap(),
            root.join("instrument-connector.exe"),
        )
        .unwrap();
        fs::write(root.join("SimConnect.dll"), b"test placeholder").unwrap();
        fs::write(root.join("device.json"), b"{}").unwrap();
        let mut supervisor = Supervisor::new(
            root.clone(),
            root.clone(),
            Settings {
                dll: Some(root.join("SimConnect.dll")),
                detect_simulator: false,
                ..Settings::default()
            },
        );
        supervisor.discovery.scan_at = Instant::now() + Duration::from_secs(60);
        supervisor.tick();
        assert!(supervisor.running());
        let deadline = Instant::now() + Duration::from_secs(3);
        while supervisor.running() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
            supervisor.tick();
        }
        assert!(!supervisor.running());
        assert_eq!(supervisor.failures, 1);
        assert!(supervisor.retry > Instant::now());
        supervisor.tick();
        assert!(!supervisor.running());
        supervisor.retry = Instant::now();
        supervisor.tick();
        assert!(supervisor.running());
        supervisor.wait_stopped();
        supervisor.tick();
        assert!(!supervisor.running());
        drop(supervisor);
        assert_eq!(
            root.canonicalize().unwrap().parent(),
            Some(std::env::temp_dir().canonicalize().unwrap().as_path())
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn log_retention_keeps_recent_sessions_and_unrelated_folders() {
        let root = std::env::temp_dir().join(format!(
            "rfi-log-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        for i in 1..=10 {
            fs::create_dir(root.join(format!("session-{i}"))).unwrap();
        }
        fs::create_dir(root.join("user-notes")).unwrap();
        prune_logs(&root).unwrap();
        for i in 1..=10 {
            assert_eq!(root.join(format!("session-{i}")).exists(), i >= 4);
        }
        assert!(root.join("user-notes").exists());
        assert_eq!(
            root.canonicalize().unwrap().parent(),
            Some(std::env::temp_dir().canonicalize().unwrap().as_path())
        );
        fs::remove_dir_all(root).unwrap();
    }
}
