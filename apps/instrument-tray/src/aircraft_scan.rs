//! Read installed aircraft metadata without loading simulator code.
use aircraft_profiles::{
    aircraft_bindings,
    store::{DiscoveryResult, Store},
    Airspeed, AirspeedLimits, AirspeedScale, Gauges, Profile, Simulator,
};
use instrument_core::device::Uuid;
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    System::{Com::CoCreateGuid, Registry::*},
};

pub(crate) fn uuid() -> io::Result<Uuid> {
    let mut id = windows_sys::core::GUID::default();
    // SAFETY: live GUID output. CoCreateGuid does not need a COM apartment.
    if unsafe { CoCreateGuid(&mut id) } < 0 {
        return Err(io::Error::other("Could not generate a profile UUID."));
    }
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&id.data1.to_be_bytes());
    bytes[4..6].copy_from_slice(&id.data2.to_be_bytes());
    bytes[6..8].copy_from_slice(&id.data3.to_be_bytes());
    bytes[8..].copy_from_slice(&id.data4);
    Ok(Uuid::v4(bytes))
}

pub(crate) fn start_catalog_scan(
    root: PathBuf,
    saved_games: Vec<PathBuf>,
    custom: Option<PathBuf>,
) -> io::Result<Receiver<io::Result<DiscoveryResult>>> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("aircraft-catalog".into())
        .spawn(move || {
            let scan = |simulator| {
                Scan {
                    simulator,
                    dcs_saved_games: saved_games.clone(),
                }
                .discover(custom.clone(), uuid)
            };
            let result = (|| {
                let mut profiles = scan(Simulator::Dcs)?;
                profiles.extend(scan(Simulator::Msfs2020)?);
                let store = Store::open(root)?;
                // An editor or connector can briefly hold the shared profile lock.
                for _ in 0..10 {
                    match store.add_discovered(profiles.clone()) {
                        Err(error) if error.raw_os_error() == Some(32) => {
                            thread::sleep(Duration::from_millis(50));
                        }
                        result => return result,
                    }
                }
                store.add_discovered(profiles)
            })();
            let _ = sender.send(result);
        })?;
    Ok(receiver)
}

struct Scan {
    simulator: Simulator,
    dcs_saved_games: Vec<PathBuf>,
}

