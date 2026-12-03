//! USB panel supervisor. Only the source loop touches the simulator; one
//! worker per gauge owns its serial port, session and profile acknowledgements.
use crate::{
    config::{self, Candidate},
    logging::Log,
    panel_source::{ControlJob, Controls, Feed, GaugeSource},
    runner::{self, Options},
    transport::{self, SerialWire, TextDevice},
};
use aircraft_profiles::selection::Catalog;
use connector_runtime::{attribute, Clock, DeviceLink, MonotonicClock, RetryDelay, Session, State};
use instrument_core::{device::Uuid, Instrument};
use serde_json::{json, Value};
use sim_bridge::SimulatorProvider;
use simulator_link::{measurements::Key, Lifecycle, Provider};
use std::{
    io,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender},
        Arc, Mutex,
    },
    thread::{self, ScopedJoinHandle},
    time::{Duration, Instant},
};

const MAX_GAUGES: usize = 16;
const SCAN_INTERVAL: Duration = Duration::from_millis(500);
const STATUS_INTERVAL: Duration = Duration::from_secs(1);
type OpenGauge = dyn Fn(&Candidate) -> io::Result<Box<dyn DeviceLink>> + Sync;

pub struct Environment<'a> {
    pub discover: &'a mut (dyn FnMut() -> io::Result<Vec<Candidate>> + Send),
    pub open: &'a OpenGauge,
    pub stop: &'a AtomicBool,
    pub log: &'a Log,
}

pub fn open_serial(target: &Candidate) -> io::Result<Box<dyn DeviceLink>> {
    if !config::panel_candidates(config::candidates()?).contains(target) {
        return Err(io::Error::other("USB port identity changed"));
    }
    Ok(Box::new(TextDevice::connect_verified(SerialWire::open(
        &target.port,
    )?)?))
}

#[derive(Default)]
struct GaugeStatus {
    port: String,
    uuid: Option<Uuid>,
    instrument: Option<Instrument>,
    epoch: u64,
    linked: bool,
    last_frame: Option<Instant>,
    phase: Option<Lifecycle>,
    profile: Option<Value>,
    frames: u64,
    error: Option<String>,
}

impl GaugeStatus {
    fn live(&self, now: Instant, current: bool) -> bool {
        current
            && self.linked
            && self.phase == Some(Lifecycle::Running)
            && self
                .last_frame
                .is_some_and(|at| now.duration_since(at) < STATUS_INTERVAL)
    }

    fn state(&self, now: Instant, current: bool) -> &'static str {
        if self.live(now, current) {
            "running"
        } else if current && self.linked && self.phase == Some(Lifecycle::Paused) {
            "paused"
        } else if self.linked {
            "waiting"
        } else if self.error.is_some() {
            "reconnecting"
        } else {
            "connecting"
        }
    }
}

struct Worker<'a> {
    target: Candidate,
    status: Arc<Mutex<GaugeStatus>>,
    cancel: Arc<AtomicBool>,
    thread: ScopedJoinHandle<'a, ()>,
}

struct DeviceContext<'a> {
    feed: Arc<Mutex<Feed>>,
    catalog: Arc<Catalog>,
    readings: Arc<[Key]>,
    kind: Provider,
    command: Option<SyncSender<ControlJob>>,
    clock: MonotonicClock,
    next_session: AtomicU64,
    options: &'a Options,
    log: &'a Log,
    open: &'a OpenGauge,
}

