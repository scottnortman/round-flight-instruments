//! Local DCS Export.lua telemetry. This first milestone is deliberately read-only.
//! Includes experimental stock F/A-18C standby altitude/QNH/slip bindings.
mod hornet;
use crate::{Capabilities, Observation, RecoveryReason, SimulatorProvider, SIX_PACK_READINGS};
use simulator_link::measurements::{Key, Measurement, Measurements, Quantity, Value};
use simulator_link::{Lifecycle, Provider};
use std::{
    io,
    net::{SocketAddr, UdpSocket},
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_PACKET: usize = 512;
pub const MAX_TRANSPORT_AGE_MS: u64 = 100;
const SILENCE_MS: u64 = 1000;

#[derive(Debug)]
struct Packet {
    session: u64,
    sequence: u64,
    model_ms: u64,
    aircraft: String,
    state: Lifecycle,
    measurements: Measurements,
}

fn integer(s: &str) -> Option<u64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

fn decode(bytes: &[u8], wall_ms: u64) -> Option<Packet> {
    if bytes.len() > MAX_PACKET || !bytes.is_ascii() {
        return None;
    }
    let fields: Vec<_> = std::str::from_utf8(bytes)
        .ok()?
        .split_ascii_whitespace()
        .collect();
    let hornet_packet = fields.first() == Some(&"RFI_DCS2") && fields.len() == 19;
    if !hornet_packet && (fields.len() != 12 || fields[0] != "RFI_DCS1") {
        return None;
    }
    let session = integer(fields[1]).filter(|v| *v != 0)?;
    let sequence = integer(fields[2]).filter(|v| *v != 0)?;
    let sent_ms = integer(fields[3])?;
    let model_ms = integer(fields[4])?;
    // LuaSocket and this host share the same PC's wall clock. Reject queued
    // samples instead of stamping old UDP payloads as newly acquired data.
    if sent_ms > wall_ms.saturating_add(25)
        || wall_ms.saturating_sub(sent_ms) > MAX_TRANSPORT_AGE_MS
    {
        return None;
    }
    let aircraft = fields[5];
    if aircraft.is_empty()
        || aircraft.len() > 128
        || aircraft.len() % 2 != 0
        || !aircraft.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let state = Lifecycle::parse(fields[6])?;
    if hornet_packet && !aircraft.eq_ignore_ascii_case(hornet::AIRCRAFT_HEX) {
        return None;
    }
    let mut measurements = Measurements::new();
    for (index, quantity, factor) in [
        (7, Quantity::PitchDeg, 180. / std::f64::consts::PI),
        (8, Quantity::RollDeg, 180. / std::f64::consts::PI),
        (9, Quantity::IndicatedAirspeedKt, 3600. / 1852.),
        (
            10,
            Quantity::MagneticHeadingDeg,
            180. / std::f64::consts::PI,
        ),
        (11, Quantity::VerticalSpeedFpm, 60. / 0.3048),
    ] {
        let value = if fields[index] == "-" {
            Value::Missing
        } else {
            let raw = fields[index].parse::<f64>().ok()?;
            if !raw.is_finite() {
                return None;
            }
            let mut v = raw * factor;
            if quantity == Quantity::MagneticHeadingDeg {
                if raw.abs() > 2. * std::f64::consts::TAU {
                    return None;
                }
                v = v.rem_euclid(360.);
            }
            // Validate even paused packets, then clear their readings below.
            if !quantity.accepts(v) {
                return None;
            }
            Value::Valid(v)
        };
        measurements
            .push(Measurement {
                key: Key::primary(quantity),
                value: if state == Lifecycle::Running {
                    value
                } else {
                    Value::Missing
                },
                age_ms: wall_ms.saturating_sub(sent_ms) as u32,
            })
            .ok()?;
    }
    if hornet_packet {
        let mut raw = [None; 7];
        for (index, item) in raw.iter_mut().enumerate() {
            let word = fields[12 + index];
            if word == "-" {
                continue;
            }
            let v = word.parse::<f64>().ok()?;
            let low = if index == 6 { -1. } else { 0. };
            if !v.is_finite() || !(low..=1.).contains(&v) {
                return None;
            }
            *item = Some(v);
        }
        for (quantity, value) in hornet::readings(raw) {
            measurements
                .push(Measurement {
                    key: Key::primary(quantity),
                    value: match value {
                        Some(v) if state == Lifecycle::Running => Value::Valid(v),
                        _ => Value::Missing,
                    },
                    age_ms: wall_ms.saturating_sub(sent_ms) as u32,
                })
                .ok()?;
        }
    }
    Some(Packet {
        session,
        sequence,
        model_ms,
        aircraft: aircraft.to_owned(),
        state,
        measurements,
    })
}

#[derive(Debug)]
struct Stream {
    session: u64,
    aircraft: String,
    sequence: u64,
    model_ms: u64,
    received_ms: u64,
    recovery: Option<RecoveryReason>,
    ended: bool,
}

impl Stream {
    fn new() -> Self {
        Self {
            session: 0,
            aircraft: String::new(),
            sequence: 0,
            model_ms: 0,
            received_ms: 0,
            recovery: None,
            ended: false,
        }
    }
    fn end(&mut self, now: u64, reason: RecoveryReason) -> Observation {
        self.recovery = Some(reason);
        self.ended = true;
        Observation {
            at_ms: now,
            state: Lifecycle::Disconnected,
            measurements: Measurements::new(),
        }
    }
    fn accept(&mut self, mut packet: Packet, now: u64) -> Option<Observation> {
        if self.ended || packet.session < self.session {
            return None;
        }
        if self.session != 0 {
            if packet.session > self.session || packet.aircraft != self.aircraft {
                return Some(self.end(now, RecoveryReason::SessionChanged));
            }
            if packet.sequence <= self.sequence {
                return None;
            }
            if packet.model_ms < self.model_ms {
                return Some(self.end(now, RecoveryReason::SessionChanged));
            }
            if packet.model_ms == self.model_ms && packet.state == Lifecycle::Running {
                packet.state = Lifecycle::Paused;
                packet.measurements = Measurements::new();
            }
        }
        self.session = packet.session;
        self.aircraft = packet.aircraft;
        self.sequence = packet.sequence;
        self.model_ms = packet.model_ms;
        self.received_ms = now;
        if packet.state == Lifecycle::Disconnected {
            return Some(self.end(now, RecoveryReason::ConnectionLost));
        }
        Some(Observation {
            at_ms: now,
            state: packet.state,
            measurements: packet.measurements,
        })
    }
    fn silence(&mut self, now: u64) -> Option<Observation> {
        if !self.ended && self.session != 0 && now.saturating_sub(self.received_ms) >= SILENCE_MS {
            Some(self.end(now, RecoveryReason::ConnectionLost))
        } else {
            None
        }
    }
}

pub struct Dcs {
    socket: UdpSocket,
    stream: Stream,
}
impl Dcs {
    /// Bind only a local interface. No simulator code or control command is run.
    pub fn bind(address: SocketAddr) -> io::Result<Self> {
        if !address.ip().is_loopback() {
            return Err(io::Error::other(
                "DCS export must bind a loopback address on the simulator PC",
            ));
        }
        let socket = UdpSocket::bind(address)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            stream: Stream::new(),
        })
    }
}
impl SimulatorProvider for Dcs {
    fn kind(&self) -> Provider {
        Provider::Dcs
    }
    fn capabilities(&self) -> Capabilities<'_> {
        // T2 permits unavailable quantities. Unsupported cockpit values stay
        // absent rather than substituting geometric altitude or invented QNH.
        Capabilities {
            readings: SIX_PACK_READINGS,
            controls: &[],
        }
    }
    fn recovery_reason(&self) -> Option<RecoveryReason> {
        self.stream.recovery
    }
    fn poll(&mut self, now: u64) -> Option<Observation> {
        if self.stream.ended {
            return None;
        }
        let mut latest = None;
        let mut buffer = [0u8; MAX_PACKET + 1];
        // Bound work even if another local process floods the UDP port.
        for _ in 0..32 {
            match self.socket.recv_from(&mut buffer) {
                Ok((len, sender)) if sender.ip().is_loopback() => {
                    let Ok(wall) = SystemTime::now().duration_since(UNIX_EPOCH) else {
                        continue;
                    };
                    let Some(packet) = decode(&buffer[..len], wall.as_millis() as u64) else {
                        continue;
                    };
                    if let Some(observation) = self.stream.accept(packet, now) {
                        let ended = observation.state == Lifecycle::Disconnected;
                        latest = Some(observation);
                        if ended {
                            break;
                        }
                    }
                }
                Ok(_) => (),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Some(self.stream.end(now, RecoveryReason::ConnectionLost)),
            }
        }
        // Never return the previous poll's sample on an empty socket.
        latest.or_else(|| self.stream.silence(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wire(session: u64, sequence: u64, sent: u64, model: u64) -> String {
        format!("RFI_DCS1 {session} {sequence} {sent} {model} 54462d353144 running 0.1 -0.2 51.4444444444 -0.1 5.08")
    }
    fn packet(sequence: u64) -> Packet {
        decode(wire(10, sequence, 1000, sequence).as_bytes(), 1020).unwrap()
    }
    fn value(o: &Observation, q: Quantity) -> f64 {
        match o.measurements.get(Key::primary(q)).unwrap().value {
            Value::Valid(v) => v,
            _ => panic!("missing expected quantity"),
        }
    }
    #[test]
    fn units_transport_age_and_missing_cockpit_values_are_explicit() {
        let p = packet(1);
        let o = Stream::new().accept(p, 50).unwrap();
        assert!((value(&o, Quantity::IndicatedAirspeedKt) - 100.).abs() < 0.0001);
        assert!((value(&o, Quantity::VerticalSpeedFpm) - 1000.).abs() < 0.0001);
        assert!((value(&o, Quantity::PitchDeg) - 5.729578).abs() < 0.0001);
        assert!((value(&o, Quantity::RollDeg) + 11.459156).abs() < 0.0001);
        assert!((value(&o, Quantity::MagneticHeadingDeg) - 354.270422).abs() < 0.0001);
        assert!(o
            .measurements
            .get(Key::primary(Quantity::IndicatedAltitudeFt))
            .is_none());
        assert!(o
            .measurements
            .get(Key::primary(Quantity::BarometerInHg))
            .is_none());
        assert!(o.measurements.iter().all(|m| m.age_ms == 20));
    }
    #[test]
    fn malformed_stale_future_and_out_of_range_packets_are_rejected_atomically() {
        let good = wire(10, 1, 1000, 1);
        for bad in [
            good.replace(" 0.1 ", " NaN "),
            good.replace(" 0.1 ", " 2.0 "),
            good.replace(" 51.4444444444 ", " -1 "),
            good.replace(" 54462d353144 ", " xyz "),
            good.replace("RFI_DCS1", "RFI_DCS2"),
            format!("{good} extra"),
            "x".repeat(MAX_PACKET + 1),
            good.replace(" 10 1 ", " 0 1 "),
            good.replace(" 10 1 ", " 10 0 "),
        ] {
            assert!(decode(bad.as_bytes(), 1020).is_none(), "{bad}");
        }
        assert!(decode(good.as_bytes(), 1101).is_none());
        assert!(decode(good.as_bytes(), 974).is_none());
    }
    #[test]
    fn paused_loading_and_missing_values_cannot_refresh_running_numbers() {
        for state in ["paused", "loading", "disconnected"] {
            let p = decode(
                wire(10, 1, 1000, 1).replace("running", state).as_bytes(),
                1000,
            )
            .unwrap();
            assert!(p.measurements.iter().all(|m| m.value == Value::Missing));
        }
        let missing = "RFI_DCS1 10 1 1000 0 00 loading - - - - -";
        assert!(decode(missing.as_bytes(), 1000).is_some());
    }
    fn hornet_wire(raw: &str) -> String {
        format!(
            "RFI_DCS2 10 1 1000 1 {} running 0.1 -0.2 51.444444444 -0.1 5.08 {raw}",
            hornet::AIRCRAFT_HEX
        )
    }
    #[test]
    fn hornet_standby_drums_are_decoded_without_using_geometric_altitude() {
        let p = decode(
            hornet_wire("0.1 0.2 0.345 0.6 0.9 0.2 -0.25").as_bytes(),
            1020,
        )
        .unwrap();
        let o = Stream::new().accept(p, 50).unwrap();
        assert_eq!(value(&o, Quantity::IndicatedAltitudeFt), 12345.);
        assert!((value(&o, Quantity::BarometerInHg) - 29.92).abs() < 1e-9);
        assert_eq!(value(&o, Quantity::SlipBall), -0.25);
        assert!(o
            .measurements
            .get(Key::primary(Quantity::PressureAltitudeFt))
            .is_none());
        assert!(o
            .measurements
            .get(Key::primary(Quantity::TurnRateDps))
            .is_none());
        assert!(o.measurements.iter().all(|m| m.age_ms == 20));
    }
    #[test]
    fn hornet_ambiguous_wrapped_and_missing_drums_clear_only_affected_readings() {
        for raw in [
            "1 0.2 0.345 0.6 0.9 0.2 -",
            "0.9 0.9 0.99 0.6 0.9 0.2 -",
            "- 0.2 0.345 0.6 0.9 0.2 -",
        ] {
            let p = decode(hornet_wire(raw).as_bytes(), 1000).unwrap();
            let o = Stream::new().accept(p, 0).unwrap();
            assert_eq!(
                o.measurements
                    .get(Key::primary(Quantity::IndicatedAltitudeFt))
                    .unwrap()
                    .value,
                Value::Missing
            );
            assert!((value(&o, Quantity::BarometerInHg) - 29.92).abs() < 1e-9);
        }
        let p = decode(hornet_wire("0 0 0.5 - 0.9 0.2 1").as_bytes(), 1000).unwrap();
        let o = Stream::new().accept(p, 0).unwrap();
        assert_eq!(value(&o, Quantity::IndicatedAltitudeFt), 500.);
        assert_eq!(
            o.measurements
                .get(Key::primary(Quantity::BarometerInHg))
                .unwrap()
                .value,
            Value::Missing
        );
    }
    #[test]
    fn hornet_payload_is_aircraft_scoped_bounded_and_cleared_on_pause() {
        let wire = hornet_wire("0.1 0.2 0.345 0.6 0.9 0.2 0");
        for bad in [
            wire.replace(hornet::AIRCRAFT_HEX, "54462d353144"),
            wire.replace("0.345", "1.1"),
            wire.replace("0.345", "NaN"),
            format!("{wire} 0"),
        ] {
            assert!(decode(bad.as_bytes(), 1000).is_none());
        }
        let paused = decode(wire.replace("running", "paused").as_bytes(), 1000).unwrap();
        assert!(paused
            .measurements
            .iter()
            .all(|m| m.value == Value::Missing));
        for (raw, expected) in [
            ("0 0 0 0.4 0.1 0 0", 28.10),
            ("0 0.9 0.999 0.8 0.9 0.9 0", 30.99),
        ] {
            let o = Stream::new()
                .accept(decode(hornet_wire(raw).as_bytes(), 1000).unwrap(), 0)
                .unwrap();
            assert!((value(&o, Quantity::BarometerInHg) - expected).abs() < 1e-9);
        }
    }
    #[test]
    fn duplicates_and_reordering_do_not_extend_the_disconnect_deadline() {
        let mut s = Stream::new();
        s.accept(packet(2), 100).unwrap();
        assert!(s.accept(packet(2), 900).is_none());
        assert!(s.accept(packet(1), 950).is_none());
        assert!(s.silence(1099).is_none());
        assert_eq!(s.silence(1100).unwrap().state, Lifecycle::Disconnected);
        assert_eq!(s.recovery, Some(RecoveryReason::ConnectionLost));
        assert!(s.silence(1200).is_none());
    }
    #[test]
    fn mission_aircraft_and_model_clock_changes_end_the_old_session_first() {
        for kind in 0..3 {
            let mut s = Stream::new();
            s.accept(packet(10), 100).unwrap();
            let mut changed = packet(11);
            match kind {
                0 => changed.session += 1,
                1 => changed.aircraft = "01".into(),
                _ => changed.model_ms = 0,
            }
            let o = s.accept(changed, 200).unwrap();
            assert_eq!(o.state, Lifecycle::Disconnected);
            assert_eq!(o.measurements.iter().count(), 0);
            assert_eq!(s.recovery, Some(RecoveryReason::SessionChanged));
        }
    }
    #[test]
    fn frozen_model_cannot_be_kept_running_by_new_packet_sequences() {
        let mut s = Stream::new();
        s.accept(packet(10), 100).unwrap();
        let mut frozen = packet(11);
        frozen.model_ms = 10;
        let o = s.accept(frozen, 120).unwrap();
        assert_eq!(o.state, Lifecycle::Paused);
        assert_eq!(o.measurements.iter().count(), 0);
    }
    #[test]
    fn udp_uses_real_datagrams_without_replaying_cached_samples() {
        let mut dcs = Dcs::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        let wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        sender
            .send_to(
                wire(10, 1, wall, 1).as_bytes(),
                dcs.socket.local_addr().unwrap(),
            )
            .unwrap();
        assert_eq!(dcs.poll(100).unwrap().state, Lifecycle::Running);
        assert!(dcs.poll(101).is_none());
        assert_eq!(dcs.poll(1100).unwrap().state, Lifecycle::Disconnected);
        assert!(dcs.capabilities().controls.is_empty());
        assert!(Dcs::bind("0.0.0.0:0".parse().unwrap()).is_err());
    }
}