impl Scan {
    fn discover(
        &self,
        folder: Option<PathBuf>,
        uuid: impl Fn() -> io::Result<Uuid>,
    ) -> io::Result<Vec<Profile>> {
        let mut profiles = Vec::new();
        match self.simulator {
            Simulator::Dcs => {
                let roots = folder.map_or_else(dcs_roots, |p| vec![p]);
                let mut aircraft = std::collections::BTreeMap::new();
                for root in roots.iter().chain(self.dcs_saved_games.iter()) {
                    for directory in ["Mods/aircraft", "CoreMods/aircraft"] {
                        for module in directories(&root.join(directory)) {
                            let Some(package) = folder_name(&module) else {
                                continue;
                            };
                            let Some(entry) = read_text(&module.join("entry.lua")) else {
                                continue;
                            };
                            for name in flyable_names(&entry) {
                                aircraft.entry(name).or_insert_with(|| package.clone());
                            }
                            // Some combined modules register flyables in separate files.
                            for input in directories(&module.join("Input")) {
                                if let Some(name) = folder_name(&input).filter(|name| {
                                    valid_id(name, 64)
                                        && !name.eq_ignore_ascii_case("common")
                                        && (input.join("joystick/default.lua").is_file()
                                            || input.join("keyboard/default.lua").is_file())
                                }) {
                                    aircraft.entry(name).or_insert_with(|| package.clone());
                                }
                            }
                        }
                    }
                }
                for (name, package) in aircraft {
                    let mut p = Profile::dcs_aircraft(uuid()?, &name, &package);
                    // Put the exact ownship identity in the variant for new scans.
                    p.aircraft.variant = name;
                    profiles.push(p);
                }
            }
            Simulator::Msfs2020 => {
                let roots = folder.map_or_else(msfs_roots, |p| vec![p]);
                for root in roots {
                    let mut models = Vec::new();
                    let mut base_models = BTreeMap::new();
                    for packages in msfs_package_folders(&root) {
                        for package in directories(&packages) {
                            let Some(package_name) = folder_name(&package) else {
                                continue;
                            };
                            for model in directories(&package.join("SimObjects/Airplanes")) {
                                let Some(model_name) = folder_name(&model) else {
                                    continue;
                                };
                                base_models
                                    .entry(model_name.to_ascii_lowercase())
                                    .and_modify(|path| *path = None)
                                    .or_insert_with(|| Some(model.clone()));
                                models.push((model, package_name.clone(), model_name));
                            }
                        }
                    }
                    for (model, package, variant) in models {
                        let Some(config) = read_text(&model.join("aircraft.cfg")) else {
                            continue;
                        };
                        let base = msfs_base_model(&config)
                            .and_then(|name| base_models.get(&name))
                            .and_then(Option::as_ref)
                            .filter(|base| *base != &model);
                        let read_cfg = |name| {
                            read_text(&model.join(name))
                                .or_else(|| base.and_then(|path| read_text(&path.join(name))))
                        };
                        let cockpit = read_cfg("cockpit.cfg");
                        let flight_model = read_cfg("flight_model.cfg");
                        let airspeed = msfs_airspeed(
                            cockpit.as_deref().unwrap_or(""),
                            flight_model.as_deref().unwrap_or(&config),
                        );
                        for titles in msfs_titles(&config).chunks(32) {
                            let mut p = Profile::new(uuid()?);
                            p.name = titles[0].chars().take(100).collect();
                            p.aircraft.package = package.clone();
                            p.aircraft.variant = variant.clone();
                            p.gauges.airspeed = airspeed.clone();
                            let mut bindings = aircraft_bindings::msfs_standard();
                            bindings.identifiers = titles.to_vec();
                            p.bindings = Some(bindings);
                            profiles.push(p);
                        }
                    }
                }
            }
            Simulator::Msfs2024 => {
                return Err(io::Error::other(
                    "Aircraft scanning supports DCS World and MSFS 2020.",
                ))
            }
        }
        Ok(profiles)
    }
}

fn cfg_entries<'a>(config: &'a str, section: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let mut in_section = false;
    config
        .lines()
        .map(|line| line.split(';').next().unwrap_or("").trim())
        .filter_map(move |line| {
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
            {
                in_section = name.trim().eq_ignore_ascii_case(section);
                None
            } else {
                line.split_once('=')
                    .filter(|_| in_section)
                    .map(|(key, value)| (key.trim(), value.trim()))
            }
        })
}

fn msfs_base_model(config: &str) -> Option<String> {
    use std::path::Component;
    let (_, value) = cfg_entries(config, "VARIATION")
        .find(|(key, _)| key.eq_ignore_ascii_case("base_container"))?;
    let value = quoted(value).map_or(value, |(path, _)| path);
    let mut parts = Path::new(value).components();
    // A livery can reference a sibling in the simulator's virtual aircraft
    // directory. Resolve that name only among the models already discovered.
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Component::ParentDir), Some(Component::Normal(name)), None) => {
            Some(name.to_str()?.to_ascii_lowercase())
        }
        _ => None,
    }
}

fn cfg_speeds(config: &str, section: &str) -> BTreeMap<String, f32> {
    cfg_entries(config, section)
        .filter_map(|(key, value)| {
            let speed = value
                .parse::<f32>()
                .ok()
                .filter(|value| (0.0..=1000.0).contains(value))?;
            Some((key.to_ascii_lowercase(), speed))
        })
        .collect()
}

