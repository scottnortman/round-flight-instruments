#![no_std]

use core::{panic::PanicInfo, slice};
use instrument_core::{gauge_profile::Profile, App, Command, Instrument, Quality, Reading};
use instrument_ui::{indexed, Snapshot};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 480;

extern "C" {
    fn rfi_probe_panic() -> !;
}

#[panic_handler]
fn panic(_info: &PanicInfo<'_>) -> ! {
    // The Pico SDK owns the panic reporting and idle loop.
    unsafe { rfi_probe_panic() }
}

fn valid(value: f32) -> Reading {
    Reading {
        value: Some(value),
        quality: Quality::Valid,
        age_ms: Some(0),
    }
}

/// Returns the number of palette entries used, or zero on error.
///
/// # Safety
/// `indices` and `palette` point to disjoint, initialized arrays of 480×480 bytes
/// and 256 u16s. The caller has exclusive writable access until this returns.
#[no_mangle]
pub unsafe extern "C" fn rfi_render_probe_frame(
    indices: *mut u8,
    palette: *mut [u16; indexed::PALETTE_LEN],
    screen: u32,
    elapsed_ms: u32,
) -> u32 {
    let pattern = screen == 0;
    let gauge = Instrument::ALL
        .get(screen.wrapping_sub(1) as usize)
        .copied()
        .unwrap_or(Instrument::Altimeter);
    let mut app = App::new();
    app.apply(Command::LevelPreset).unwrap();
    app.apply(Command::Select(gauge)).unwrap();
    let mut s = Snapshot::from_app(&app);
    let t = elapsed_ms as f32 * 0.001;
    let wave = libm::sinf(t * 0.9);
    s.source_label = "DEMO AUTO";
    s.altitude = valid(4500. + 2800. * wave);
    s.pressure_altitude = s.altitude;
    s.ias = valid(125. + 43. * wave);
    s.pitch = valid(30. * libm::sinf(t * 0.8));
    s.roll = valid(115. * libm::sinf(t * 1.2));
    s.heading = valid((t * 28.) % 360.);
    s.vsi = valid(1600. * wave);
    s.turn_rate = valid(3. * wave);
    s.ball = valid(0.65 * libm::sinf(t));
    s.gauge_profile = Some(Profile {
        id: instrument_core::device::Uuid::parse("00000000-0000-4000-8000-000000000001").unwrap(),
        revision: 1,
        airspeed_max: 200,
        linear: true,
        limits: Some([45., 54., 100., 125., 165.]),
        vsi_max: 3000,
    });
    let data = unsafe { slice::from_raw_parts_mut(indices, (WIDTH * HEIGHT) as usize) };
    let colors = unsafe { &mut *palette };
    indexed::draw_frame(data, colors, WIDTH, HEIGHT, s, pattern).unwrap_or(0) as u32
}
