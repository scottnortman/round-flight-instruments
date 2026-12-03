//! Application supervisor. Recovery reuses the healthy device handle but never
//! the old SDK connection, session identity, pending writes or cached values.
//! The user's configured communication direction persists across switches.
use crate::logging::Log;
use connector_runtime::{DeviceLink, MonotonicClock, RetryDelay, Session, State, Statistics, Tick};
use serde_json::{json, Value};
use sim_bridge::SimulatorProvider;
use simulator_link::{Datum, Frame, Lifecycle};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub struct Options {
    pub app_status: bool,
    pub multi: bool,
    pub writeback: bool,
    pub diagnostics: bool,
    pub frame_timing: bool,
    pub hardware: bool,
    pub duration: Option<u64>,
}
pub(crate) fn stopped(stop: &AtomicBool, start: Instant, duration: Option<u64>) -> bool {
    stop.load(Ordering::Acquire)
        || duration.is_some_and(|s| start.elapsed() >= Duration::from_secs(s))
}
fn wait(
    delay: u64,
    stop: &AtomicBool,
    start: Instant,
    duration: Option<u64>,
    log: &Log,
) -> io::Result<bool> {
    let deadline = Instant::now() + Duration::from_millis(delay);
    while Instant::now() < deadline {
        if stopped(stop, start, duration) {
            return Ok(false);
        }
        log.check()?;
        std::thread::sleep(
            Duration::from_millis(25).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
    Ok(!stopped(stop, start, duration))
}
fn accumulate(total: &mut Statistics, part: Statistics) {
    total.frames = total.frames.saturating_add(part.frames);
    total.max_ack_ms = total.max_ack_ms.max(part.max_ack_ms);
    total.max_sample_gap_ms = total.max_sample_gap_ms.max(part.max_sample_gap_ms);
}
pub fn run(
    provider: Box<dyn SimulatorProvider>,
    device: Box<dyn DeviceLink>,
    initial_id: u64,
    options: Options,
    stop: &AtomicBool,
    log: &Log,
    factory: &mut dyn FnMut() -> io::Result<Box<dyn SimulatorProvider>>,
) -> io::Result<Value> {
    let kind = provider.kind().name();
    let profile = if options.multi {
        "sixpack-v2"
    } else {
        "altimeter-v1"
    };
    let mut session = Some(Session::open_profile(
        provider,
        device,
        MonotonicClock::default(),
        initial_id,
        options.writeback,
        options.multi,
    )?);
    let start = Instant::now();
    let mut diagnostic = start;
    let mut app_update = start;
    let mut total = Statistics::default();
    let mut sessions = 1u64;
    let mut attempts = 0u64;
    let mut session_id = initial_id;
    let mut probe_due = None;
    let mut numeric_seen = false;
    let mut last_telemetry = None;
    let mut screen = "unknown".to_owned();
    let mut lifecycle = "waiting_for_export".to_owned();
    if kind == "dcs" {
        println!("Device connected; waiting for DCS export on 127.0.0.1:7790. Enter a powered cockpit. Controls are read-only.");
    } else {
        println!("Connected: source={kind} session={session_id} profile={profile} writeback={}; Ctrl+C to stop.",options.writeback);
    }
    let outcome = (|| -> io::Result<&str> {
        log.record(json!({"start":{"session":session_id,"source":kind,"profile":profile,"writeback":options.writeback}}))?;
        loop {
            let at = Instant::now();
            let active = session
                .as_mut()
                .ok_or_else(|| io::Error::other("missing active session"))?;
            if stopped(stop, start, options.duration) {
                record_tick(log, active.stop()?, start)?;
                return Ok("stopped");
            }
            let tick = active.poll()?;
            if !numeric_seen {
                if let Some((wire, _)) = &tick.telemetry {
                    let (running, sequence, numeric) = if options.multi {
                        use simulator_link::measurements::Value;
                        let f = simulator_link::multi::Frame::decode(wire)
                            .map_err(|e| io::Error::other(format!("encoded T2: {e:?}")))?;
                        let numeric = f.measurements.iter().any(|m|matches!(m.value,Value::Valid(_)));
                        (
                            f.state == Lifecycle::Running,
                            f.sequence,
                            numeric,
                        )
                    } else {
                        let f = Frame::decode(wire)
                            .map_err(|e| io::Error::other(format!("encoded T1: {e:?}")))?;
                        (
                            f.state == Lifecycle::Running,
                            f.sequence,
                            matches!(f.indicated_ft, Datum::Value(_)) && matches!(f.baro_inhg, Datum::Value(_)),
                        )
                    };
                    if running && numeric {
                        numeric_seen = true;
                        // Allow several presentations, without sleeping or stopping
                        // telemetry. One readback per session, not steady polling.
                        // Three synchronous probes can exhaust a fast attitude
                        // sample's entire lease. T2 ACKs already identify the
                        // active face; detailed probes remain explicit opt-in.
                        if !options.multi || options.diagnostics {
                            probe_due = Some(Instant::now() + Duration::from_millis(250));
                        }
                        log.record(json!({"telemetry_ready":{"session":session_id,
                            "sequence":sequence,"elapsed_ms":start.elapsed().as_millis(),
                            "frame":wire}}))?;
                    }
                }
            }
            if let Some((wire, ack)) = &tick.telemetry {
                screen = connector_runtime::attribute(ack, "instrument")
                    .unwrap_or("altimeter").to_owned();
                lifecycle = wire.split_ascii_whitespace()
                    .nth(if options.multi { 4 } else { 5 })
                    .unwrap_or("unknown").to_owned();
                last_telemetry = Some(Instant::now());
            }
            if options.app_status && app_update.elapsed() >= Duration::from_secs(1) {
                let state = if kind == "dcs"
                    && last_telemetry.is_none_or(|t|t.elapsed() >= Duration::from_secs(1))
                { "waiting_for_export" } else { &lifecycle };
                println!(
                    "STATUS {}",
                    json!({"source":kind,"profile":profile,"instrument":screen,"state":state,"writeback":options.writeback,"frames":active.statistics().frames,"jet_data":active.supports_jet_data(),"aircraft":active.aircraft_identity()})
                );
                app_update = Instant::now();
            }
            record_tick(log, tick, start)?;
            if active.state() == State::Disconnected {
                let Some(reason) = active.recovery_reason() else {
                    if kind == "msfs2020" {
                        return Err(io::Error::other("MSFS session ended with a non-recoverable fault; see SDK diagnostic above"));
                    }
                    return Ok("source_disconnected");
                };
                log.record(
                    json!({"session_end":{"session":session_id,"reason":format!("{reason:?}"),
                    "frames":active.statistics().frames,"elapsed_ms":start.elapsed().as_millis()}}),
                )?;
                accumulate(&mut total, active.statistics());
                let handoff = session.take().unwrap().into_recovery()?;
                let next_id = handoff.session_id();
                let writeback = handoff.writeback_enabled();
                println!("Source changed/unavailable ({reason:?}). Automatically reconnecting session {next_id}; new simulator readings will replace gauge values.");
                let mut retry = RetryDelay::default();
                loop {
                    let delay = retry.next_ms();
                    log.record(json!({"recovery_wait":{"previous_session":session_id,"next_session":next_id,
                        "delay_ms":delay,"elapsed_ms":start.elapsed().as_millis(),"writeback":writeback}}))?;
                    if !wait(delay, stop, start, options.duration, log)? {
                        return Ok("stopped_while_reconnecting");
                    }
                    attempts = attempts.saturating_add(1);
                    match factory() {
                        Ok(provider) => {
                            if stopped(stop, start, options.duration) {
                                return Ok("stopped_while_reconnecting");
                            }
                            // Preserve configured direction, but never pending writes.
                            // Fresh simulator readings are required before any new edit.
                            log.record(json!({"recovery_device_begin":{"session":next_id,
                                "elapsed_ms":start.elapsed().as_millis()}}))?;
                            session = Some(handoff.resume(provider, MonotonicClock::default())?);
                            session_id = next_id;
                            sessions = sessions.saturating_add(1);
                            diagnostic = Instant::now();
                            probe_due = None;
                            numeric_seen = false;
                            last_telemetry = None;
                            lifecycle = "waiting_for_export".into();
                            log.record(json!({"start":{"session":session_id,"source":kind,"profile":profile,
                                "writeback":writeback,"recovered":true,"elapsed_ms":start.elapsed().as_millis()}}))?;
                            println!("Reconnected: session={session_id}; waiting for fresh {kind} readings. Automatic gauge synchronization is active, writeback={writeback}. No restart or flag change needed.");
                            break;
                        }
                        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                            log.record(json!({"reconnect_failed":{"attempt":attempts,"error":error.to_string(),
                                "next_session":next_id,"elapsed_ms":start.elapsed().as_millis()}}))?;
                            eprintln!(
                                "Simulator not available yet; waiting. Ctrl+C stops reconnection."
                            );
                        }
                        Err(error) => return Err(error),
                    }
                }
                continue;
            }
            if probe_due.is_some_and(|due| Instant::now() >= due) {
                let mut record =
                    json!({"session":session_id,"elapsed_ms":start.elapsed().as_millis()});
                record["source"] = json!(active.source_status()?);
                if options.hardware {
                    record["display"] = json!(active.display_status(false)?);
                    record["sample"] = json!(active.display_status(true)?);
                }
                record["query_end_elapsed_ms"] = json!(start.elapsed().as_millis());
                log.record(json!({"session_probe":record}))?;
                probe_due = None;
            }
            if (options.diagnostics || options.frame_timing)
                && diagnostic.elapsed() >= Duration::from_secs(1)
            {
                let mut record = json!({"elapsed_ms":start.elapsed().as_millis(),"source":active.source_status()?});
                if options.hardware {
                    record["display"] = json!(active.display_status(false)?);
                    record["touch"] = json!(active.touch_status()?);
                    if options.frame_timing {
                        record["sample"] = json!(active.display_status(true)?);
                    }
                }
                log.record(json!({"diagnostic":record}))?;
                diagnostic = Instant::now();
            }
            log.check()?;
            std::thread::sleep(
                Duration::from_millis(if options.multi { 1 } else { 33 })
                    .saturating_sub(at.elapsed()),
            );
        }
    })();
    if let Some(active) = session.as_mut() {
        if outcome.is_err() && active.state() == State::Active {
            let _ = active.stop();
        }
        accumulate(&mut total, active.statistics());
    }
    let elapsed = start.elapsed().as_secs_f64();
    let report = json!({"end":outcome.as_ref().copied().unwrap_or("error"),"error":outcome.as_ref().err().map(ToString::to_string),
        "frames":total.frames,"sessions":sessions,"reconnect_attempts":attempts,"last_session":session_id,
        "elapsed_s":elapsed,"accepted_hz":total.frames as f64/elapsed,"max_ack_ms":total.max_ack_ms,
        "max_sample_gap_ms":total.max_sample_gap_ms,"gap_scope":"within sessions; recovery waits excluded",
        "state":session.as_ref().map(|s|format!("{:?}",s.state())).unwrap_or_else(||"Reconnecting".into())});
    let _ = log.record(json!({"summary":report}));
    Ok(report)
}
fn record_tick(log: &Log, tick: Tick, start: Instant) -> io::Result<()> {
    if let Some((frame, ack)) = tick.telemetry {
        log.record(json!({"elapsed_ms":start.elapsed().as_millis(),"frame":frame,"ack":ack}))?;
    }
    for (request, result) in tick.controls {
        log.record(match request {
            Some(request) => json!({"control_request":request,"result":result}),
            None => json!({"control_result":result}),
        })?;
    }
    Ok(())
}