fn msfs_airspeed(cockpit: &str, flight_model: &str) -> Airspeed {
    let panel = cfg_speeds(cockpit, "AIRSPEED");
    let model = cfg_speeds(flight_model, "REFERENCE SPEEDS");
    let published =
        |values: &BTreeMap<String, f32>, key| values.get(key).copied().filter(|speed| *speed > 0.);
    let panel_speed = |key| published(&panel, key);
    let model_speed = |key| published(&model, key);
    let scale_from = |speed: f32| (speed.max(40.) / 10.).ceil() as u16 * 10;
    let scale = [
        panel_speed("max"),
        model_speed("airspeed_indicator_max"),
        model_speed("max_indicated_speed"),
    ]
    .into_iter()
    .flatten()
    .find(|speed| *speed >= 40.);
    let mut airspeed = Gauges::default().airspeed;
    if let Some(scale) = scale {
        airspeed.full_scale_kias = scale_from(scale);
        airspeed.scale = AirspeedScale::Linear;
    }

    let panel_limits = (|| {
        let vno = panel_speed("green_end")?;
        let vne = panel_speed("yellow_end").or_else(|| panel_speed("red_start"))?;
        // The round face has contiguous green/yellow bands and one red line.
        if panel_speed("yellow_start").is_some_and(|speed| (speed - vno).abs() > 0.05)
            || panel_speed("red_start").is_some_and(|speed| (speed - vne).abs() > 0.05)
        {
            return None;
        }
        Some(AirspeedLimits {
            vs0: panel_speed("white_start")?,
            vs1: panel_speed("green_start")?,
            vfe: panel_speed("white_end")?,
            vno,
            vne,
        })
    })();
    let model_limits = (|| {
        Some(AirspeedLimits {
            vs0: model_speed("full_flaps_stall_speed")?,
            vs1: model_speed("flaps_up_stall_speed")?,
            vfe: model_speed("max_flaps_extended")?,
            vno: model_speed("normal_operating_speed")?,
            vne: model_speed("max_indicated_speed")?,
        })
    })();
    for (limits, reference) in [
        (panel_limits, "MSFS cockpit.cfg [AIRSPEED]"),
        (model_limits, "MSFS flight_model.cfg [REFERENCE SPEEDS]"),
    ] {
        let Some(limits) = limits else { continue };
        let candidate = Airspeed {
            full_scale_kias: scale_from(scale.unwrap_or(limits.vne).max(limits.vne)),
            scale: AirspeedScale::Linear,
            limits: Some(limits),
            limits_reference: reference.into(),
        };
        if candidate.validate().is_ok() {
            return candidate;
        }
    }
    airspeed
}

fn directories(path: &Path) -> Vec<PathBuf> {
    let mut directories: Vec<_> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            path.is_dir().then_some(path)
        })
        .collect();
    directories.sort_unstable();
    directories
}

fn read_text(path: &Path) -> Option<String> {
    const LIMIT: u64 = 512 * 1024;
    let file = fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    Some(String::from_utf8_lossy(bytes).into_owned())
}

fn folder_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    valid_id(name, 160).then(|| name.to_owned())
}

fn valid_id(value: &str, max: usize) -> bool {
    !value.trim().is_empty()
        && value.len() <= max
        && !value.contains('\u{fffd}')
        && !value.chars().any(char::is_control)
}

fn quoted(value: &str) -> Option<(&str, &str)> {
    let quote = value.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    value[1..].split_once(quote)
}

fn flyable_names(text: &str) -> Vec<String> {
    // Recognize literal calls only. Skip Lua comments and strings, including
    // long bracket strings, without ever executing the installed module.
    let mut text = text;
    let mut names = Vec::new();
    while !text.is_empty() {
        let comment = text.strip_prefix("--");
        let content = comment.unwrap_or(text);
        if let Some(rest) = content.strip_prefix('[') {
            let end = rest.bytes().take_while(|&c| c == b'=').count();
            if rest.as_bytes().get(end) == Some(&b'[') {
                let close = format!("]{}]", &rest[..end]);
                text = rest[end + 1..]
                    .split_once(&close)
                    .map_or("", |(_, tail)| tail);
                continue;
            }
        }
        if comment.is_some() {
            text = content.split_once('\n').map_or("", |(_, tail)| tail);
        } else if text.starts_with(['\'', '"']) {
            let quote = text.as_bytes()[0];
            let mut escaped = false;
            let end = text.as_bytes()[1..].iter().position(|&byte| {
                let done = !escaped && byte == quote;
                escaped = !escaped && byte == b'\\';
                done
            });
            text = end.map_or("", |index| &text[index + 2..]);
        } else {
            let token_length = text
                .bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                .count();
            if token_length == 0 {
                text = &text[text.chars().next().unwrap().len_utf8()..];
                continue;
            }
            let (token, tail) = text.split_at(token_length);
            text = tail;
            if token == "make_flyable" {
                if let Some((name, rest)) = tail
                    .trim_start()
                    .strip_prefix('(')
                    .and_then(|args| quoted(args.trim_start()))
                {
                    if valid_id(name, 64)
                        && !name.contains('\\')
                        && rest.trim_start().starts_with(',')
                    {
                        names.push(name.to_owned());
                    }
                }
            }
        }
    }
    names
}

