//! Declarative, read-only aircraft mappings. No simulator, file or device IO.
//! Callers validate once, then evaluate bounded raw snapshots through this seam.
use serde::{Deserialize, Serialize};
use simulator_link::measurements::{Key, Measurement, Measurements, Quantity, Value};
use std::fmt::Write as _;
use std::io;

pub const MAX_SOURCES: usize = 16;
const NAMES: [&str; Quantity::ALL.len()] = [
    "indicated_altitude_ft",
    "pressure_altitude_ft",
    "barometer_inhg",
    "pitch_deg",
    "roll_deg",
    "indicated_airspeed_kt",
    "magnetic_heading_deg",
    "vertical_speed_fpm",
    "turn_rate_dps",
    "slip_ball",
    "true_heading_deg",
    "true_airspeed_kt",
    "height_above_ground_ft",
    "mach_number",
    "sea_level_altitude_ft",
    "atmosphere_reference_inhg",
];
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct QuantityId(pub Quantity);
impl TryFrom<String> for QuantityId {
    type Error = String;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        NAMES
            .iter()
            .position(|n| *n == s)
            .map(|i| Self(Quantity::ALL[i]))
            .ok_or_else(|| format!("Unsupported measurement: {s}"))
    }
}
impl From<QuantityId> for String {
    fn from(q: QuantityId) -> Self {
        NAMES[q.0.wire_id() as usize - 1].into()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reader {
    DcsExport { name: String },
    DcsArgument { device: u16, argument: u16 },
    SimVar { name: String, unit: String },
}
const EXPORTS: &[&str] = &[
    "pitch",
    "bank",
    "ias",
    "magnetic_heading",
    "vsi",
    "msl",
    "mach",
    "slip",
    "true_heading",
    "tas",
    "agl",
    "atmosphere_pressure",
];
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub reader: Reader,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_max: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Term {
    pub input: usize,
    pub factor: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digit_steps: Option<u16>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Linear {
        input: usize,
        factor: f64,
        #[serde(default)]
        offset: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wrap: Option<f64>,
    },
    Sum {
        terms: Vec<Term>,
        #[serde(default)]
        offset: f64,
    },
    FirstValid {
        primary: usize,
        fallback: usize,
    },
    HeadingRate {
        input: usize,
        factor: f64,
    },
    StandardPressureAltitude {
        msl_m: usize,
        reference_mmhg: usize,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Failure {
    pub input: usize,
    pub healthy: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    pub quantity: QuantityId,
    pub operation: Operation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<[f64; 2]>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bindings {
    /// Exact DCS ownship names or MSFS TITLE values. No fuzzy aircraft matching.
    pub identifiers: Vec<String>,
    pub sources: Vec<Source>,
    pub mappings: Vec<Mapping>,
    pub reference: String,
}
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}
fn range(r: Option<[f64; 2]>) -> bool {
    r.is_none_or(|[a, b]| a.is_finite() && b.is_finite() && a < b)
}
fn known_quantity(reader: &Reader) -> Option<Quantity> {
    use Quantity::*;
    match reader {
        Reader::DcsExport { name } => Some(match name.as_str() {
            "pitch" => PitchDeg,
            "bank" => RollDeg,
            "ias" => IndicatedAirspeedKt,
            "magnetic_heading" => MagneticHeadingDeg,
            "vsi" => VerticalSpeedFpm,
            "msl" => SeaLevelAltitudeFt,
            "mach" => MachNumber,
            "slip" => SlipBall,
            "true_heading" => TrueHeadingDeg,
            "tas" => TrueAirspeedKt,
            "agl" => HeightAboveGroundFt,
            "atmosphere_pressure" => AtmosphereReferenceInHg,
            _ => return None,
        }),
        Reader::SimVar { name, .. } => Some(match name.to_ascii_uppercase().split(':').next()? {
            "INDICATED ALTITUDE" => IndicatedAltitudeFt,
            "PRESSURE ALTITUDE" => PressureAltitudeFt,
            "KOHLSMAN SETTING HG" => BarometerInHg,
            "PLANE ALTITUDE" => SeaLevelAltitudeFt,
            "AIRSPEED INDICATED" => IndicatedAirspeedKt,
            "AIRSPEED TRUE" => TrueAirspeedKt,
            "AIRSPEED MACH" => MachNumber,
            "PLANE HEADING DEGREES MAGNETIC" => MagneticHeadingDeg,
            "PLANE HEADING DEGREES TRUE" => TrueHeadingDeg,
            "VERTICAL SPEED" => VerticalSpeedFpm,
            "TURN INDICATOR RATE" => TurnRateDps,
            "TURN COORDINATOR BALL" => SlipBall,
            _ => return None,
        }),
        _ => None,
    }
}
impl Bindings {
    pub fn validate(&self, dcs: bool) -> io::Result<()> {
        if (dcs && self.identifiers.is_empty())
            || self.identifiers.len() > 32
            || self
                .identifiers
                .iter()
                .any(|s| !text(s, if dcs { 64 } else { 127 }))
            || self
                .identifiers
                .iter()
                .enumerate()
                .any(|(i, s)| self.identifiers[..i].contains(s))
            || !(1..=MAX_SOURCES).contains(&self.sources.len())
            || !text(&self.reference, 2048)
            || !(1..=Quantity::ALL.len()).contains(&self.mappings.len())
        {
            return Err(invalid("Bindings need 1–16 sources and mappings, a reference and distinct bounded aircraft identifiers."));
        }
        for s in &self.sources {
            if !range(s.range) || (s.exclude_max && s.range.is_none()) {
                return Err(invalid("Invalid raw source range."));
            }
            match &s.reader {
                Reader::DcsExport { name } if dcs && EXPORTS.contains(&name.as_str()) => (),
                Reader::DcsArgument { device, argument }
                    if dcs && *device <= 255 && *argument <= 6550 => {}
                Reader::SimVar { name, unit }
                    if !dcs
                        && text(name, 160)
                        && text(unit, 64)
                        && name.is_ascii()
                        && unit.is_ascii() =>
                {}
                _ => {
                    return Err(invalid(
                        "Unsupported reader or reader belongs to another simulator.",
                    ))
                }
            }
        }
        let input = |i: usize| i < self.sources.len();
        for (i, m) in self.mappings.iter().enumerate() {
            if self.mappings[..i].iter().any(|p| p.quantity == m.quantity)
                || !range(m.range)
                || m.failure
                    .as_ref()
                    .is_some_and(|f| !input(f.input) || !f.healthy.is_finite())
            {
                return Err(invalid(
                    "Duplicate output, invalid failure input or invalid output range.",
                ));
            }
            let valid = match &m.operation {
                Operation::Linear {
                    input: i,
                    factor,
                    offset,
                    wrap,
                } => {
                    input(*i)
                        && factor.is_finite()
                        && offset.is_finite()
                        && wrap.is_none_or(|v| v.is_finite() && v > 0.)
                }
                Operation::Sum { terms, offset } => {
                    offset.is_finite()
                        && (1..=8).contains(&terms.len())
                        && terms.iter().all(|t| {
                            input(t.input)
                                && t.factor.is_finite()
                                && t.digit_steps.is_none_or(|n| (1..=1000).contains(&n))
                        })
                }
                Operation::FirstValid { primary, fallback } => {
                    primary != fallback && input(*primary) && input(*fallback)
                }
                Operation::HeadingRate { input: i, factor } => {
                    input(*i) && factor.is_finite() && m.quantity.0 == Quantity::TurnRateDps
                }
                Operation::StandardPressureAltitude { msl_m, reference_mmhg } => {
                    let export = |index: usize, expected| {
                        matches!(self.sources.get(index).map(|s| &s.reader),
                            Some(Reader::DcsExport { name }) if name == expected)
                    };
                    dcs && m.quantity.0 == Quantity::PressureAltitudeFt
                        && export(*msl_m, "msl") && export(*reference_mmhg, "atmosphere_pressure")
                }
            };
            if !valid {
                return Err(invalid("Invalid mapping operation or source index."));
            }
            let inputs = match &m.operation {
                Operation::Linear { input, .. } | Operation::HeadingRate { input, .. } => {
                    vec![*input]
                }
                Operation::Sum { terms, .. } => terms.iter().map(|t| t.input).collect(),
                Operation::FirstValid { primary, fallback } => vec![*primary, *fallback],
                // Inputs and units were checked by the operation above.
                Operation::StandardPressureAltitude { .. } => continue,
            };
            for input in inputs {
                if let Some(q) = known_quantity(&self.sources[input].reader) {
                    let compatible = if matches!(m.operation, Operation::HeadingRate { .. }) {
                        matches!(q, Quantity::TrueHeadingDeg | Quantity::MagneticHeadingDeg)
                    } else {
                        q == m.quantity.0
                    };
                    if !compatible {
                        return Err(invalid("A known native source cannot be relabelled as another measurement (for example MSL as barometric altitude)."));
                    }
                }
            }
        }
        Ok(())
    }
    pub fn matches(&self, identity: &str) -> bool {
        self.identifiers.iter().any(|s| s == identity)
    }
    pub fn needs_jet_data(&self) -> bool {
        self.mappings.iter().any(|m| m.quantity.0.wire_id() > 13)
    }
    pub fn fingerprint(&self) -> String {
        let bytes = serde_json::to_vec(self).expect("validated finite bindings");
        let mut crc = !0u32;
        for b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
            }
        }
        format!("{:08x}", !crc)
    }
    pub fn dcs_manifest(&self) -> io::Result<String> {
        self.validate(true)?;
        let readers = self
            .sources
            .iter()
            .map(|s| match &s.reader {
                Reader::DcsExport { name } => name.clone(),
                Reader::DcsArgument { device, argument } => format!("a:{device}:{argument}"),
                _ => unreachable!("validated DCS readers"),
            })
            .collect::<Vec<_>>()
            .join(" ");
        let mut result = String::new();
        let fingerprint = self.fingerprint();
        for name in &self.identifiers {
            let mut hex = String::new();
            for b in name.as_bytes() {
                write!(hex, "{b:02x}").expect("String writer");
            }
            writeln!(
                result,
                "P1 {hex} {fingerprint} {} {readers}",
                self.sources.len()
            )
            .expect("String writer");
        }
        Ok(result)
    }
    pub fn evaluate(&self, raw: &[Option<f64>], age_ms: u32) -> Evaluation {
        let read = |i: usize| {
            raw.get(i)
                .copied()
                .flatten()
                .filter(|v| v.is_finite())
                .filter(|v| {
                    let s = &self.sources[i];
                    s.range.is_none_or(|[a, b]| {
                        *v >= a && if s.exclude_max { *v < b } else { *v <= b }
                    })
                })
        };
        let mut result = Evaluation {
            measurements: Measurements::new(),
            rates: Vec::new(),
        };
        for m in &self.mappings {
            let n = match &m.operation {
                Operation::Linear {
                    input,
                    factor,
                    offset,
                    wrap,
                } => read(*input).map(|v| {
                    let v = v * factor + offset;
                    wrap.map_or(v, |period| v.rem_euclid(period))
                }),
                Operation::FirstValid { primary, fallback } => {
                    read(*primary).or_else(|| read(*fallback))
                }
                Operation::HeadingRate { input, factor } => read(*input).map(|v| v * factor),
                Operation::StandardPressureAltitude { msl_m, reference_mmhg } => {
                    read(*msl_m).zip(read(*reference_mmhg))
                        .and_then(|(altitude, pressure)| standard_pressure_altitude(altitude, pressure))
                }
                Operation::Sum { terms, offset } => terms.iter().try_fold(*offset, |sum, t| {
                    read(t.input).map(|v| {
                        let value = t.digit_steps.map_or(v, |steps| {
                            let digits = f64::from(steps);
                            let scaled = v * digits;
                            let next = scaled.ceil();
                            // Cockpit arguments are float32. A digit at 0.7 can
                            // arrive as 0.699999988 after Lua serialization.
                            let tolerance = digits * f64::from(f32::EPSILON);
                            if (0.0..1.0).contains(&v) && next < digits && next - scaled <= tolerance {
                                next
                            } else {
                                scaled.floor()
                            }
                        });
                        sum + t.factor * value
                    })
                }),
            };
            let value = if m
                .failure
                .as_ref()
                .is_some_and(|f| read(f.input) != Some(f.healthy))
            {
                Value::Failed
            } else {
                match n {
                    Some(v)
                        if matches!(m.operation, Operation::HeadingRate { .. })
                            && v.is_finite() =>
                    {
                        Value::Valid(v)
                    }
                    Some(v)
                        if m.quantity.0.accepts(v)
                            && m.range.is_none_or(|[a, b]| (a..=b).contains(&v)) =>
                    {
                        Value::Valid(v)
                    }
                    Some(_) => Value::Failed,
                    None => Value::Missing,
                }
            };
            if matches!(m.operation, Operation::HeadingRate { .. }) {
                result.rates.push((m.quantity.0, value));
            } else {
                result
                    .measurements
                    .push(Measurement {
                        key: Key::primary(m.quantity.0),
                        value,
                        age_ms,
                    })
                    .expect("validated unique outputs");
            }
        }
        result
    }
    pub fn standard_baro_write(&self) -> bool {
        // Only the unchanged primary-altimeter SimVars permit the existing
        // KOHLSMAN_SET command. Custom add-on read mappings grant no writes.
        [(Quantity::IndicatedAltitudeFt,"INDICATED ALTITUDE","feet"),(Quantity::BarometerInHg,"KOHLSMAN SETTING HG:1","inHg")].into_iter().all(|(q,name,unit)|{
            self.mappings.iter().any(|m|m.quantity.0==q && match m.operation {
                Operation::Linear{input,factor:1.,offset:0.,wrap:None}=>matches!(&self.sources[input].reader,Reader::SimVar{name:n,unit:u} if n==name && u==unit),_=>false,
            })
        })
    }
}
pub struct Evaluation {
    pub measurements: Measurements,
    pub rates: Vec<(Quantity, Value)>,
}
const MAX_HEADING_GAP_MS: u64 = 200;
const MAX_TURN_AVERAGE_MS: u64 = 100;

#[derive(Clone, Copy, Debug)]
struct HeadingSample {
    at_ms: u64,
    degrees: f64,
    age_ms: u32,
}
impl HeadingSample {
    fn rate_from(self, start: Self, max_interval_ms: u64) -> Option<(f64, u32)> {
        let elapsed_ms = self.at_ms.checked_sub(start.at_ms)?;
        if !(1..=max_interval_ms).contains(&elapsed_ms) {
            return None;
        }
        let delta = (self.degrees - start.degrees + 180.).rem_euclid(360.) - 180.;
        let rate = delta * 1000. / elapsed_ms as f64;
        if delta.abs() >= 180. || !Quantity::TurnRateDps.accepts(rate) {
            return None;
        }
        Some((rate, self.age_ms.max(start.age_ms.saturating_add(elapsed_ms as u32))))
    }
}

/// History for the single derived heading rate allowed per binding.
#[derive(Default, Debug)]
pub struct RateHistory {
    latest: Option<HeadingSample>,
    earlier: Option<HeadingSample>,
}
impl RateHistory {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn apply(&mut self, evaluation: &mut Evaluation, at_ms: u64, age_ms: u32, running: bool) {
        let previous = self.latest.take();
        let earlier = self.earlier.take();
        for &(quantity, heading) in &evaluation.rates {
            let (value, age) = match heading {
                Value::Valid(h) if running => {
                    let sample = HeadingSample { at_ms, degrees: h, age_ms };
                    self.latest = Some(sample);
                    match previous.and_then(|previous| {
                        sample.rate_from(previous, MAX_HEADING_GAP_MS).map(|rate| (previous, rate))
                    }) {
                        Some((previous, (rate, age))) => {
                            self.earlier = Some(previous);
                            // The endpoint difference over both intervals is a
                            // time-weighted average, including at uneven frame rates.
                            let averaged = earlier
                                .and_then(|start| sample.rate_from(start, MAX_TURN_AVERAGE_MS))
                                .filter(|&(_, oldest_age)| age.max(oldest_age) < quantity.stale_after_ms());
                            let (rate, age) = averaged.map_or((rate, age), |(rate, oldest_age)| {
                                (rate, age.max(oldest_age))
                            });
                            (Value::Valid(rate), age)
                        }
                        None => (Value::Missing, age_ms),
                    }
                }
                Value::Failed if running => (Value::Failed, age_ms),
                _ => (Value::Missing, age_ms),
            };
            evaluation
                .measurements
                .push(Measurement {
                    key: Key::primary(quantity),
                    value,
                    age_ms: age,
                })
                .expect("validated unique outputs");
        }
    }
}

fn standard_pressure_altitude(msl_m: f64, reference_mmhg: f64) -> Option<f64> {
    // U.S. Standard Atmosphere 1976, through the lower stratosphere. Scale
    // its pressure profile by the simulator's reported reference pressure.
    const BASE_K: f64 = 288.15;
    const LAPSE: f64 = 0.0065;
    const EXPONENT: f64 = 5.25588;
    const TROPOPAUSE_M: f64 = 11_000.;
    const SCALE_HEIGHT_M: f64 = 6_341.62;
    const EARTH_RADIUS_M: f64 = 6_356_766.;
    if !(-3048.0..=20_000.).contains(&msl_m)
        || !Quantity::AtmosphereReferenceInHg.accepts(reference_mmhg / 25.4)
    {
        return None;
    }
    let height = EARTH_RADIUS_M * msl_m / (EARTH_RADIUS_M + msl_m);
    let tropopause_ratio = (1. - LAPSE * TROPOPAUSE_M / BASE_K).powf(EXPONENT);
    let standard_ratio = if height <= TROPOPAUSE_M {
        (1. - LAPSE * height / BASE_K).powf(EXPONENT)
    } else {
        tropopause_ratio * (-(height - TROPOPAUSE_M) / SCALE_HEIGHT_M).exp()
    };
    let ratio = standard_ratio * reference_mmhg / 760.;
    let altitude = if ratio >= tropopause_ratio {
        BASE_K / LAPSE * (1. - ratio.powf(1. / EXPONENT))
    } else {
        TROPOPAUSE_M - SCALE_HEIGHT_M * (ratio / tropopause_ratio).ln()
    };
    (altitude <= 20_000.).then_some(altitude / 0.3048)
}

pub fn legacy_f15c() -> Bindings {
    serde_json::from_str(include_str!("../profiles/f15c-bindings.json"))
        .expect("bundled F-15C mappings")
}
pub fn f15c() -> Bindings {
    let mut binding = legacy_f15c();
    let reference_mmhg = binding.sources.len();
    binding.sources.push(Source {
        reader: Reader::DcsExport { name: "atmosphere_pressure".to_owned() },
        range: Some([508., 889.]),
        exclude_max: false,
    });
    binding.mappings.extend([
        Mapping {
            quantity: QuantityId(Quantity::AtmosphereReferenceInHg),
            operation: Operation::Linear { input: reference_mmhg, factor: 1. / 25.4, offset: 0., wrap: None },
            failure: None,
            range: None,
        },
        Mapping {
            quantity: QuantityId(Quantity::PressureAltitudeFt),
            operation: Operation::StandardPressureAltitude { msl_m: 5, reference_mmhg },
            failure: None,
            range: None,
        },
    ]);
    binding.reference = "DCS native exports. Pressure altitude estimated from atmosphere reference pressure and geometric height using U.S. Standard Atmosphere 1976. Cockpit barometer setting unavailable.".into();
    binding
}
pub fn dcs_standard(identity: &str) -> Bindings {
    let mut binding = f15c();
    binding.identifiers = vec![identity.to_owned()];
    binding
}
pub const DCS_DEFAULT_ID: &str = "*";
pub const F4E: &str = "F-4E-45MC";
pub const F5_FULL: &str = "F-5E-3";
pub const F5_FC: &str = "F-5E-3_FC";

pub fn phantom() -> Bindings {
    let mut binding = dcs_standard(F4E);
    let slip = binding.sources.iter_mut().find(|source| {
        matches!(&source.reader, Reader::DcsExport { name } if name == "slip")
    }).expect("standard DCS binding includes slip");
    slip.reader = Reader::DcsArgument { device: 0, argument: 420 };
    slip.range = Some([-1., 1.]);
    binding.reference = "Heatblur F-4E pilot slip ball (cockpit argument 420, documented by DCS-BIOS). Remaining readings use standard DCS exports.".into();
    binding
}

pub fn legacy_f5() -> Bindings {
    let mut binding = dcs_standard(F5_FULL);
    // The clickable F-5E has an AAU-34/A. Its needle makes one turn
    // per 1,000 feet. The two coarse drums supply the thousands.
    binding.sources.pop();
    binding.mappings.retain(|m| {
        !matches!(m.quantity.0, Quantity::AtmosphereReferenceInHg | Quantity::PressureAltitudeFt | Quantity::SeaLevelAltitudeFt)
    });
    for argument in [11, 520, 10, 56, 57, 58, 59] {
        binding.sources.push(Source {
            reader: Reader::DcsArgument { device: 0, argument },
            range: Some([0., 1.]),
            exclude_max: true,
        });
    }
    let drum = |input, factor| Term { input, factor, digit_steps: Some(10) };
    binding.mappings.extend([
        Mapping {
            quantity: QuantityId(Quantity::IndicatedAltitudeFt),
            operation: Operation::Sum {
                terms: vec![drum(9, 10_000.), drum(10, 1000.), Term { input: 11, factor: 1000., digit_steps: None }],
                offset: 0.,
            },
            failure: None,
            range: Some([0., 65_000.]),
        },
        Mapping {
            quantity: QuantityId(Quantity::BarometerInHg),
            operation: Operation::Sum {
                terms: vec![drum(12, 10.), drum(13, 1.), drum(14, 0.1), drum(15, 0.01)],
                offset: 0.,
            },
            failure: None,
            range: Some([28.1, 31.]),
        },
    ]);
    binding.reference = "F-5E-3 AAU-34/A cockpit arguments documented by DCS-BIOS. Turn rate from true-heading changes; slip from DCS native export. Live cockpit comparison pending.".into();
    binding
}

pub fn f5() -> Bindings {
    let mut binding = legacy_f5();
    // The cockpit altimeter already provides altitude. Reuse the unused
    // geometric altitude slot to stay within the exporter's 16-reader limit.
    let cockpit = 5;
    let native = 7;
    let slip_range = Some([-1., 1.]);
    binding.sources[cockpit] = Source {
        reader: Reader::DcsArgument { device: 0, argument: 3 },
        range: slip_range,
        exclude_max: false,
    };
    binding.sources[native].range = slip_range;
    binding.mappings.iter_mut()
        .find(|mapping| mapping.quantity.0 == Quantity::SlipBall)
        .expect("standard DCS binding includes slip")
        .operation = Operation::FirstValid { primary: cockpit, fallback: native };
    binding.reference = "F-5E-3 AAU-34/A cockpit arguments documented by DCS-BIOS. Slip ball argument 3 from DCS-ExportScripts with native slip as fallback. Turn rate from true-heading changes.".into();
    binding
}

pub fn dcs_stock() -> [Bindings; 6] {
    [f15c(), hornet(), f5(), dcs_standard(F5_FC), phantom(), dcs_standard(DCS_DEFAULT_ID)]
}
pub fn hornet() -> Bindings {
    serde_json::from_str(include_str!("../profiles/hornet-bindings.json"))
        .expect("bundled Hornet mappings")
}
pub fn msfs_standard() -> Bindings {
    serde_json::from_str(include_str!("../profiles/msfs-standard-bindings.json"))
        .expect("bundled MSFS mappings")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiger_ball_prefers_the_cockpit_and_rejects_out_of_range_readings() {
        let binding = f5();
        let mut raw = [None; 16];
        let ball = |raw: &[Option<f64>]| binding.evaluate(raw, 0).measurements
            .get(Key::primary(Quantity::SlipBall)).unwrap().value;
        assert_eq!(ball(&raw), Value::Missing);
        raw[7] = Some(-0.3);
        assert_eq!(ball(&raw), Value::Valid(-0.3));
        raw[5] = Some(0.);
        assert_eq!(ball(&raw), Value::Valid(0.));
        raw[5] = Some(1.01);
        assert_eq!(ball(&raw), Value::Valid(-0.3));
        raw[7] = Some(-1.01);
        assert_eq!(ball(&raw), Value::Missing);
    }

    #[test]
    fn short_turn_average_smooths_jitter_and_recovers_promptly() {
        let mut history = RateHistory::default();
        let mut sample = |at_ms, heading, age_ms, running| {
            let mut evaluation = Evaluation {
                measurements: Measurements::new(),
                rates: vec![(Quantity::TurnRateDps, heading)],
            };
            history.apply(&mut evaluation, at_ms, age_ms, running);
            evaluation.measurements.get(Key::primary(Quantity::TurnRateDps)).unwrap()
        };
        let rate = |measurement: Measurement, expected: f64, expected_age: u32| {
            let Value::Valid(value) = measurement.value else {
                panic!("expected a turn reading");
            };
            assert!((value - expected).abs() < 1e-8, "{value} vs {expected}");
            assert_eq!(measurement.age_ms, expected_age);
        };
        assert_eq!(sample(0, Value::Valid(359.96), 5, true).value, Value::Missing);
        rate(sample(20, Value::Valid(0.04), 2, true), 4.0, 25);
        rate(sample(40, Value::Valid(0.08), 2, true), 3.0, 45);
        rate(sample(60, Value::Valid(0.16), 2, true), 3.0, 42);
        rate(sample(80, Value::Valid(0.20), 2, true), 3.0, 42);
        sample(100, Value::Valid(0.14), 2, true);
        rate(sample(120, Value::Valid(0.08), 2, true), -3.0, 42);

        assert_eq!(sample(130, Value::Missing, 1, false).value, Value::Missing);
        assert_eq!(sample(140, Value::Valid(1.0), 2, true).value, Value::Missing);
        rate(sample(160, Value::Valid(1.1), 2, true), 5.0, 22);
        // A widely spaced sample uses the recent pair without waiting.
        rate(sample(270, Value::Valid(1.32), 2, true), 2.0, 112);
        // An unusually old endpoint cannot make a fresh pair stale.
        sample(280, Value::Valid(1.34), 185, true);
        sample(300, Value::Valid(1.38), 2, true);
        rate(sample(320, Value::Valid(1.46), 2, true), 4.0, 22);
    }

    #[test]
    fn installed_default_dcs_data_matches_the_runtime_profiles() {
        let mut expected = String::from("RFI_BINDINGS1\n");
        for profile in dcs_stock() {
            expected.push_str(&profile.dcs_manifest().unwrap());
        }
        assert_eq!(
            include_str!("../../../integrations/dcs/RoundInstrumentsProfiles.rfi")
                .replace("\r\n", "\n"),
            expected
        );
    }
    #[test]
    fn imported_third_aircraft_uses_the_same_engine_and_manifest_without_code_changes() {
        let mut json = serde_json::to_value(f15c()).unwrap();
        json["identifiers"] = serde_json::json!(["Fixture Jet"]);
        let p: Bindings = serde_json::from_value(json).unwrap();
        p.validate(true).unwrap();
        assert!(p.matches("Fixture Jet") && !p.matches("F-15C"));
        assert!(p.dcs_manifest().unwrap().contains("46697874757265204a6574"));
        let result = p.evaluate(
            &[
                Some(0.),
                Some(0.),
                Some(231.5),
                Some(-0.1),
                Some(5.08),
                Some(3048.),
                Some(1.25),
                Some(-0.3),
                Some(0.),
            ],
            20,
        );
        assert!(matches!(
            result
                .measurements
                .get(Key::primary(Quantity::MachNumber))
                .unwrap()
                .value,
            Value::Valid(1.25)
        ));
        assert!(result
            .measurements
            .get(Key::primary(Quantity::IndicatedAltitudeFt))
            .is_none());
    }
    #[test]
    fn tiger_cockpit_altitude_and_pressure_use_normalized_drums() {
        let profile = f5();
        profile.validate(true).unwrap();
        let mut raw = [
            Some(0.1), Some(-0.2), Some(231.5), Some(-0.1), Some(5.08),
            Some(3048.), Some(0.85), Some(-0.3), Some(0.75),
            Some(0.1), Some(0.699999988), Some(0.345),
            Some(0.3), Some(0.), Some(0.699999988), Some(0.2),
        ];
        let measured = profile.evaluate(&raw, 20).measurements;
        assert_eq!(measured.get(Key::primary(Quantity::IndicatedAltitudeFt)).unwrap().value, Value::Valid(17_345.));
        let Value::Valid(baro) = measured.get(Key::primary(Quantity::BarometerInHg)).unwrap().value else {
            panic!("missing cockpit pressure");
        };
        assert!((baro - 30.72).abs() < 1e-8);
        raw[10] = None;
        let missing = profile.evaluate(&raw, 20).measurements;
        assert_eq!(missing.get(Key::primary(Quantity::IndicatedAltitudeFt)).unwrap().value, Value::Missing);
    }
    #[test]
    fn invalid_readers_indices_duplicate_outputs_and_executable_fields_are_rejected() {
        let p = f15c();
        p.validate(true).unwrap();
        let mut bad = p.clone();
        bad.sources[0].reader = Reader::DcsExport {
            name: "os.execute".into(),
        };
        assert!(bad.validate(true).is_err());
        let mut bad = p.clone();
        bad.mappings.push(bad.mappings[0].clone());
        assert!(bad.validate(true).is_err());
        let mut bad = p.clone();
        bad.mappings[0].operation = Operation::Linear {
            input: 99,
            factor: 1.,
            offset: 0.,
            wrap: None,
        };
        assert!(bad.validate(true).is_err());
        let mut json = serde_json::to_value(p).unwrap();
        json["script"] = serde_json::json!("anything");
        assert!(serde_json::from_value::<Bindings>(json).is_err());
        assert!(msfs_standard().validate(false).is_ok());
        assert!(hornet().validate(true).is_ok());
        let mut mislabeled = f15c();
        mislabeled.mappings[5].quantity = QuantityId(Quantity::IndicatedAltitudeFt);
        assert!(mislabeled.validate(true).is_err());
    }
}
