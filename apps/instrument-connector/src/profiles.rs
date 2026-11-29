//! Profile catalog and the one owned DCS data file. No aircraft-specific code.
use aircraft_profiles::{selection::Catalog, store, Simulator};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
pub fn load(opts: &BTreeMap<String, String>) -> io::Result<Catalog> {
    let simulator = if opts.contains_key("--dcs") {
        Simulator::Dcs
    } else {
        Simulator::Msfs2020
    };
    if (opts.contains_key("--profiles") || opts.contains_key("--gauge-profile"))
        && !opts.contains_key("--sixpack")
    {
        return Err(io::Error::other("Gauge profiles require --sixpack."));
    }
    let selected = opts.get("--gauge-profile")
        .map(|path| store::read_profile(Path::new(path)))
        .transpose()?;
    if let Some(p) = &selected {
        if p.aircraft.simulator != simulator {
            return Err(io::Error::other(
                "Gauge profile simulator does not match the selected source",
            ));
        }
    }
    let catalog = if let Some(path) = opts.get("--profiles") {
        let listed = store::Store::open(path)?.list()?;
        for issue in listed.issues {
            eprintln!("Skipped invalid aircraft profile: {issue}");
        }
        Catalog::automatic(listed.profiles, simulator, selected)?
    } else {
        Catalog::new(selected.into_iter().collect(), true)?
    };
    if opts.contains_key("--dcs") {
        if let Some(path) = opts.get("--dcs-saved-games") {
            write_dcs_bindings(Path::new(path), &catalog)?;
        } else if catalog.manual && catalog.profiles.iter().any(|p| p.bindings.is_some()) {
            return Err(io::Error::other("Profile data bindings need --dcs-saved-games PATH. Set up DCS export from the tray to save its actual Saved Games folder."));
        }
    }
    Ok(catalog)
}
fn regular(path: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other(
                "DCS binding paths must not be reparse points.",
            ));
        }
    }
    if m.file_type().is_symlink() {
        return Err(io::Error::other("DCS binding paths must not be links."));
    }
    Ok(())
}
pub fn write_dcs_bindings(saved: &Path, catalog: &Catalog) -> io::Result<()> {
    let root = saved.canonicalize()?;
    if !root.join("Config").is_dir() || !root.join("Logs").is_dir() {
        return Err(io::Error::other(
            "Choose the actual DCS Saved Games folder containing Config and Logs.",
        ));
    }
    let scripts = root.join("Scripts");
    regular(&scripts)?;
    if !scripts.join("RoundInstrumentsExport.lua").is_file() {
        return Err(io::Error::other(
            "Set up the generic DCS export from the tray first.",
        ));
    }
    let mut text = String::from("RFI_BINDINGS1\n");
    let mut count = 0;
    for binding in catalog.bindings(Simulator::Dcs) {
        count += binding.identifiers.len();
        text.push_str(&binding.dcs_manifest()?);
    }
    if text.len() > 1048576 || count > 8192 {
        return Err(io::Error::other("DCS binding catalog is too large."));
    }
    let path = scripts.join("RoundInstrumentsProfiles.rfi");
    let previous = if path.exists() {
        regular(&path)?;
        let mut bytes = Vec::new();
        fs::File::open(&path)?
            .take(1048577)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 1048576 {
            return Err(io::Error::other("Existing DCS binding file is too large."));
        }
        Some(bytes)
    } else {
        None
    };
    if previous.as_deref() == Some(text.as_bytes()) {
        return Ok(());
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    if let Some(previous) = previous {
        let backups = scripts.join("RoundInstruments-backups");
        fs::create_dir_all(&backups)?;
        regular(&backups)?;
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(backups.join(format!("bindings-{nonce}-{}.rfi", std::process::id())))?;
        file.write_all(&previous)?;
        file.sync_all()?;
    }
    let temp = scripts.join(format!(
        ".RoundInstrumentsProfiles-{nonce}-{}.tmp",
        std::process::id()
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    if let Err(e) = fs::rename(&temp, &path) {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    println!("Updated DCS aircraft binding data. The generic exporter reloads it automatically; no Lua source change is needed.");
    Ok(())
}