fn msfs_titles(config: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut title = None;
    let mut selectable = true;
    let mut variant = false;
    for line in config.lines().map(str::trim).chain(["[]"]) {
        if let Some(section) = line.strip_prefix('[').and_then(|s| s.split_once(']')) {
            if let Some(name) = title.take().filter(|_| selectable) {
                result.push(name);
            }
            variant = section
                .0
                .to_ascii_lowercase()
                .strip_prefix("fltsim.")
                .is_some_and(|n| n.parse::<u32>().is_ok());
            selectable = true;
        } else if let Some((key, raw)) = line.split_once('=').filter(|_| variant) {
            let raw = raw.trim();
            let value =
                quoted(raw).map_or_else(|| raw.split(';').next().unwrap_or("").trim(), |(v, _)| v);
            if key.trim().eq_ignore_ascii_case("title") && valid_id(value, 127) {
                title = Some(value.to_owned());
            } else if key.trim().eq_ignore_ascii_case("isUserSelectable") {
                selectable = value != "0" && !value.eq_ignore_ascii_case("false");
            }
        }
    }
    result.sort_unstable();
    result.dedup();
    result
}

fn msfs_package_folders(root: &Path) -> Vec<PathBuf> {
    let mut candidates = if root.file_name().is_some_and(|name| {
        ["Community", "Steam", "OneStore"]
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
    }) {
        vec![root.to_owned()]
    } else {
        vec![
            root.join("Community"),
            root.join("Official/OneStore"),
            root.join("Official/Steam"),
        ]
    };
    candidates.retain(|path| path.is_dir());
    candidates
}

fn msfs_roots() -> Vec<PathBuf> {
    [
        ("APPDATA", "Microsoft Flight Simulator"),
        (
            "LOCALAPPDATA",
            "Packages/Microsoft.FlightSimulator_8wekyb3d8bbwe/LocalCache",
        ),
    ]
    .into_iter()
    .filter_map(|(var, suffix)| {
        let base = PathBuf::from(env::var_os(var)?).join(suffix);
        let config = read_text(&base.join("UserCfg.opt"));
        let configured = config.as_deref().and_then(|text| {
            text.lines()
                .filter_map(|line| {
                    quoted(
                        line.trim_start()
                            .strip_prefix("InstalledPackagesPath")?
                            .trim_start(),
                    )
                    .map(|(path, _)| PathBuf::from(path))
                    .filter(|path| path.is_absolute())
                })
                .last()
        });
        Some(configured.unwrap_or_else(|| base.join("Packages")))
    })
    .collect()
}

