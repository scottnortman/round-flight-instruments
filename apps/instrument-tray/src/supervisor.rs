//! Windows presentation supervisor. The connector owns all simulator/USB work.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read},
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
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
    #[serde(default)]
    pub dcs_saved_games: Option<PathBuf>,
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
            dcs_saved_games: None,
        }
    }
}
#[derive(Default)]
struct Message {
    text: String,
    profile: Option<String>,
    simulator: Option<String>,
    at: Option<Instant>,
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
fn connector_status(v: &serde_json::Value, source: Source) -> String {
    let screen = match v["instrument"].as_str() {
        Some("altimeter") => "Altimeter",
        Some("attitude") => "Attitude",
        Some("airspeed") => "Airspeed",
        Some("heading") => "Magnetic heading",
        Some("turn") => "Turn coordinator",
        Some("vsi") => "Vertical speed",
        Some("consolidated") => "Combined flight panel",
        Some("debug") => "Telemetry debug",
        _ => "Not reported",
    };
    let state = match v["state"].as_str().unwrap_or("unknown") {
        "waiting_for_export" if source == Source::Dcs => "Waiting for DCS export. Set up the export from the tray, then enter a powered cockpit with the simulation running.",
        "running" => "Receiving live simulator data",
        "paused" => "Simulator paused; live readings unavailable",
        other => other,
    };
    let jet = if source == Source::Dcs && v["jet_data"].as_bool() == Some(false) {
        "\r\nMach/MSL: board firmware update needed. Other supported gauges remain available."
    } else { "" };
    format!("{} data stream: {}\r\nAircraft identity: {}\r\nDevice screen: {}\r\nReceived frames: {}{}",
        source.name(),state,v["aircraft"].as_str().unwrap_or("Waiting for aircraft identity"),screen,v["frames"],jet)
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
        let mut supervisor = Self {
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
        };
        supervisor.refresh_dcs_export();
        Ok(supervisor)
    }
    pub fn save(&self) -> io::Result<()> {
        let temp = self.root.join("settings.tmp");
        fs::write(&temp, serde_json::to_vec_pretty(&self.settings)?)?;
        fs::rename(temp, self.root.join("settings.json"))
    }
    fn note(&self, text: impl Into<String>) {
        if let Ok(mut m) = self.message.lock() {
            m.text = text.into();
            m.at = Some(Instant::now());
        }
    }
    pub fn status(&self) -> String {
        let m = self.message.lock().unwrap();
        let dcs = self.settings.source == Source::Dcs;
        let source_details = if dcs {
            format!("DCS export folder: {}\r\nDCS setup: {}",self.settings.dcs_saved_games.as_ref().map(|p|p.display().to_string()).unwrap_or_else(||"Not selected in this app".into()),fs::read_to_string(self.root.join("dcs-setup.txt")).unwrap_or_else(|_|"Use Set up DCS export... with DCS closed. An earlier manual export also works.".into()))
        } else { format!("Last connected simulator: {}",m.simulator.as_deref().unwrap_or("Not reported yet; start MSFS and connect")) };
        format!("Round Instruments {}\r\nSelected simulator: {}\r\nConnection: {}\r\n\r\n{}\r\nUpdated {} seconds ago\r\n\r\n{}\r\n\r\nGauge profile: {}\r\nControls: {}\r\nDevice: {}\r\n\r\nHold the device center for 1 second to select any of eight screens.\r\nTurn DEMO off for live simulator readings.\r\n{}\r\n\r\nLogs: {}",env!("CARGO_PKG_VERSION"),self.settings.source.name(),if self.settings.connect {"Automatic"}else{"Paused in tray"},m.text,m.at.map_or(0,|at|at.elapsed().as_secs()),source_details,m.profile.as_deref().unwrap_or("Default gauges; no aircraft limits"),if dcs {"Read-only (DCS controls are not enabled)"}else if self.settings.writeback {"Active gauge actions permitted"}else{"Read-only"},if self.root.join("device.json").is_file(){"Enrolled by USB identity"}else{"Select a device from the tray menu"},if dcs {"F-15C: estimated pressure altitude and reference pressure with updated DCS export and A1 firmware. Hornet: standby altitude/QNH."}else{"Only explicit Altimeter actions can change MSFS; DEMO blocks these controls."},self.root.join("logs").display())
    }
    pub fn select_source(&mut self, source: Source) -> io::Result<()> {
        let previous = self.settings.source;
        self.settings.source = source;
        if let Err(e) = self.save() { self.settings.source = previous; return Err(e); }
        self.restart();
        if let Ok(mut m) = self.message.lock() { m.simulator = None; m.profile = None; }
        self.note(format!("{} selected. Waiting for the previous connection to close.",source.name()));
        self.refresh_dcs_export();
        Ok(())
    }
    pub fn install_dcs_export(&mut self, directory: PathBuf) -> io::Result<()> {
        self.start_dcs_setup(directory, false)
    }
    fn refresh_dcs_export(&mut self) {
        if self.settings.source != Source::Dcs || self.dcs_install.is_some() { return; }
        let Some(directory) = self.settings.dcs_saved_games.clone() else { return; };
        let read_adapter = |path: &Path| {
            let file = fs::File::open(path).ok()?;
            let mut text = Vec::new();
            file.take(65_537).read_to_end(&mut text).ok()?;
            (text.len() <= 65_536).then_some(text)
        };
        let old = read_adapter(&directory.join("Scripts/RoundInstrumentsExport.lua"));
        let new = read_adapter(&self.bin.join("dcs/RoundInstrumentsExport.lua"));
        if old.zip(new).is_some_and(|(old, new)| old != new) {
            if let Err(e) = self.start_dcs_setup(directory, true) {
                self.note(format!("Could not refresh the installed DCS export: {e}"));
            }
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
        self.dcs_install_directory = Some(directory);
        self.note("Installing DCS export. Open Status for the result.");
        Ok(())
    }
    pub fn devices() -> io::Result<Vec<(String, String)>> {
        Ok(serialport::available_ports()
            .map_err(io::Error::other)?
            .into_iter()
            .filter_map(|p| match p.port_type {
                serialport::SerialPortType::UsbPort(u) if u.vid == 0x1a86 && u.pid == 0x55d3 => {
                    u.serial_number.map(|id| (p.port_name, id))
                }
                _ => None,
            })
            .collect())
    }
    pub fn enroll(&mut self, port: &str) -> io::Result<()> {
        if self.child.is_some() {
            return Err(io::Error::other(
                "Pause connection first, then choose the device.",
            ));
        }
        let matches: Vec<_> = Self::devices()?
            .into_iter()
            .filter(|(p, _)| p == port)
            .collect();
        if matches.len() != 1 {
            return Err(io::Error::other("Device unavailable or ambiguous"));
        }
        let config = serde_json::json!({"version":1,"profile":"altimeter-v1","usb_vid":0x1a86,"usb_pid":0x55d3,"usb_serial":matches[0].1});
        let temp = self.root.join("device.tmp");
        fs::write(&temp, serde_json::to_vec_pretty(&config)?)?;
        fs::rename(temp, self.root.join("device.json"))?;
        self.retry = Instant::now();
        self.note("Device selected. Waiting for simulator.");
        Ok(())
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
    pub fn tick(&mut self) {
        if let Some(install) = self.dcs_install.as_mut() {
            match install.try_wait() {
                Ok(Some(code)) => {
                    self.dcs_install = None;
                    let directory = self.dcs_install_directory.take();
                    if code.success() {
                        self.settings.dcs_saved_games = directory;
                        if let Err(e) = self.save() { self.note(format!("DCS export installed, but folder setting could not be saved: {e}")); }
                        else { self.note("DCS export ready. Enter a cockpit to load its gauges automatically."); }
                        if self.settings.source == Source::Dcs { self.restart(); }
                    } else { self.note("DCS export setup failed. Open Status for the setup report, correct the folder or close DCS, then try again."); }
                }
                Err(e) => self.note(format!("Cannot check DCS export setup: {e}")),
                Ok(None) => (),
            }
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
        if !self.root.join("device.json").is_file() {
            self.note("Select your Waveshare UART device from the tray menu.");
            self.retry = Instant::now() + Duration::from_secs(5);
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
        cmd.args(["run", "--sixpack", "--app-status", "--config"])
            .arg(self.root.join("device.json"))
            .arg("--log-dir")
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
                if self.automatic_profiles || preferred.is_some() {
                    if let Ok(mut m) = self.message.lock() {
                        m.profile = Some("Waiting for board profile confirmation".into());
                    }
                }
                self.note(format!("Connecting to {} and the enrolled device...",self.settings.source.name()));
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
                            if let Ok(mut m)=message.lock(){m.profile=Some(v["name"].as_str().unwrap_or("Default gauges; no matching aircraft profile").into());}
                        }else if v["applied"]==true {
                            if let (Some(name),Some(revision))=(v["name"].as_str(),v["revision"].as_u64()) {
                                if name.len()<=400 && !name.chars().any(char::is_control) {
                                    let scales = match (v["airspeed_max"].as_u64(),v["vsi_max"].as_u64()) {
                                        (Some(airspeed),Some(vsi))=>format!(" — {airspeed} KIAS, VSI ±{vsi} ft/min"),
                                        _=>String::new(),
                                    };
                                    if let Ok(mut m)=message.lock(){m.profile=Some(format!("{name} (revision {revision}) confirmed by board{scales}"));}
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
                        Ok(v) => connector_status(&v, source),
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
                    m.at = Some(Instant::now());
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
        Supervisor {root:root.clone(),bin:root,settings:Settings {connect:false,..Settings::default()},child:None,stop_at:None,retry:Instant::now(),failures:0,message:Arc::default(),active_profile:None,automatic_profiles:false,catalog_stamp:Vec::new(),profile_check:Instant::now(),profile_blocked:false,dcs_install:None,dcs_install_directory:None}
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
        s.settings.source=Source::Dcs;s.settings.connect=true;
        s.tick();assert!(s.running());
        s.select_source(Source::Msfs2020).unwrap();
        assert!(s.stop_at.is_some());assert!(s.root.join("stop.request").is_file());
        s.wait_stopped();assert!(!s.running());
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
        s.install_dcs_export(saved.clone()).unwrap();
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
        let mut s=Supervisor {root:root.clone(),bin:root.clone(),settings:Settings{connect:false,..Settings::default()},child:None,stop_at:None,retry:Instant::now(),failures:0,message:Arc::default(),active_profile:None,automatic_profiles:false,catalog_stamp:Vec::new(),profile_check:Instant::now(),profile_blocked:false,dcs_install:None,dcs_install_directory:None};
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
    }
    use super::*;
    #[test]
    fn settings_default_to_auto_sync_with_explicit_active_controls() {
        let s = Settings::default();
        assert!(s.connect && s.writeback);
        assert_eq!(s.version, 1);
        assert!(serde_json::from_str::<Settings>(
            r#"{"version":1,"dll":null,"connect":true,"writeback":true,"unknown":1}"#
        )
        .is_err());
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
        let mut supervisor = Supervisor {
            automatic_profiles:false,catalog_stamp:Vec::new(),
            root: root.clone(),
            bin: root.clone(),
            settings: Settings {
                dll: Some(root.join("SimConnect.dll")),
                ..Settings::default()
            },
            child: None,
            stop_at: None,
            retry: Instant::now(),
            failures: 0,
            message: Arc::default(),
            active_profile: None,
            profile_check: Instant::now(),
            profile_blocked: false,
            dcs_install: None,
            dcs_install_directory: None,
        };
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