impl DeviceContext<'_> {
    fn run_gauge(
        &self,
        status: Arc<Mutex<GaugeStatus>>,
        cancel: Arc<AtomicBool>,
        target: Candidate,
    ) {
        let mut retry = RetryDelay::default();
        while !cancel.load(Ordering::Acquire) {
            let epoch = {
                let feed = self.feed.lock().unwrap();
                feed.active.then_some(feed.epoch)
            };
            let Some(epoch) = epoch else {
                thread::sleep(Duration::from_millis(20));
                continue;
            };
            {
                let mut state = status.lock().unwrap();
                state.error = None;
                state.profile = None;
                state.phase = None;
                state.last_frame = None;
            }
            let result = self.stream_gauge(&target, epoch, &status, &cancel);
            {
                let mut state = status.lock().unwrap();
                state.linked = false;
                state.error = result.as_ref().err().map(ToString::to_string);
            }
            if let Err(error) = result {
                let _ = self.log.record(json!({"gauge_error":{
                    "port":target.port,"serial":target.serial,"error":error.to_string()
                }}));
                let deadline = Instant::now() + Duration::from_millis(retry.next_ms());
                while Instant::now() < deadline && !cancel.load(Ordering::Acquire) {
                    thread::sleep(Duration::from_millis(20));
                }
            } else {
                retry = RetryDelay::default();
            }
        }
    }

    fn stream_gauge(
        &self,
        target: &Candidate,
        epoch: u64,
        status: &Arc<Mutex<GaugeStatus>>,
        cancel: &Arc<AtomicBool>,
    ) -> io::Result<()> {
        let port = &target.port;
        let mut device = (self.open)(target)?;
        let info = device.request("device info")?;
        let uuid = info
            .starts_with("OK device ")
            .then(|| attribute(&info, "uuid").ok().and_then(Uuid::parse))
            .flatten();
        if cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        {
            let feed = self.feed.lock().unwrap();
            if !feed.active || feed.epoch != epoch {
                return Ok(());
            }
        }
        let report = status.clone();
        let device = transport::profiled_device(
            device,
            self.catalog.clone(),
            Some(Box::new(move |profile| {
                report.lock().unwrap().profile = Some(profile)
            })),
        )?;
        let source = GaugeSource::new(
            self.feed.clone(),
            self.kind,
            self.readings.clone(),
            epoch,
            self.command.clone(),
            cancel.clone(),
        );
        let id = self
            .next_session
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| io::Error::other("Gauge session IDs exhausted"))?;
        let mut session = Session::open_profile(
            Box::new(source),
            device,
            self.clock.clone(),
            id,
            self.command.is_some(),
            true,
        )?;
        {
            let mut status = status.lock().unwrap();
            status.linked = true;
            status.uuid = uuid;
            status.epoch = epoch;
        }
        let result = (|| -> io::Result<()> {
            self.log.record(json!({"gauge_connected":{
                "port":port,"serial":target.serial,"uuid":uuid.map(|id|id.to_string()),
                "session":id,"source_epoch":epoch
            }}))?;
            let interval = Duration::from_millis(if self.options.diagnostics { 100 } else { 250 });
            let mut record_at = Instant::now();
            let mut diagnostic_at = Instant::now() + STATUS_INTERVAL;
            while !cancel.load(Ordering::Acquire) {
                let tick = session.poll()?;
                if let Some((frame, ack)) = tick.telemetry {
                    let now = Instant::now();
                    let phase = frame
                        .split_ascii_whitespace()
                        .nth(4)
                        .and_then(Lifecycle::parse);
                    let instrument = attribute(&ack, "instrument")
                        .ok()
                        .and_then(Instrument::parse);
                    let changed = {
                        let mut status = status.lock().unwrap();
                        let changed = status.phase != phase || status.instrument != instrument;
                        status.phase = phase;
                        status.instrument = instrument;
                        status.last_frame = Some(now);
                        status.frames += 1;
                        changed
                    };
                    if changed || now >= record_at {
                        self.log
                            .record(json!({"port":port,"elapsed_ms":self.clock.now_ms(),
                            "frame":frame,"ack":ack}))?;
                        record_at = now + interval;
                    }
                }
                for (request, result) in tick.controls {
                    self.log
                        .record(json!({"port":port,"control_request":request,"result":result}))?;
                }
                if session.state() == State::Disconnected {
                    return Ok(());
                }
                if (self.options.diagnostics || self.options.frame_timing)
                    && Instant::now() >= diagnostic_at
                {
                    let display = session.display_status(self.options.frame_timing)?;
                    self.log
                        .record(json!({"diagnostic":{"port":port,"display":display}}))?;
                    diagnostic_at = Instant::now() + STATUS_INTERVAL;
                }
                thread::sleep(Duration::from_millis(2));
            }
            Ok(())
        })();
        if session.state() == State::Active {
            let _ = session.stop();
        }
        result
    }
}

