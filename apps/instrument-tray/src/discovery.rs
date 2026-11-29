use crate::supervisor::Source;
use std::{
    ffi::OsString,
    io,
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE},
    System::{
        Com::CoTaskMemFree, Diagnostics::ToolHelp::*, RemoteDesktop::ProcessIdToSessionId,
        Threading::GetCurrentProcessId,
    },
    UI::Shell::{FOLDERID_SavedGames, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY},
};

#[derive(Default)]
pub(crate) struct Simulators {
    pub dcs: bool,
    pub dcs_open: bool,
    msfs: bool,
}

impl Simulators {
    pub fn any_running(&self) -> bool {
        self.msfs || self.dcs
    }

    pub fn preferred(&self, current: Source) -> Source {
        match (self.msfs, self.dcs) {
            (true, false) => Source::Msfs2020,
            (false, true) => Source::Dcs,
            _ => current,
        }
    }
}

pub(crate) fn running_simulators() -> io::Result<Simulators> {
    // SAFETY: the snapshot is closed on all paths and the process record is
    // writable and correctly sized for the duration of the iterator calls.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let session = |pid| {
            let mut id = 0;
            (ProcessIdToSessionId(pid, &mut id) != 0).then_some(id)
        };
        let current = session(GetCurrentProcessId());
        let mut found = Simulators::default();
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
            let dcs = exe.eq_ignore_ascii_case("DCS.exe");
            let msfs = exe.eq_ignore_ascii_case("FlightSimulator.exe");
            found.dcs_open |= dcs;
            if (dcs || msfs) && current.is_some() && session(entry.th32ProcessID) == current {
                found.dcs |= dcs;
                found.msfs |= msfs;
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        let end = io::Error::last_os_error();
        CloseHandle(snapshot);
        if end.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
            Ok(found)
        } else {
            Err(end)
        }
    }
}

pub(crate) fn saved_games_folders() -> Vec<PathBuf> {
    // SAFETY: Shell writes an allocated, NUL-terminated UTF-16 path on
    // success. Take a copy before freeing it with the matching allocator.
    let root = unsafe {
        let mut path = null_mut();
        if SHGetKnownFolderPath(
            &FOLDERID_SavedGames,
            KF_FLAG_DONT_VERIFY as u32,
            null_mut(),
            &mut path,
        ) < 0
            || path.is_null()
        {
            return Vec::new();
        }
        let len = (0..).take_while(|&i| *path.add(i) != 0).count();
        let root = PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(path, len)));
        CoTaskMemFree(path.cast());
        root
    };
    dcs_folders(&root)
}

fn dcs_folders(root: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<_> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            (name == "dcs" || name.starts_with("dcs."))
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
        })
        .map(|entry| entry.path())
        .filter(|path| path.join("Config").is_dir() && path.join("Logs").is_dir())
        .collect();
    folders.sort_unstable();
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_running_simulator_takes_priority_and_two_keep_the_preference() {
        let running = |msfs, dcs| Simulators {
            msfs,
            dcs,
            dcs_open: dcs,
        };
        assert_eq!(
            running(false, true).preferred(Source::Msfs2020),
            Source::Dcs
        );
        assert_eq!(
            running(true, false).preferred(Source::Dcs),
            Source::Msfs2020
        );
        assert_eq!(running(true, true).preferred(Source::Dcs), Source::Dcs);
        assert_eq!(running(false, false).preferred(Source::Dcs), Source::Dcs);
    }
}
