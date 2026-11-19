//! Read-only AAU-52 standby instrument bindings for the exact stock Hornet.
//! Raw cockpit drum positions are not altitude/QNH until decoded here.
use simulator_link::measurements::Quantity;

pub(super) const AIRCRAFT_HEX: &str = "46412d3138435f686f726e6574"; // FA-18C_hornet

pub(super) fn readings(raw: [Option<f64>; 7]) -> [(Quantity, Option<f64>); 3] {
    let [ten_thousands, thousands, pointer, coarse, tenths, hundredths, slip] = raw;
    // Cyclic drum endpoints have ambiguous wrap semantics. Leave them missing
    // until live captures establish their behavior instead of fabricating zero.
    let digit = |v: Option<f64>, steps: f64| v.filter(|v| *v < 1.).map(|v| (v * steps).floor());
    let altitude = digit(ten_thousands, 10.)
        .zip(digit(thousands, 10.))
        .zip(pointer.filter(|v| *v < 1.))
        .map(|((high, low), needle)| high * 10000. + low * 1000. + needle * 1000.)
        // Wrapped negative altitude is indistinguishable from high positive
        // digits in these arguments. That region is not qualified yet.
        .filter(|v| (0. ..=65000.).contains(v));
    let qnh = digit(coarse, 5.)
        .zip(digit(tenths, 10.))
        .zip(digit(hundredths, 10.))
        .map(|((whole, tenth), hundredth)| 26. + whole + tenth / 10. + hundredth / 100.);
    [
        (Quantity::IndicatedAltitudeFt, altitude),
        (Quantity::BarometerInHg, qnh),
        (Quantity::SlipBall, slip),
    ]
}
