use connector_runtime::DeviceLink;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
const LIMIT: usize = 1024;
const TIMEOUT: Duration = Duration::from_millis(200);

type ProfileReporter = Box<dyn Fn(serde_json::Value)>;

fn report_profile(reporter: &Option<ProfileReporter>, value: serde_json::Value) {
    if let Some(report) = reporter {
        report(value);
    } else {
        println!("PROFILE {value}");
    }
}

pub fn profiled_device(
    device: Box<dyn DeviceLink>,
    catalog: Arc<aircraft_profiles::selection::Catalog>,
    reporter: Option<ProfileReporter>,
) -> io::Result<Box<dyn DeviceLink>> {
    if !catalog.manual || !catalog.profiles.is_empty() {
        if catalog.manual && catalog.profiles[0].bindings.is_none() {
            let mut device = ProfileDevice::new(device, catalog.profiles[0].clone())?;
            device.reporter = reporter;
            return Ok(Box::new(device));
        }
        let mut device = AircraftDevice::new(device, catalog);
        device.reporter = reporter;
        return Ok(Box::new(device));
    }
    Ok(device)
}

fn apply_profile(
    device: &mut impl DeviceLink,
    profile: instrument_core::gauge_profile::Profile,
    session: u64,
) -> io::Result<()> {
    let mut packet = String::new();
    profile.encode(session, &mut packet).map_err(io::Error::other)?;
    let expected = format!(
        "OK gauge_profile id={} revision={} session={session} airspeed_max={} linear={} limits={} vsi_max={}",
        profile.id, profile.revision, profile.airspeed_max, profile.linear,
        profile.limits.is_some(), profile.vsi_max
    );
    let ack = device.request(&packet)?;
    if ack != expected {
        device.abandon();
        return Err(io::Error::other(format!("Aircraft profile was not acknowledged: {ack}")));
    }
    let active = device.request("profile status")?;
    if active != expected {
        device.abandon();
        return Err(io::Error::other(format!("Board profile readback differs from the requested settings: {active}")));
    }
    Ok(())
}

/// Sends one atomic configuration after each new T2 session handshake and
/// before the session owner publishes telemetry or enables aircraft controls.
pub struct ProfileDevice<D> {
    device: D,
    profile: aircraft_profiles::Profile,
    reporter: Option<ProfileReporter>,
}
impl<D:DeviceLink> ProfileDevice<D> {
    pub fn new(device:D,profile:aircraft_profiles::Profile)->io::Result<Self> {
        profile.live()?;Ok(Self {device,profile,reporter:None})
    }
}
impl<D:DeviceLink> DeviceLink for ProfileDevice<D> {
    fn abandon(&mut self){self.device.abandon();}
    fn request(&mut self,command:&str)->io::Result<String> {
        let response=self.device.request(command)?;
        if command=="protocol capabilities" && !response.split_ascii_whitespace().any(|w|w=="gauge_config=G1") {
            self.device.abandon();return Err(io::Error::other("Firmware update required for live aircraft profiles (G1)."));
        }
        if command.starts_with("source external2 ") && response.starts_with("OK ") {
            let session=command.split_ascii_whitespace().last().and_then(|s|s.parse::<u64>().ok()).ok_or_else(||io::Error::other("Invalid session"))?;
            let profile=self.profile.live()?;
            apply_profile(&mut self.device, profile, session)?;
            report_profile(&self.reporter,serde_json::json!({"name":self.profile.name,"id":self.profile.profile_uuid,"revision":self.profile.revision,"session":session,"applied":true,"airspeed_max":profile.airspeed_max,"vsi_max":profile.vsi_max}));
        }
        Ok(response)
    }
}

pub trait Wire {
    fn send(&mut self, bytes: &[u8], deadline: Instant) -> io::Result<()>;
    fn line(&mut self, deadline: Instant) -> io::Result<Vec<u8>>;
}

