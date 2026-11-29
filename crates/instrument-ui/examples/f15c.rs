//! Deterministic F-15C display review images; no simulator or device is opened.
use instrument_core::{App, Command, Instrument, Quality, Reading, device::Uuid, gauge_profile};
use instrument_ui::{Snapshot, render::draw_frame};
use std::{fs, io::{self, Write}};
fn main() -> io::Result<()> {
    fs::create_dir_all("output/f15c")?;
    let mut app=App::new();app.apply(Command::LevelPreset).unwrap();app.tick(0);
    let r=|value|Reading{value:Some(value),quality:Quality::Valid,age_ms:Some(0)};
    let mut s=Snapshot::from_app(&app);
    s.external=true;s.external_attitude=true;s.source_running=true;s.source_label="DCS WORLD";
    s.altitude=r(25000.);s.altitude_is_msl=true;s.baro_inhg=f32::NAN;
    s.ias=r(450.);s.mach=Some(r(1.25));s.turn_rate=r(3.);s.ball=r(-0.3);
    s.gauge_profile=Some(gauge_profile::Profile{id:Uuid::v4([1;16]),revision:1,airspeed_max:1000,linear:true,limits:None,vsi_max:6000});
    for (name,gauge) in [("airspeed",Instrument::Airspeed),("altitude",Instrument::Altimeter),("turn",Instrument::Turn),("combined",Instrument::Consolidated),("debug",Instrument::Debug)] {
        s.selected=gauge;
        let mut pixels=vec![0;480*480];draw_frame(&mut pixels,480,480,s,false);
        let mut file=fs::File::create(format!("output/f15c/{name}.ppm"))?;
        write!(file,"P6\n480 480\n255\n")?;
        for p in pixels {file.write_all(&[(((p>>11)&31)*255/31)as u8,(((p>>5)&63)*255/63)as u8,((p&31)*255/31)as u8])?;}
    }
    Ok(())
}
