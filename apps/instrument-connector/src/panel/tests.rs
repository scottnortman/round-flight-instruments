use super::*;
use aircraft_profiles::Simulator;
use instrument_core::App;
use sim_bridge::{Capabilities, Observation, RecoveryReason, SIX_PACK_READINGS};
use simulator_link::{
    measurements::{Measurement, Measurements, Quantity, Value as Reading},
    multi::Frame,
};

struct Flight {
    name: &'static str,
    last: Option<u64>,
    disconnect: Arc<AtomicBool>,
    open: Arc<AtomicU64>,
}

impl Flight {
    fn new(name: &'static str, disconnect: Arc<AtomicBool>, open: Arc<AtomicU64>) -> Self {
        assert_eq!(open.fetch_add(1, Ordering::SeqCst), 0);
        Self {
            name,
            last: None,
            disconnect,
            open,
        }
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.open.fetch_sub(1, Ordering::SeqCst);
    }
}

impl SimulatorProvider for Flight {
    fn kind(&self) -> Provider {
        Provider::Dcs
    }

    fn capabilities(&self) -> Capabilities<'_> {
        Capabilities {
            readings: SIX_PACK_READINGS,
            controls: &[],
        }
    }

    fn aircraft_identity(&self) -> Option<&str> {
        Some(self.name)
    }

    fn poll(&mut self, now_ms: u64) -> Option<Observation> {
        if self.last.is_some_and(|last| now_ms - last < 20) {
            return None;
        }
        self.last = Some(now_ms);
        let mut measurements = Measurements::new();
        let state = if self.disconnect.load(Ordering::Acquire) {
            Lifecycle::Disconnected
        } else {
            for (quantity, value) in [
                (Quantity::IndicatedAltitudeFt, 4000.),
                (Quantity::PressureAltitudeFt, 3900.),
                (Quantity::BarometerInHg, 29.92),
                (Quantity::PitchDeg, 4.),
                (Quantity::RollDeg, -5.),
                (Quantity::IndicatedAirspeedKt, 158.),
                (Quantity::MagneticHeadingDeg, 270.),
                (Quantity::VerticalSpeedFpm, -220.),
                (Quantity::TurnRateDps, -3.),
                (Quantity::SlipBall, 0.3),
            ] {
                measurements
                    .push(Measurement {
                        key: Key::primary(quantity),
                        value: Reading::Valid(value),
                        age_ms: 0,
                    })
                    .unwrap();
            }
            Lifecycle::Running
        };
        Some(Observation {
            at_ms: now_ms,
            state,
            measurements,
        })
    }

    fn recovery_reason(&self) -> Option<RecoveryReason> {
        Some(RecoveryReason::SessionChanged)
    }
}

#[derive(Clone, Copy)]
struct Acknowledged {
    port: u8,
    session: u64,
    instrument: Instrument,
    scale: Option<u16>,
    phase: Lifecycle,
}

struct Bench {
    ports: Mutex<Vec<Candidate>>,
    acknowledgements: Mutex<Vec<Acknowledged>>,
    stall: AtomicBool,
    stalled: AtomicBool,
}

struct Board {
    app: App,
    clock: Instant,
    bench: Arc<Bench>,
    port: u8,
    slot: usize,
}

impl DeviceLink for Board {
    fn request(&mut self, command: &str) -> io::Result<String> {
        let telemetry = Frame::decode(command).ok();
        if self.port == 6 && telemetry.is_some() && self.bench.stall.swap(false, Ordering::AcqRel) {
            self.bench.stalled.store(true, Ordering::Release);
            thread::sleep(Duration::from_millis(450));
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "fixture gauge unplugged",
            ));
        }
        if command == "device info" {
            return Ok(format!(
                "OK device firmware=fixture uuid={} identity_persisted=true",
                Uuid::v4([u8::try_from(self.slot).unwrap(); 16])
            ));
        }
        let now = self.clock.elapsed().as_millis() as u64;
        self.app.tick(now);
        let reply = text_cli::execute(&mut self.app, text_cli::parse(command), now);
        let reply = reply.as_str().trim();
        if let Some(frame) = telemetry.filter(|_| reply.starts_with("OK telemetry ")) {
            if frame.state == Lifecycle::Running {
                assert_eq!(
                    frame
                        .measurements
                        .get(Key::primary(Quantity::SlipBall))
                        .unwrap()
                        .value,
                    Reading::Valid(0.3)
                );
            }
            let instrument = Instrument::parse(attribute(reply, "instrument").unwrap()).unwrap();
            self.bench
                .acknowledgements
                .lock()
                .unwrap()
                .push(Acknowledged {
                    port: self.port,
                    session: frame.session,
                    instrument,
                    scale: self.app.gauge_profile().map(|profile| profile.airspeed_max),
                    phase: frame.state,
                });
        }
        Ok(reply.to_owned())
    }
}

fn candidate(port: u8, slot: u8) -> Candidate {
    Candidate {
        port: format!("COM{port}"),
        serial: Some(format!("BOARD{slot}")),
    }
}

