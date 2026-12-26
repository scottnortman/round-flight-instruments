use instrument_core::{gauge_profile::Profile, App, Command, Instrument, Quality, Reading};
use instrument_ui::{indexed, navigation, render, Snapshot};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 480;
const PIXELS: usize = (WIDTH * HEIGHT) as usize;

fn reading(value: f32) -> Reading {
    Reading {
        value: Some(value),
        quality: Quality::Valid,
        age_ms: Some(0),
    }
}

#[test]
fn indexed_frames_match_rgb565_pixel_for_pixel() {
    let mut app = App::new();
    app.apply(Command::LevelPreset).unwrap();
    app.tick(0);
    let mut reference = vec![0u16; PIXELS];
    let mut indices = vec![0u8; PIXELS];
    let mut palette = [0; indexed::PALETTE_LEN];
    const BAND_PIXELS: usize = WIDTH as usize * 8;
    let mut expanded = [0u16; BAND_PIXELS];
    let mut high_water = 0;

    let mut check = |snapshot: Snapshot, pattern| {
        assert!(render::draw_frame(
            &mut reference,
            WIDTH,
            HEIGHT,
            snapshot,
            pattern
        ));
        let used =
            indexed::draw_frame(&mut indices, &mut palette, WIDTH, HEIGHT, snapshot, pattern)
                .unwrap_or_else(|e| {
                    panic!(
                        "{:?}, pitch {:?}, roll {:?}, {:?}: {e:?}",
                        snapshot.selected,
                        snapshot.pitch.value,
                        snapshot.roll.value,
                        snapshot.displayed_quality()
                    )
                });
        high_water = high_water.max(used);
        for (source, expected) in indices
            .chunks(BAND_PIXELS)
            .zip(reference.chunks(BAND_PIXELS))
        {
            assert!(indexed::expand(source, &palette, &mut expanded));
            assert_eq!(expanded, expected, "{:?}", snapshot.selected);
        }
    };

    for gauge in Instrument::ALL {
        app.apply(Command::Select(gauge)).unwrap();
        let mut snapshot = Snapshot::from_app(&app);
        check(snapshot, false);

        snapshot.external = true;
        snapshot.source_running = true;
        snapshot.source_label = "MSFS";
        snapshot.ias = reading(128.);
        snapshot.altitude = reading(6720.);
        snapshot.pressure_altitude = reading(6590.);
        snapshot.heading = reading(123.);
        snapshot.vsi = reading(-800.);
        snapshot.turn_rate = reading(2.6);
        snapshot.ball = reading(-0.4);
        snapshot.gauge_profile = Some(Profile {
            id: instrument_core::device::Uuid::parse("00000000-0000-4000-8000-000000000001")
                .unwrap(),
            revision: 1,
            airspeed_max: 200,
            linear: true,
            limits: Some([45., 54., 100., 125., 165.]),
            vsi_max: 3000,
        });
        for (pitch, roll) in [
            (-45., -85.),
            (-12., 29.),
            (0., 0.),
            (18., -38.),
            (70., 130.),
        ] {
            snapshot.pitch = reading(pitch);
            snapshot.roll = reading(roll);
            check(snapshot, false);
        }

        snapshot.source_label = "DCS";
        snapshot.mach = Some(reading(0.78));
        snapshot.altitude_is_msl = true;
        check(snapshot, false);
        check(snapshot.aged(1200), false);
    }

    let mut snapshot = Snapshot::from_app(&app);
    for info in [false, true] {
        snapshot.menu = Some(navigation::View {
            info,
            context: navigation::Context::from_app(&app),
            generation: 1,
            pressed: Some(navigation::Button::Cancel),
        });
        check(snapshot, false);
    }
    check(snapshot, true);
    println!(
        "Peak palette occupancy: {high_water}/{}",
        indexed::PALETTE_LEN
    );
}