/// Set updates are independent of the simulator stream. A departing worker
/// keeps its lookup slot until it drops the port, including during renumbering.
fn scan<'scope>(
    scope: &'scope thread::Scope<'scope, '_>,
    devices: &'scope DeviceContext<'_>,
    workers: &mut Vec<Worker<'scope>>,
    mut ports: Vec<Candidate>,
) -> usize {
    let extra = ports.len().saturating_sub(MAX_GAUGES);
    ports.truncate(MAX_GAUGES);
    for worker in workers.iter() {
        if !ports.contains(&worker.target) {
            worker.cancel.store(true, Ordering::Release);
        }
    }
    workers.retain(|worker| !worker.thread.is_finished());
    for target in ports {
        if workers.len() == MAX_GAUGES
            || workers.iter().any(|worker| {
                worker.target.serial == target.serial
                    || worker.target.port.eq_ignore_ascii_case(&target.port)
            })
        {
            continue;
        }
        let status = Arc::new(Mutex::new(GaugeStatus {
            port: target.port.clone(),
            ..GaugeStatus::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let (task_target, task_status, task_cancel) =
            (target.clone(), status.clone(), cancel.clone());
        let thread = scope.spawn(move || devices.run_gauge(task_status, task_cancel, task_target));
        workers.push(Worker {
            target,
            status,
            cancel,
            thread,
        });
    }
    extra
}

fn status(workers: &[Worker<'_>], context: &DeviceContext<'_>, ignored: usize) -> Value {
    let now = Instant::now();
    let (sample, epoch, active) = {
        let feed = context.feed.lock().unwrap();
        (feed.latest.clone(), feed.epoch, feed.active)
    };
    let aircraft = sample.as_ref().and_then(|s| s.aircraft.as_deref());
    let mut connected = 0;
    let mut live = 0;
    let mut confirmed = 0;
    let mut standard = 0;
    let mut frames = 0u64;
    let mut profile = Value::Null;
    let gauges: Vec<_> = workers.iter()
        .filter(|worker| !worker.cancel.load(Ordering::Acquire))
        .map(|worker| {
            let state = worker.status.lock().unwrap();
            let current_epoch = active && state.epoch == epoch;
            let is_live = state.live(now, current_epoch);
            connected += usize::from(state.linked);
            live += usize::from(is_live);
            frames = frames.saturating_add(state.frames);
            let current = (state.linked && current_epoch).then_some(state.profile.as_ref()).flatten()
                .filter(|p| p["aircraft"].as_str().is_none_or(|name| Some(name) == aircraft));
            let applied = current.and_then(|value| value["applied"].as_bool());
            if applied == Some(true) {
                confirmed += 1;
                if profile.is_null() { profile = current.unwrap().clone(); }
            }
            let uses_standard = applied == Some(false)
                || (state.linked && context.catalog.manual && context.catalog.profiles.is_empty());
            standard += usize::from(uses_standard);
            json!({"port":state.port,"uuid":state.uuid.map(|id|id.to_string()),
                "instrument":state.instrument.map(Instrument::name),"state":state.state(now,current_epoch),
                "profile":if uses_standard { "standard" } else if applied == Some(true) { "confirmed" } else { "waiting" },
                "frames":state.frames})
        }).collect();
    let phase = if live > 0 {
        "running"
    } else if sample
        .as_ref()
        .is_some_and(|s| s.observation.state == Lifecycle::Paused)
    {
        "paused"
    } else if context.kind == Provider::Dcs && sample.is_none() {
        "waiting_for_export"
    } else {
        "waiting"
    };
    json!({"source":context.kind.name(),"state":phase,"aircraft":aircraft,"frames":frames,
        "writeback":context.command.is_some(),"gauges":gauges,"connected_gauges":connected,
        "live_gauges":live,"confirmed_gauges":confirmed,"standard_gauges":standard,
        "active_profile":profile,"ignored_gauges":ignored})
}

pub fn run(
    mut initial: Box<dyn SimulatorProvider>,
    catalog: Arc<Catalog>,
    initial_id: u64,
    options: Options,
    environment: Environment<'_>,
    factory: &mut dyn FnMut() -> io::Result<Box<dyn SimulatorProvider>>,
) -> io::Result<Value> {
    let Environment {
        discover,
        open,
        stop,
        log,
    } = environment;
    let started = Instant::now();
    let (tx, rx) = mpsc::sync_channel(MAX_GAUGES);
    let mut controls = Controls::new(initial_id, rx, options.writeback);
    controls.open(initial.as_mut())?;
    let context = DeviceContext {
        feed: Arc::default(),
        catalog,
        readings: Arc::from(initial.capabilities().readings),
        kind: initial.kind(),
        command: options.writeback.then_some(tx),
        clock: MonotonicClock::default(),
        next_session: AtomicU64::new(
            initial_id
                .checked_add(1)
                .ok_or_else(|| io::Error::other("Gauge session IDs exhausted"))?,
        ),
        options: &options,
        log,
        open,
    };
    context.feed.lock().unwrap().open();
    let scans = Mutex::new(None);
    let stop_scan = AtomicBool::new(false);
    thread::scope(|scope| {
        let scanner = scope.spawn(|| {
            while !stop_scan.load(Ordering::Acquire) {
                let found = discover().map(config::panel_candidates);
                *scans.lock().unwrap() = Some(found);
                thread::park_timeout(SCAN_INTERVAL);
            }
        });
        let mut workers = Vec::new();
        let mut status_at = started;
        let mut ignored = 0;
        let mut retry = RetryDelay::default();
        let mut retry_at = started;
        let mut source = Some(initial);
        let result = (|| {
            while !runner::stopped(stop, started, options.duration) {
                let now = Instant::now();
                let scan_result = scans.lock().unwrap().take();
                if let Some(scan_result) = scan_result {
                    match scan_result {
                        Ok(ports) => ignored = scan(scope, &context, &mut workers, ports),
                        Err(error) => log.record(json!({"usb_scan_error":error.to_string()}))?,
                    }
                }
                if let Some(provider) = source.as_deref_mut() {
                    let observation = provider.poll(context.clock.now_ms());
                    if observation.is_some_and(|o| o.state == Lifecycle::Disconnected) {
                        let reason = provider.recovery_reason();
                        context.feed.lock().unwrap().close();
                        controls.close();
                        log.record(json!({"source_disconnected":{"reason":reason.map(|r|format!("{r:?}"))}}))?;
                        if reason.is_none() {
                            if context.kind == Provider::Msfs2020 {
                                return Err(io::Error::other(
                                    "MSFS panel session ended; see simulator diagnostics",
                                ));
                            }
                            break;
                        }
                        // Release the old SDK/socket before asking the factory for another.
                        source = None;
                        retry = RetryDelay::default();
                        retry_at = now + Duration::from_millis(retry.next_ms());
                    } else {
                        let (epoch, revision) = {
                            let mut feed = context.feed.lock().unwrap();
                            if let Some(observation) = observation {
                                feed.publish(observation, provider.aircraft_identity());
                            }
                            (feed.epoch, feed.revision())
                        };
                        controls.update(provider, epoch, revision, &context.clock);
                    }
                } else {
                    controls.reject_queued();
                    if now >= retry_at {
                        match factory() {
                            Ok(mut next) => {
                                if next.kind() != context.kind
                                    || next.capabilities().readings != context.readings.as_ref()
                                {
                                    return Err(io::Error::other(
                                        "Recovered source capabilities changed",
                                    ));
                                }
                                controls.open(next.as_mut())?;
                                context.feed.lock().unwrap().open();
                                source = Some(next);
                            }
                            Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                                retry_at = now + Duration::from_millis(retry.next_ms());
                            }
                            Err(error) => return Err(error),
                        }
                    }
                }
                if now >= status_at {
                    let state = status(&workers, &context, ignored);
                    if options.app_status {
                        println!("STATUS {state}");
                    }
                    log.record(json!({"panel_status":state}))?;
                    status_at = now + STATUS_INTERVAL;
                }
                log.check()?;
                thread::sleep(Duration::from_millis(1));
            }
            let state = status(&workers, &context, ignored);
            Ok(
                json!({"end":if runner::stopped(stop, started, options.duration) {
                "stopped"
            } else { "source_disconnected" },"panel":state}),
            )
        })();
        stop_scan.store(true, Ordering::Release);
        scanner.thread().unpark();
        context.feed.lock().unwrap().close();
        for worker in &workers {
            worker.cancel.store(true, Ordering::Release);
        }
        result
    })
}

#[cfg(test)]
mod tests;
