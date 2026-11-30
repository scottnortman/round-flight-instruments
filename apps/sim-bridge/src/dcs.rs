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
const F15C_HEX: &str = "462d313543";

#[derive(Debug)]
struct Packet {
    session: u64,
    sequence: u64,
    model_ms: u64,
    aircraft: String,
    state: Lifecycle,
    measurements: Measurements,
    rates: Vec<(Quantity,Value)>,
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
    let eagle_packet = fields.first() == Some(&"RFI_DCS3") && fields.len() == 16;
    if !hornet_packet && !eagle_packet && (fields.len() != 12 || fields[0] != "RFI_DCS1") {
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
    if eagle_packet && !aircraft.eq_ignore_ascii_case(F15C_HEX) {
        return None;
    }
    let mut measurements = Measurements::new();
    let eagle_fields: &[(usize, Quantity, f64)] = if eagle_packet {
        &[
            (12, Quantity::SeaLevelAltitudeFt, 1. / 0.3048),
            (13, Quantity::MachNumber, 1.),
            (14, Quantity::SlipBall, 1.),
            (15, Quantity::TrueHeadingDeg, 180. / std::f64::consts::PI),
        ]
    } else { &[] };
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
    ].into_iter().chain(eagle_fields.iter().copied()) {
        let value = if fields[index] == "-" {
            Value::Missing
        } else {
            let raw = fields[index].parse::<f64>().ok()?;
            if !raw.is_finite() {
                return None;
            }
            let mut v = raw * factor;
            if matches!(quantity, Quantity::MagneticHeadingDeg | Quantity::TrueHeadingDeg) {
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
    let rates=if eagle_packet {
        vec![(Quantity::TurnRateDps,measurements.get(Key::primary(Quantity::TrueHeadingDeg)).map_or(Value::Missing,|m|m.value))]
    }else{Vec::new()};
    Some(Packet {
        session,
        sequence,
        model_ms,
        aircraft: aircraft.to_owned(),
        state,
        measurements,
        rates,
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
    rates: aircraft_bindings::RateHistory,
    identity: String,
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
            rates: aircraft_bindings::RateHistory::default(),
            identity: String::new(),
        }
    }
    fn end(&mut self, now: u64, reason: RecoveryReason) -> Observation {
        self.recovery = Some(reason);
        self.ended = true;
        self.rates.clear();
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
        let age=packet.measurements.iter().next().map_or(0,|m|m.age_ms);
        let mut evaluation=aircraft_bindings::Evaluation{measurements:packet.measurements,rates:packet.rates};
        self.rates.apply(&mut evaluation,packet.model_ms,age,packet.state==Lifecycle::Running);
        packet.measurements=evaluation.measurements;
        self.identity=hex_identity(&packet.aircraft).unwrap_or_default();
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
    bindings: Vec<aircraft_bindings::Bindings>,
}
fn hex_identity(hex:&str)->Option<String> {
    if hex.is_empty() || hex.len()>128 || hex.len()%2!=0 || !hex.bytes().all(|b|b.is_ascii_hexdigit()) {return None;}
    let bytes=(0..hex.len()).step_by(2).map(|i|u8::from_str_radix(&hex[i..i+2],16)).collect::<Result<Vec<_>,_>>().ok()?;
    String::from_utf8(bytes).ok().filter(|s|!s.chars().any(char::is_control))
}
fn decode_profiled(bytes:&[u8],wall_ms:u64,bindings:&[aircraft_bindings::Bindings])->Option<Packet> {
    if !bytes.starts_with(b"RFI_DCS4 ") {
        let packet=decode(bytes,wall_ms)?;
        if let Some(name)=hex_identity(&packet.aircraft) {
          if let Some(binding)=bindings.iter().find(|b|b.matches(&name)) {
            let legacy=(name=="F-15C" && *binding==aircraft_bindings::f15c())
                || (name=="FA-18C_hornet" && *binding==aircraft_bindings::hornet());
            // A standard plan can temporarily show the common fields from
            // an older exporter. A custom plan needs a matching fingerprint.
            let common = bytes.starts_with(b"RFI_DCS1 ")
                && (*binding == aircraft_bindings::dcs_standard(&name)
                    || (name == aircraft_bindings::F4E && *binding == aircraft_bindings::phantom())
                    || (name == aircraft_bindings::F5_FULL && *binding == aircraft_bindings::f5()));
            if !legacy && !common {return None;}
          }
        }
        return Some(packet);
    }
    if bytes.len()>MAX_PACKET || !bytes.is_ascii() {return None;}
    let fields=std::str::from_utf8(bytes).ok()?.split_ascii_whitespace().collect::<Vec<_>>();
    if fields.len()<9 {return None;}
    let name=hex_identity(fields[5])?;
    let generic = bindings.iter().find(|b| b.matches(aircraft_bindings::DCS_DEFAULT_ID));
    let current = bindings.iter().find(|b| b.matches(&name)).or(generic)?;
    let legacy;
    let binding = if current.fingerprint() == fields[7] {
        current
    } else if name == "F-15C" && *current == aircraft_bindings::f15c() {
        legacy = aircraft_bindings::legacy_f15c();
        (legacy.fingerprint() == fields[7]).then_some(&legacy)?
    } else if name == aircraft_bindings::F5_FULL && *current == aircraft_bindings::f5() {
        // The previous F-5E reader list used this slot for geometric altitude.
        // Decode it with its own plan until DCS loads the new data file.
        legacy = aircraft_bindings::legacy_f5();
        (legacy.fingerprint() == fields[7]).then_some(&legacy)?
    } else if name == aircraft_bindings::F4E && *current == aircraft_bindings::phantom() {
        // DCS may still be running an older reader list during an upgrade.
        legacy = aircraft_bindings::dcs_standard(&name);
        if legacy.fingerprint() == fields[7] {
            &legacy
        } else {
            generic.filter(|b| b.fingerprint() == fields[7])?
        }
    } else {
        return None;
    };
    if fields.len()!=8+binding.sources.len() {return None;}
    // Reuse the unchanged transport, identity, epoch and lifecycle validation.
    let header=format!("RFI_DCS1 {} - - - - -",fields[1..7].join(" "));
    let mut packet=decode(header.as_bytes(),wall_ms)?;
    let raw=fields[8..].iter().map(|s|if *s=="-" {Some(None)} else {
        s.parse::<f64>().ok().filter(|v|v.is_finite()).map(Some)
    }).collect::<Option<Vec<_>>>()?;
    let mut evaluation=binding.evaluate(&raw,wall_ms.saturating_sub(integer(fields[3])?) as u32);
    if packet.state!=Lifecycle::Running {
        let mut missing=Measurements::new();
        for mut m in evaluation.measurements.iter().copied() {m.value=Value::Missing;missing.push(m).ok()?;}
        evaluation.measurements=missing;
    }
    packet.measurements=evaluation.measurements;packet.rates=evaluation.rates;
    Some(packet)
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
            bindings: aircraft_bindings::dcs_stock().into(),
        })
    }
    pub fn with_bindings(address:SocketAddr,bindings:Vec<aircraft_bindings::Bindings>)->io::Result<Self> {
        for b in &bindings {b.validate(true)?;}
        let mut dcs=Self::bind(address)?;dcs.bindings=bindings;Ok(dcs)
    }
}
impl SimulatorProvider for Dcs {
    fn aircraft_identity(&self)->Option<&str> {
        (!self.stream.identity.is_empty() && !self.stream.ended).then_some(self.stream.identity.as_str())
    }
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
                    let Some(packet) = decode_profiled(&buffer[..len], wall.as_millis() as u64,&self.bindings) else {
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
    #[test]
    fn older_phantom_reader_lists_keep_their_common_readings_until_reload() {
        use aircraft_bindings::{dcs_standard, dcs_stock, DCS_DEFAULT_ID, F4E};
        let stock = dcs_stock();
        for plan in [dcs_standard(F4E), dcs_standard(DCS_DEFAULT_ID)] {
            let wire = format!(
                "RFI_DCS4 10 1 1000 1 462d34452d34354d43 running {} 0.1 -0.2 51.44444444 -0.1 5.08 3048 0.55 - 0.75 735",
                plan.fingerprint(),
            );
            let packet = decode_profiled(wire.as_bytes(), 1020, &stock).unwrap();
            let observation = Stream::new().accept(packet, 50).unwrap();
            assert!((value(&observation, Quantity::IndicatedAirspeedKt) - 100.).abs() < 0.001);
            assert_eq!(observation.measurements.get(Key::primary(Quantity::SlipBall)).unwrap().value, Value::Missing);
        }
    }
    #[test]
    fn older_tiger_reader_list_still_decodes_altitude_and_native_slip() {
        use aircraft_bindings::{dcs_stock, legacy_f5};
        let wire = format!(
            "RFI_DCS4 10 1 1000 1 462d35452d33 running {} 0.1 -0.2 51.44444444 -0.1 5.08 3048 0.55 -.3 0.75 .1 .7 .345 .3 0 .7 .2",
            legacy_f5().fingerprint(),
        );
        let packet = decode_profiled(wire.as_bytes(), 1020, &dcs_stock()).unwrap();
        let observation = Stream::new().accept(packet, 50).unwrap();
        assert_eq!(value(&observation, Quantity::IndicatedAltitudeFt), 17345.);
        assert_eq!(value(&observation, Quantity::SlipBall), -0.3);
    }

    #[test]
    fn f15c_extensions_are_supported_without_changing_legacy_aircraft() {
        let wire = "RFI_DCS3 10 1 1000 1 462d313543 running 0.1 -0.2 51.444444444 -0.1 5.08 3048 1.25 -0.3 0.75";
        let p = decode(wire.as_bytes(), 1020).expect("F-15C telemetry must be accepted");
        let o = Stream::new().accept(p, 50).unwrap();
        assert_eq!(value(&o, Quantity::SlipBall), -0.3);
        assert!((value(&o, Quantity::SeaLevelAltitudeFt) - 10000.).abs() < 1e-8);
        assert_eq!(value(&o, Quantity::MachNumber), 1.25);
        assert!(o.measurements.get(Key::primary(Quantity::IndicatedAltitudeFt)).is_none());
        assert!(o.measurements.get(Key::primary(Quantity::BarometerInHg)).is_none());
    }
    fn eagle(sequence: u64, ms: u64, heading: Option<f64>, state: &str) -> Packet {
        let heading = heading.map_or("-".into(), |v| (v.to_radians()).to_string());
        decode(format!("RFI_DCS3 10 {sequence} 1000 {ms} {F15C_HEX} {state} 0.1 -0.2 231.5 -0.1 5.08 3048 1.25 -0.3 {heading}").as_bytes(), 1020).unwrap()
    }
    #[test]
    fn f15c_turn_rate_wraps_right_and_left_and_resets_after_discontinuities() {
        for (a,b,expected) in [(359.98,0.04,3.),(0.04,359.98,-3.)] {
            let mut s = Stream::new();
            let first = s.accept(eagle(1,100,Some(a),"running"),0).unwrap();
            assert_eq!(first.measurements.get(Key::primary(Quantity::TurnRateDps)).unwrap().value,Value::Missing);
            let next = s.accept(eagle(2,120,Some(b),"running"),20).unwrap();
            assert!((value(&next,Quantity::TurnRateDps)-expected).abs()<1e-8);
            assert_eq!(next.measurements.get(Key::primary(Quantity::TurnRateDps)).unwrap().age_ms,40);
            s.accept(eagle(3,120,Some(b),"paused"),40).unwrap();
            let resumed=s.accept(eagle(4,140,Some(a),"running"),60).unwrap();
            assert_eq!(resumed.measurements.get(Key::primary(Quantity::TurnRateDps)).unwrap().value,Value::Missing);
            let gap=s.accept(eagle(5,400,Some(b),"running"),320).unwrap();
            assert_eq!(gap.measurements.get(Key::primary(Quantity::TurnRateDps)).unwrap().value,Value::Missing);
            s.accept(eagle(6,420,None,"running"),340).unwrap();
            let recovered=s.accept(eagle(7,440,Some(a),"running"),360).unwrap();
            assert_eq!(recovered.measurements.get(Key::primary(Quantity::TurnRateDps)).unwrap().value,Value::Missing);
        }
    }
    #[test]
    fn f15c_payload_rejects_wrong_aircraft_bad_units_and_paused_numbers() {
        let wire = "RFI_DCS3 10 1 1000 1 462d313543 running 0.1 -0.2 51.444444444 -0.1 5.08 3048 1.25 -0.3 0.75";
        for bad in [wire.replace(F15C_HEX,hornet::AIRCRAFT_HEX),wire.replace("1.25","NaN"),wire.replace("1.25","10.01"),wire.replace("-0.3","1.01"),format!("{wire} 1")] {
            assert!(decode(bad.as_bytes(),1020).is_none());
        }
        let paused=decode(wire.replace("running","paused").as_bytes(),1020).unwrap();
        assert!(paused.measurements.iter().all(|m|m.value==Value::Missing));
    }
    #[test]
    fn declarative_f15c_and_hornet_match_test15_and_stale_mapping_ids_are_rejected() {
        for (binding,legacy,raw) in [
            (aircraft_bindings::f15c(),"RFI_DCS3 10 1 1000 1 462d313543 running 0.1 -0.2 51.444444444 -0.1 5.08 3048 1.25 -0.3 0.75","0.1 -0.2 51.444444444 -0.1 5.08 3048 1.25 -0.3 0.75 735"),
            (aircraft_bindings::hornet(),"RFI_DCS2 10 1 1000 1 46412d3138435f686f726e6574 running 0.1 -0.2 51.444444444 -0.1 5.08 0.1 0.2 0.345 0.6 0.9 0.2 -0.25","0.1 -0.2 51.444444444 -0.1 5.08 0.1 0.2 0.345 0.6 0.9 0.2 -0.25"),
        ] {
            let old=decode(legacy.as_bytes(),1020).unwrap();
            let header=legacy.split_ascii_whitespace().skip(1).take(6).collect::<Vec<_>>().join(" ");
            let packet=format!("RFI_DCS4 {header} {} {raw}",binding.fingerprint());
            let new=decode_profiled(packet.as_bytes(),1020,std::slice::from_ref(&binding)).unwrap();
            for expected in old.measurements.iter() {
                let got=new.measurements.get(expected.key).unwrap();
                assert_eq!(expected.age_ms,got.age_ms);
                match (expected.value,got.value) {
                    (Value::Valid(a),Value::Valid(b))=>assert!((a-b).abs()<1e-8,"{:?}",expected.key),
                    (a,b)=>assert_eq!(a,b),
                }
            }
            assert!(decode_profiled(packet.replace(&binding.fingerprint(),"00000000").as_bytes(),1020,std::slice::from_ref(&binding)).is_none());
            assert!(decode_profiled(packet.replace("running","paused").as_bytes(),1020,std::slice::from_ref(&binding)).unwrap().measurements.iter().all(|m|m.value==Value::Missing));
        }
        for hex in ["a","zz","",&"a".repeat(130)] {assert!(hex_identity(hex).is_none());}
    }
    #[test]
    fn old_eagle_manifest_still_decodes_without_reference_pressure() {
        let legacy = aircraft_bindings::legacy_f15c();
        let wire = format!("RFI_DCS4 10 1 1000 1 {F15C_HEX} running {} 0.1 -0.2 231.5 -0.1 5.08 3048 1.25 -0.3 0.75", legacy.fingerprint());
        let packet = decode_profiled(wire.as_bytes(), 1020, &[aircraft_bindings::f15c()]).unwrap();
        assert!(packet.measurements.get(Key::primary(Quantity::AtmosphereReferenceInHg)).is_none());
        assert!(packet.measurements.get(Key::primary(Quantity::SeaLevelAltitudeFt)).is_some());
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