fn registry_path(root: HKEY, key: &str, name: &str) -> Option<PathBuf> {
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let mut buffer = [0u16; 32768];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    // The input strings and writable UTF-16 buffer outlive RegGetValueW.
    let success = unsafe {
        RegGetValueW(
            root,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    } == ERROR_SUCCESS;
    if !success {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0)?;
    Some(PathBuf::from(std::ffi::OsString::from_wide(&buffer[..end])))
        .filter(|path| path.is_absolute())
}

fn dcs_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for name in ["DCS World", "DCS World OpenBeta"] {
            let key = format!("Software\\Eagle Dynamics\\{name}");
            roots.extend(registry_path(hive, &key, "Path"));
        }
    }
    if let Some(program_files) = env::var_os("ProgramFiles") {
        let base = PathBuf::from(program_files).join("Eagle Dynamics");
        roots.extend(["DCS World", "DCS World OpenBeta"].map(|name| base.join(name)));
    }
    let steam = registry_path(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath")
        .or_else(|| env::var_os("ProgramFiles(x86)").map(|p| PathBuf::from(p).join("Steam")));
    if let Some(steam) = steam {
        let libraries = read_text(&steam.join("steamapps/libraryfolders.vdf"));
        let registered = libraries
            .iter()
            .flat_map(|text| text.lines())
            .filter_map(|line| {
                let (key, tail) = quoted(line.trim_start())?;
                let (path, _) = quoted(tail.trim_start())?;
                (key == "path")
                    .then(|| PathBuf::from(path.replace("\\\\", "\\")))
                    .filter(|p| p.is_absolute())
            });
        for library in std::iter::once(steam).chain(registered) {
            let steamapps = library.join("steamapps");
            if let Some(manifest) = read_text(&steamapps.join("appmanifest_223750.acf")) {
                let install_dir = manifest.lines().find_map(|line| {
                    let (key, tail) = quoted(line.trim_start())?;
                    let (name, _) = quoted(tail.trim_start())?;
                    (key == "installdir"
                        && !name.contains(['/', '\\', ':'])
                        && !matches!(name, "." | ".."))
                    .then_some(name)
                });
                roots.push(
                    steamapps
                        .join("common")
                        .join(install_dir.unwrap_or("DCSWorld")),
                );
            }
        }
    }
    roots.sort_unstable();
    roots.dedup();
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_uses_flyable_ids_and_selectable_titles() {
        let entry = r#"
            -- make_flyable("Comment", {})
            --[=[ make_flyable("Long comment", {}) ]=]
            local note = 'make_flyable("String", {})'
            make_flyable ("F-15C", {})
            make_flyable(
                'FA-18C_hornet', {})
            make_flyable(variable, {})
        "#;
        assert_eq!(flyable_names(entry), ["F-15C", "FA-18C_hornet"]);
        let config = r#"
            [FLTSIM.0]
            title = "Exact MSFS title ; livery" ; comment
            [fltsim.1]
            title = AI only
            isUserSelectable = 0
            [GENERAL]
            title = Ignore this
            [fltsim.2]
            title = Another title ; typical comment
        "#;
        assert_eq!(
            msfs_titles(config),
            ["Another title", "Exact MSFS title ; livery"]
        );
    }

    #[test]
    fn installed_aircraft_become_selectable_profiles_and_rescan_preserves_edits() {
        use aircraft_profiles::{selection::Catalog, store::Store};
        use std::{
            cell::Cell,
            time::{SystemTime, UNIX_EPOCH},
        };
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("rfi-aircraft-scan-{}-{stamp}", std::process::id()));
        let dcs = root.join("DCS World");
        let cliffs = dcs.join("Mods/aircraft/Flaming Cliffs");
        let eagle_input = cliffs.join("Input/F-15C/joystick");
        fs::create_dir_all(&eagle_input).unwrap();
        fs::write(eagle_input.join("default.lua"), "return {}").unwrap();
        fs::write(cliffs.join("entry.lua"), "dofile('another-file.lua')").unwrap();
        let saved = root.join("Saved Games/DCS");
        let mod_dir = saved.join("Mods/aircraft/FixtureJet");
        fs::create_dir_all(&mod_dir).unwrap();
        fs::write(mod_dir.join("entry.lua"), "make_flyable('Fixture-Jet', {})").unwrap();
        let msfs = root.join("Packages");
        let model = msfs.join("Official/Steam/fixture-package/SimObjects/Airplanes/Model");
        fs::create_dir_all(&model).unwrap();
        fs::write(
            model.join("aircraft.cfg"),
            "[FLTSIM.0]\ntitle=Exact Fixture\n[FLTSIM.1]\ntitle=Exact Livery\n",
        )
        .unwrap();
        fs::write(
            model.join("flight_model.cfg"),
            "[REFERENCE SPEEDS]\nmax_indicated_speed = 310\nairspeed_indicator_max = 287 ; KIAS\n[OTHER]\nairspeed_indicator_max=400\n",
        )
        .unwrap();

        let count = Cell::new(0u8);
        let uuid = || {
            count.set(count.get() + 1);
            Ok(Uuid::v4([count.get(); 16]))
        };
        let dcs_scan = Scan {
            simulator: Simulator::Dcs,
            dcs_saved_games: vec![saved],
        };
        let msfs_scan = Scan {
            simulator: Simulator::Msfs2020,
            dcs_saved_games: Vec::new(),
        };
        let store = Store::open(root.join("profiles")).unwrap();
        assert_eq!(
            store
                .add_discovered(dcs_scan.discover(Some(dcs.clone()), uuid).unwrap())
                .unwrap()
                .added,
            2
        );
        assert_eq!(
            store
                .add_discovered(msfs_scan.discover(Some(msfs.clone()), uuid).unwrap())
                .unwrap()
                .added,
            1
        );
        let catalog = Catalog::new(store.list().unwrap().profiles, false).unwrap();
        assert_eq!(
            catalog
                .selected("F-15C")
                .unwrap()
                .gauges
                .airspeed
                .full_scale_kias,
            1000
        );
        assert!(catalog.selected("Fixture-Jet").is_some());
        let original = catalog.selected("Exact Livery").unwrap();
        assert_eq!(original.aircraft.package, "fixture-package");
        assert_eq!(original.gauges.airspeed.full_scale_kias, 290);
        assert_eq!(original.gauges.airspeed.scale, AirspeedScale::Linear);
        assert_eq!(original.gauges.airspeed.limits, None);
        fs::write(
            model.join("cockpit.cfg"),
            "[AIRSPEED]\nmax=190\nwhite_start=39\nwhite_end=80\ngreen_start=45\ngreen_end=110\nyellow_start=110\nyellow_end=135\nred_start=135\n",
        ).unwrap();
        let result = store
            .add_discovered(msfs_scan.discover(Some(msfs.clone()), uuid).unwrap())
            .unwrap();
        assert_eq!((result.added, result.updated, result.existing), (0, 1, 1));
        let upgraded = store
            .list()
            .unwrap()
            .profiles
            .into_iter()
            .find(|p| p.profile_uuid == original.profile_uuid)
            .unwrap();
        assert_eq!(upgraded.revision, 2);
        assert_eq!(upgraded.gauges.airspeed.full_scale_kias, 290);
        assert_eq!(upgraded.gauges.airspeed.limits.unwrap().vne, 135.);
        let mut edit = upgraded.clone();
        edit.name = "My edited profile".into();
        edit.gauges.airspeed.limits = None;
        edit.gauges.airspeed.limits_reference.clear();
        let edit = store.save(&edit, Some(&upgraded)).unwrap();
        let rescan = store
            .add_discovered(msfs_scan.discover(Some(msfs.clone()), uuid).unwrap())
            .unwrap();
        assert_eq!((rescan.added, rescan.updated, rescan.existing), (0, 0, 1));
        store.set_active(&edit).unwrap();
        assert_eq!(store.active().unwrap(), Some(edit));
        let livery = msfs.join("Community/livery-package/SimObjects/Airplanes/Paint");
        fs::create_dir_all(&livery).unwrap();
        fs::write(
            livery.join("aircraft.cfg"),
            "[VARIATION]\nbase_container = \"..\\Model\"\n[FLTSIM.0]\ntitle=Third-party livery\n",
        )
        .unwrap();
        let profiles = msfs_scan.discover(Some(msfs), uuid).unwrap();
        let livery = profiles
            .iter()
            .find(|p| p.name == "Third-party livery")
            .unwrap();
        assert_eq!(livery.gauges.airspeed.full_scale_kias, 190);
        assert_eq!(livery.gauges.airspeed.limits.unwrap().vne, 135.);
        drop(store);
        let resolved = root.canonicalize().unwrap();
        assert_eq!(
            resolved.parent(),
            Some(env::temp_dir().canonicalize().unwrap().as_path())
        );
        assert!(resolved
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("rfi-aircraft-scan-"));
        fs::remove_dir_all(resolved).unwrap();
    }

    #[test]
    fn uses_complete_simulator_reference_speeds_and_rejects_missing_or_reversed_limits() {
        let model = "[REFERENCE SPEEDS]\nfull_flaps_stall_speed=40\nflaps_up_stall_speed=45\nmax_flaps_extended=75\nnormal_operating_speed=100\nmax_indicated_speed=123\n";
        let airspeed = msfs_airspeed("", model);
        assert_eq!(airspeed.full_scale_kias, 130);
        assert_eq!(airspeed.limits.unwrap().render().yellow, [100., 123.]);
        assert!(
            msfs_airspeed("", &model.replace("max_flaps_extended=75", ""))
                .limits
                .is_none()
        );
        assert!(msfs_airspeed(
            "",
            &model.replace("normal_operating_speed=100", "normal_operating_speed=130")
        )
        .limits
        .is_none());
    }
}