/// Selects imported display profiles only after the provider identifies the
/// aircraft, and applies them before publishing the first observation.
pub struct AircraftDevice<D> {
    device:D, catalog:Arc<aircraft_profiles::selection::Catalog>,
    session:Option<u64>, capabilities:String, identity:Option<String>,
    reporter: Option<ProfileReporter>,
}
impl<D:DeviceLink> AircraftDevice<D> {
    pub fn new(device:D,catalog:impl Into<Arc<aircraft_profiles::selection::Catalog>>)->Self {
        Self{device,catalog:catalog.into(),session:None,capabilities:String::new(),identity:None,reporter:None}
    }
}
impl<D:DeviceLink> DeviceLink for AircraftDevice<D> {
    fn abandon(&mut self) {self.device.abandon();}
    fn request(&mut self,command:&str)->io::Result<String> {
        let response=self.device.request(command)?;
        if command=="protocol capabilities" {self.capabilities=response.clone();}
        if command.starts_with("source external2 ") && response.starts_with("OK ") {
            self.session=command.split_ascii_whitespace().last().and_then(|s|s.parse().ok());self.identity=None;
        }
        Ok(response)
    }
    fn select_aircraft(&mut self,identity:Option<&str>)->io::Result<bool> {
        let Some(identity)=identity else{return Ok(false);};
        if self.identity.as_deref()==Some(identity) {return Ok(true);}
        if self.identity.is_some() {return Err(io::Error::other("Aircraft changed without a fresh device session."));}
        let session=self.session.ok_or_else(||io::Error::other("Aircraft profile delivery requires a T2 session."))?;
        if let Some(p)=self.catalog.selected(identity) {
            if !self.capabilities.split_ascii_whitespace().any(|s|s=="gauge_config=G1") {
                if self.catalog.manual {
                    return Err(io::Error::other(format!("Profile '{}' requires G1 board support.",p.name)));
                }
                report_profile(&self.reporter,serde_json::json!({"session":session,"aircraft":identity,"applied":false,"name":"Default gauges; firmware does not support G1 profile settings"}));
                self.identity=Some(identity.to_owned());
                return Ok(true);
            }
            let profile=p.live()?;
            apply_profile(&mut self.device, profile, session)?;
            report_profile(&self.reporter,serde_json::json!({"name":p.name,"id":p.profile_uuid,"revision":p.revision,"session":session,"aircraft":identity,"applied":true,"airspeed_max":profile.airspeed_max,"vsi_max":profile.vsi_max}));
        }else {
            report_profile(&self.reporter,serde_json::json!({"session":session,"aircraft":identity,"applied":false,"name":"Default gauges; no matching aircraft profile"}));
        }
        self.identity=Some(identity.to_owned());Ok(true)
    }
}
pub struct TextDevice<W: Wire> {
    wire: W,
    poisoned: bool,
    restore_echo: bool,
    negotiating: bool,
}
impl<W: Wire> TextDevice<W> {
    fn new(wire: W) -> Self {
        Self {
            wire,
            poisoned: false,
            restore_echo: false,
            negotiating: true,
        }
    }
    /// Identify the board before enrolling it. Keep echo and the live source as-is.
    pub fn probe(wire: W) -> io::Result<()> {
        Self::new(wire).require_t2()
    }
    fn require_t2(&mut self) -> io::Result<()> {
        let reply = self.request("protocol capabilities")?;
        let supported = reply.strip_prefix("OK capabilities ").is_some_and(|fields| {
            fields.split_ascii_whitespace().any(|field| {
                field.strip_prefix("protocols=").is_some_and(|protocols| protocols.split(',').any(|p| p == "T2"))
            }) && fields.split_ascii_whitespace().any(|field| field == "active_only=true")
        });
        if supported {
            Ok(())
        } else {
            Err(io::Error::other("UART device did not report the Round Instruments protocol"))
        }
    }
    pub fn connect(wire: W) -> io::Result<Self> {
        Self::new(wire).negotiate_echo()
    }
    pub fn connect_verified(wire: W) -> io::Result<Self> {
        let mut device = Self::new(wire);
        device.require_t2()?;
        device.negotiate_echo()
    }
    fn negotiate_echo(mut self) -> io::Result<Self> {
        match self.request("echo status")?.as_str() {
            "OK echo=on" => {
                self.restore_echo = true;
                if self.request("echo off")? != "OK echo=off" {
                    self.poisoned = true;
                    return Err(io::Error::other("echo negotiation failed"));
                }
            }
            "OK echo=off" => (),
            _ => {
                self.poisoned = true;
                return Err(io::Error::other("unsupported device protocol"));
            }
        }
        self.negotiating = false;
        Ok(self)
    }
    fn transact(&mut self, command: &str) -> io::Result<String> {
        if self.poisoned {
            return Err(io::Error::other(
                "transport ended; reopen before further I/O",
            ));
        }
        if command.len() > simulator_link::multi::MAX_FRAME
            || !command.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        {
            return Err(io::Error::other("invalid outgoing command"));
        }
        let deadline = Instant::now() + TIMEOUT;
        self.wire
            .send(format!("{command}\n").as_bytes(), deadline)?;
        for _ in 0..64 {
            let bytes = self.wire.line(deadline)?;
            let line = match decode_line(&bytes) {
                Ok(line) => line,
                // ESP ROM startup text is 115200 baud while the application is
                // 921600. During initial echo negotiation only, bounded non-ACK
                // startup lines may be undecodable. Never relax ACK validation,
                // size/deadline bounds, or framing once a session can be active.
                Err(_)
                    if self.negotiating
                        && bytes.len() <= LIMIT
                        && bytes.ends_with(b"\n")
                        && !bytes.starts_with(b"OK ")
                        && !bytes.starts_with(b"ERR ") =>
                {
                    continue
                }
                Err(error) => return Err(error),
            };
            if line == command || line.is_empty() || line.starts_with("READY ") {
                continue;
            }
            if line.starts_with("OK ") || line.starts_with("ERR ") {
                return Ok(line.into());
            }
            // Bounded boot/diagnostic chatter never counts as acknowledgement.
        }
        Err(io::Error::other("too much unsolicited device output"))
    }
}
fn decode_line(bytes: &[u8]) -> io::Result<&str> {
    if bytes.len() > LIMIT || !bytes.ends_with(b"\n") || !bytes.is_ascii() {
        return Err(io::Error::other(format!(
            "invalid/oversized device response: length={} prefix={:02X?}",
            bytes.len(),
            &bytes[..bytes.len().min(48)]
        )));
    }
    let line = std::str::from_utf8(bytes)
        .map_err(io::Error::other)?
        .trim_end_matches(['\r', '\n']);
    if !line.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
        return Err(io::Error::other("invalid response characters"));
    }
    Ok(line)
}
impl<W: Wire> DeviceLink for TextDevice<W> {
    fn abandon(&mut self) {
        self.poisoned = true;
    }
    fn request(&mut self, command: &str) -> io::Result<String> {
        let result = self.transact(command);
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
}
impl<W: Wire> Drop for TextDevice<W> {
    fn drop(&mut self) {
        if self.restore_echo && !self.poisoned {
            let _ = self.request("echo on");
        }
    }
}

pub struct SerialWire {
    port: Box<dyn serialport::SerialPort>,
    partial: Vec<u8>,
}
impl SerialWire {
    pub fn open(port: &str) -> io::Result<Self> {
        let mut port = serialport::new(port, 921600)
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .flow_control(serialport::FlowControl::None)
            .timeout(Duration::from_millis(5))
            .dtr_on_open(false)
            .open()
            .map_err(io::Error::other)?;
        // Builder's Windows DTR operation is best-effort; check explicitly too.
        port.write_data_terminal_ready(false)
            .map_err(io::Error::other)?;
        port.write_request_to_send(false)
            .map_err(io::Error::other)?;
        Ok(Self {
            port,
            partial: Vec::with_capacity(LIMIT),
        })
    }
}
fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "device transaction deadline"))
}
impl Wire for SerialWire {
    fn send(&mut self, mut bytes: &[u8], deadline: Instant) -> io::Result<()> {
        while !bytes.is_empty() {
            remaining(deadline)?;
            match self.port.write(bytes) {
                Ok(0) => return Err(io::Error::new(io::ErrorKind::WriteZero, "serial write")),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
                Err(e) => return Err(e),
            }
        }
        // Serial flush can wait indefinitely on some OS drivers. ACK is the
        // completion signal; every read/write here has a configured timeout.
        Ok(())
    }
    fn line(&mut self, deadline: Instant) -> io::Result<Vec<u8>> {
        loop {
            remaining(deadline)?;
            if let Some(i) = self.partial.iter().position(|b| *b == b'\n') {
                return Ok(self.partial.drain(..=i).collect());
            }
            if self.partial.len() == LIMIT {
                return Err(io::Error::other("serial line too long"));
            }
            let mut bytes = [0; 512];
            let count = (self.port.bytes_to_read().map_err(io::Error::other)? as usize)
                .max(1)
                .min(bytes.len())
                .min(LIMIT - self.partial.len());
            match self.port.read(&mut bytes[..count]) {
                Ok(n) => self.partial.extend_from_slice(&bytes[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e),
            }
        }
    }
}

pub struct DesktopWire {
    child: Child,
    input: ChildStdin,
    lines: Receiver<io::Result<Vec<u8>>>,
}
impl DesktopWire {
    pub fn open(executable: &Path) -> io::Result<Self> {
        let mut child = Command::new(executable)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("child stdin missing"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("child stdout missing"))?;
        let (tx, lines) = mpsc::sync_channel(16);
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = Vec::with_capacity(LIMIT);
                let result = reader
                    .by_ref()
                    .take((LIMIT + 1) as u64)
                    .read_until(b'\n', &mut line)
                    .and_then(|n| {
                        if n == 0 {
                            Err(io::Error::new(
                                io::ErrorKind::UnexpectedEof,
                                "desktop stopped",
                            ))
                        } else {
                            decode_line(&line).map(|_| line.clone())
                        }
                    });
                let failed = result.is_err();
                if tx.send(result).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            input,
            lines,
        })
    }
}
impl Wire for DesktopWire {
    fn send(&mut self, bytes: &[u8], deadline: Instant) -> io::Result<()> {
        remaining(deadline)?;
        // Developer-only child process: one <=257-byte command fits its pipe.
        self.input.write_all(bytes)?;
        self.input.flush()
    }
    fn line(&mut self, deadline: Instant) -> io::Result<Vec<u8>> {
        self.lines
            .recv_timeout(remaining(deadline)?)
            .map_err(|e| io::Error::new(io::ErrorKind::TimedOut, e))?
    }
}
impl Drop for DesktopWire {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn automatic_profiles_wait_for_identity_check_capabilities_and_reset_on_new_sessions() {
        struct Device {app:instrument_core::App}
        impl DeviceLink for Device {
            fn request(&mut self,c:&str)->io::Result<String> {
                Ok(text_cli::execute(&mut self.app,text_cli::parse(c),0).as_str().trim().replace(" jet_data=J1",""))
            }
        }
        let mut p=aircraft_profiles::Profile::f15c(instrument_core::device::Uuid::v4([1;16]));p.revision=1;
        let mut app=instrument_core::App::new();app.tick(0);
        let catalog=aircraft_profiles::selection::Catalog::new(vec![p.clone()],false).unwrap();
        let mut d=AircraftDevice::new(Device{app},catalog);
        d.request("protocol capabilities").unwrap();d.request("source external2 synthetic 7").unwrap();
        assert!(d.device.app.gauge_profile().is_none());
        assert!(!d.select_aircraft(None).unwrap());
        d.select_aircraft(Some("F-15C")).unwrap();assert_eq!(d.device.app.gauge_profile(),Some(p.live().unwrap()));
        assert!(d.select_aircraft(Some("Other aircraft")).is_err());
        d.request("source external2 synthetic 8").unwrap();d.select_aircraft(Some("Other aircraft")).unwrap();
        assert!(d.device.app.gauge_profile().is_none());
    }
    #[test]
    fn profile_is_acknowledged_for_each_new_session_and_wrong_revision_fails_closed() {
        use super::*;
        struct Device {app:instrument_core::App,bad:bool,stale_readback:bool,abandoned:bool}
        impl DeviceLink for Device {
            fn request(&mut self,c:&str)->io::Result<String> {
                let r=text_cli::execute(&mut self.app,text_cli::parse(c),0).as_str().trim().to_string();
                Ok(if self.bad && c.starts_with("G1 ") {r.replace("revision=1","revision=99")}
                   else if self.stale_readback && c == "profile status" {"OK gauge_profile id=none".into()}
                   else {r})
            }
            fn abandon(&mut self){self.abandoned=true;}
        }
        let mut profile=aircraft_profiles::Profile::new(instrument_core::device::Uuid::parse("00000000-0000-4000-8000-000000000001").unwrap());
        profile.aircraft.package="fixture".into();profile.aircraft.variant="fixture".into();profile.revision=1;
        let mut app=instrument_core::App::new();app.tick(0);
        let mut d=ProfileDevice::new(Device{app,bad:false,stale_readback:false,abandoned:false},profile.clone()).unwrap();
        d.request("protocol capabilities").unwrap();
        for session in [10,11] {
            d.request(&format!("source external2 synthetic {session}")).unwrap();
            assert_eq!(d.device.app.gauge_profile(),Some(profile.live().unwrap()));
            assert!(d.device.app.control_request().is_none());
        }
        d.device.stale_readback=true;
        assert!(d.request("source external2 synthetic 12").unwrap_err().to_string().contains("readback"));
        assert!(d.device.abandoned);
        d.device.stale_readback=false;d.device.bad=true;
        assert!(d.request("source external2 synthetic 13").is_err());
    }
    use super::*;
    use std::{cell::Cell, collections::VecDeque, rc::Rc};
    struct Fake {
        lines: VecDeque<io::Result<Vec<u8>>>,
        writes: Rc<Cell<usize>>,
    }
    impl Wire for Fake {
        fn send(&mut self, _: &[u8], _: Instant) -> io::Result<()> {
            self.writes.set(self.writes.get() + 1);
            Ok(())
        }
        fn line(&mut self, _: Instant) -> io::Result<Vec<u8>> {
            self.lines.pop_front().unwrap()
        }
    }
    #[test]
    fn timeout_poisoning_forbids_late_reply_and_echo_restore() {
        let writes = Rc::new(Cell::new(0));
        let wire = Fake {
            writes: writes.clone(),
            lines: [
                Ok(b"OK echo=on\n".to_vec()),
                Ok(b"OK echo=off\n".to_vec()),
                Err(io::ErrorKind::TimedOut.into()),
                Ok(b"OK late\n".to_vec()),
            ]
            .into(),
        };
        let mut device = TextDevice::connect(wire).unwrap();
        assert!(device.request("status").is_err());
        assert!(device.request("status").is_err());
        drop(device);
        assert_eq!(writes.get(), 3);
    }
    #[test]
    fn probe_confirms_t2_without_changing_echo_or_source() {
        for (reply, expected) in [
            ("OK capabilities protocols=T1,T2 active_only=true\n", true),
            ("OK capabilities protocols=T1 active_only=true\n", false),
            ("OK echo=on\n", false),
        ] {
            let writes = Rc::new(Cell::new(0));
            let wire = Fake {
                writes: writes.clone(),
                lines: [
                    Ok(b"protocol capabilities\n".to_vec()),
                    Ok(reply.as_bytes().to_vec()),
                ].into(),
            };
            assert_eq!(TextDevice::probe(wire).is_ok(), expected);
            assert_eq!(writes.get(), 1);
        }
    }
    #[test]
    fn response_framing_rejects_truncation_and_non_ascii() {
        for line in [b"OK x".as_slice(), b"OK \xff\n", b"OK x\nOK y\n"] {
            assert!(decode_line(line).is_err());
        }
        assert!(decode_line(&vec![b'x'; LIMIT + 1]).is_err());
        assert_eq!(decode_line(b"OK echo=off\r\n").unwrap(), "OK echo=off");
    }
    #[test]
    fn startup_noise_is_bounded_and_never_relaxes_active_ack_validation() {
        let writes = Rc::new(Cell::new(0));
        let wire = Fake {
            writes: writes.clone(),
            lines: [
                Ok(b"\xff\x80rom\n".to_vec()),
                Ok(b"OK echo=off\n".to_vec()),
                Ok(b"\xff\x80reset\n".to_vec()),
            ]
            .into(),
        };
        let mut device = TextDevice::connect(wire).unwrap();
        assert!(device.request("source status").is_err());
        assert!(device.request("source status").is_err());
        assert_eq!(writes.get(), 2);
        let wire = Fake {
            writes,
            lines: [Ok(b"OK echo=\xff\n".to_vec())].into(),
        };
        assert!(TextDevice::connect(wire).is_err());
    }
}