fn until(description: &str, mut satisfies: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !satisfies() {
        assert!(Instant::now() < end, "timed out waiting for {description}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn six_gauges_share_one_source_and_keep_running_on_usb_failure() {
    let bench = Arc::new(Bench {
        ports: Mutex::new((1..=6).map(|n| candidate(n, n)).collect()),
        acknowledgements: Mutex::default(),
        stall: AtomicBool::new(false),
        stalled: AtomicBool::new(false),
    });
    let stop = Arc::new(AtomicBool::new(false));
    let disconnect = Arc::new(AtomicBool::new(false));
    let source_count = Arc::new(AtomicU64::new(0));
    let first = Flight::new("F-5E-3", disconnect.clone(), source_count.clone());
    let mut recovered = 0;
    let mut factory = || -> io::Result<Box<dyn SimulatorProvider>> {
        recovered += 1;
        Ok(Box::new(Flight::new(
            "F-4E-45MC",
            Arc::default(),
            source_count.clone(),
        )))
    };
    let discovery = bench.clone();
    let mut discover = move || Ok(discovery.ports.lock().unwrap().clone());
    let fixtures = bench.clone();
    let open = move |target: &Candidate| -> io::Result<Box<dyn DeviceLink>> {
        let port = target.port[3..].parse::<u8>().unwrap();
        let slot = target.serial.as_ref().unwrap()[5..]
            .parse::<usize>()
            .unwrap()
            - 1;
        let mut app = App::new();
        app.apply(instrument_core::Command::Select(Instrument::ALL[slot]))
            .unwrap();
        Ok(Box::new(Board {
            app,
            clock: Instant::now(),
            bench: fixtures.clone(),
            port,
            slot,
        }))
    };

    let monitor = bench.clone();
    let end = stop.clone();
    let exercise = thread::spawn(move || {
        let running = |port, scale| -> Vec<Acknowledged> {
            monitor
                .acknowledgements
                .lock()
                .unwrap()
                .iter()
                .copied()
                .filter(|event| {
                    event.port == port
                        && event.scale == Some(scale)
                        && event.phase == Lifecycle::Running
                })
                .collect()
        };
        until("the six stock faces to receive the Tiger profile", || {
            (1..=6).all(|port| running(port, 850).len() >= 3)
        });
        let sessions: Vec<_> = (1..=6)
            .map(|port| {
                let event = running(port, 850)[0];
                assert_eq!(event.instrument, Instrument::ALL[usize::from(port) - 1]);
                event.session
            })
            .collect();
        assert_eq!(
            sessions
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            6
        );

        monitor.stall.store(true, Ordering::Release);
        until("a blocked gauge transaction", || {
            monitor.stalled.load(Ordering::Acquire)
        });
        let before = running(1, 850).len();
        thread::sleep(Duration::from_millis(200));
        assert!(
            running(1, 850).len() >= before + 2,
            "a slow gauge stalled the panel"
        );
        {
            let mut ports = monitor.ports.lock().unwrap();
            ports[5] = candidate(42, 6);
            ports.push(candidate(7, 7));
        }
        until("the renumbered gauge and seventh gauge", || {
            running(42, 850).len() >= 3 && running(7, 850).len() >= 3
        });
        assert_ne!(running(42, 850)[0].session, sessions[5]);
        assert_eq!(running(42, 850)[0].instrument, Instrument::Vsi);
        assert_eq!(running(7, 850)[0].instrument, Instrument::Consolidated);
        for (port, session) in (1..=5).zip(&sessions) {
            assert!(running(port, 850)
                .iter()
                .all(|event| event.session == *session));
        }

        disconnect.store(true, Ordering::Release);
        until(
            "a new simulator epoch and readback on all seven gauges",
            || {
                [1, 2, 3, 4, 5, 7, 42]
                    .into_iter()
                    .all(|port| running(port, 1000).len() >= 3)
            },
        );
        assert_ne!(running(1, 1000)[0].session, sessions[0]);
        end.store(true, Ordering::Release);
    });
    let folder = std::env::temp_dir().join(format!(
        "rfi-panel-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut log = Log::open(&folder, 100).unwrap();
    let catalog = Arc::new(Catalog::automatic(Vec::new(), Simulator::Dcs, None).unwrap());
    let report = run(
        Box::new(first),
        catalog,
        100,
        Options {
            app_status: false,
            multi: true,
            writeback: false,
            diagnostics: false,
            frame_timing: false,
            hardware: true,
            duration: Some(12),
        },
        Environment {
            discover: &mut discover,
            open: &open,
            stop: &stop,
            log: &log,
        },
        &mut factory,
    )
    .unwrap();
    exercise.join().unwrap();
    assert_eq!(report["end"], "stopped");
    assert_eq!(report["panel"]["live_gauges"], 7);
    assert_eq!(report["panel"]["confirmed_gauges"], 7);
    assert_eq!(recovered, 1);
    assert_eq!(source_count.load(Ordering::SeqCst), 0);
    log.finish().unwrap();
    drop(log);
    std::fs::remove_dir_all(folder).unwrap();
}
