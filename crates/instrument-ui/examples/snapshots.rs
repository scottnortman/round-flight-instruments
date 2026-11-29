use instrument_core::{Instrument, Quality, Reading};
use instrument_ui::{raster::Framebuffer, render, Snapshot};
use std::{fs, io::Write};
fn main() -> std::io::Result<()> {
    fs::create_dir_all("output/gauge")?;
    for size in [240u32, 480, 720] {
        for (label, quality, value, baro) in [
            ("valid", Quality::Valid, Some(4520.), 29.92),
            ("manual-8500", Quality::Valid, Some(8500.), 29.92),
            ("zero", Quality::Valid, Some(0.), 29.92),
            ("negative", Quality::Valid, Some(-100.), 29.92),
            ("baro", Quality::Valid, Some(4520.), 30.92),
            ("baro-pressed", Quality::Valid, Some(4520.), 29.92),
            ("baro-editor", Quality::Valid, Some(4520.), 29.92),
            ("missing", Quality::Missing, None, 29.92),
            ("stale", Quality::Stale, None, 29.92),
            ("failed", Quality::Failed, None, 29.92),
        ] {
            let mut pixels = vec![0u16; (size * size) as usize];
            render::draw(
                &mut Framebuffer::new(&mut pixels, size, size).unwrap(),
                Snapshot {
                    device: instrument_core::device::Info::default(),
                altitude_is_msl: false, atmosphere_reference: None, mach: None,
                    heading: instrument_core::Reading { value: Some(0.), quality: instrument_core::Quality::Valid, age_ms: Some(0) },
                    vsi: instrument_core::Reading { value: Some(0.), quality: instrument_core::Quality::Valid, age_ms: Some(0) },
                    ias: instrument_core::Reading { value: Some(120.), quality: instrument_core::Quality::Valid, age_ms: Some(0) },
                    turn_rate: Reading {
                        value: Some(0.),
                        quality: Quality::Valid,
                        age_ms: Some(0),
                    },
                    ball: Reading {
                        value: Some(0.),
                        quality: Quality::Valid,
                        age_ms: Some(0),
                    },
                    pitch: Reading {
                        value: Some(0.),
                        quality: Quality::Valid,
                        age_ms: Some(0),
                    },
                    roll: Reading {
                        value: Some(0.),
                        quality: Quality::Valid,
                        age_ms: Some(0),
                    },
                    imu_bench: false,
                    imu_last_good: None,
                    external: false,
                    external_attitude: false,
                    source_running: false,
                    source_session: 0,
                    source_sequence: 0,
                    source_received_ms: 0,
                    pressure_altitude: instrument_core::Reading {value: Some(4520.), quality: Quality::Valid, age_ms: Some(0)},
                    baro_age_ms: None,
                    calibration: None,
            gauge_profile: None,
                    baro_quality: Quality::Valid,
                    source_label: "SIM INPUT",
                    kollsman_pressed: label == "baro-pressed",
                    altitude_hidden: false,
                    menu: None,
                    center_pressed: false,
                    selected: Instrument::Altimeter,
                    altitude: Reading {
                        value,
                        quality,
                        age_ms: Some(0),
                    },
                    editor: if label == "baro-editor" {
                        Some(instrument_ui::interaction::EditorView {
                            cents: 2993,
                            pressed: None,
                        })
                    } else {
                        None
                    },
                    baro_inhg: baro,
                },
            );
            let mut file = fs::File::create(format!("output/gauge/{label}-{size}.ppm"))?;
            write!(file, "P6\n{size} {size}\n255\n")?;
            let rgb: Vec<u8> = pixels
                .iter()
                .flat_map(|&p| {
                    [
                        (((p >> 11) & 31) * 255 / 31) as u8,
                        (((p >> 5) & 63) * 255 / 63) as u8,
                        ((p & 31) * 255 / 31) as u8,
                    ]
                })
                .collect();
            file.write_all(&rgb)?;
        }
    }
    Ok(())
}
