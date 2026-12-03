//! The tray's everyday status and aircraft list.
use crate::{
    supervisor::{Overview, SetupAction},
    windows::{self, wide, with_supervisor},
};
use aircraft_profiles::{store::Store, Profile, Simulator};
use std::{
    cell::RefCell,
    io,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        LibraryLoader::GetModuleHandleW,
        SystemServices::{SS_ENDELLIPSIS, SS_ETCHEDHORZ, SS_NOPREFIX},
    },
    UI::{
        Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE},
        WindowsAndMessaging::*,
    },
};

const HEADING: u16 = 201;
const HINT: u16 = 202;
const SIMULATOR: u16 = 203;
const AIRCRAFT: u16 = 204;
const GAUGE: u16 = 205;
const PROFILE: u16 = 206;
const ACTION: u16 = 207;
const BROWSE: u16 = 208;
const OPTIONS: u16 = 209;
const LIST: u16 = 210;
const DETAILS: u16 = 211;
const BACK: u16 = 212;
const EDIT: u16 = 213;
const WIDTH: i32 = 460;
const HEIGHT: i32 = 326;

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

struct Panel {
    hwnd: HWND,
    tray: HWND,
    body_font: HFONT,
    heading_font: HFONT,
    overview_controls: Vec<HWND>,
    catalog_controls: Vec<HWND>,
    catalog_visible: bool,
    summary: Option<Overview>,
    revision: Option<u64>,
    profiles: Vec<Profile>,
    catalog_message: String,
}

impl Panel {
    unsafe fn new(hwnd: HWND, tray: HWND) -> Self {
        let font = |height: i32, weight: i32| {
            CreateFontW(
                -height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                0,
                wide("Segoe UI").as_ptr(),
            )
        };
        let mut panel = Self {
            hwnd,
            tray,
            body_font: font(16_i32, FW_NORMAL as i32),
            heading_font: font(27_i32, FW_SEMIBOLD as i32),
            overview_controls: Vec::new(),
            catalog_controls: Vec::new(),
            catalog_visible: false,
            summary: None,
            revision: None,
            profiles: Vec::new(),
            catalog_message: String::new(),
        };
        let heading = panel.control("STATIC", "", HEADING, (24, 22, 412, 37), SS_NOPREFIX);
        SendMessageW(heading, WM_SETFONT, panel.heading_font as usize, 0);
        panel.control("STATIC", "", HINT, (24, 65, 412, 42), SS_NOPREFIX);
        panel.control("STATIC", "", 0, (24, 112, 412, 2), SS_ETCHEDHORZ);
        for (label, id, y) in [
            ("Simulator", SIMULATOR, 130),
            ("Aircraft", AIRCRAFT, 163),
            ("Gauges", GAUGE, 196),
            ("Profile", PROFILE, 229),
        ] {
            panel.control("STATIC", label, 0, (24, y, 94, 24), SS_NOPREFIX);
            panel.control(
                "STATIC",
                "",
                id,
                (124, y, 312, 24),
                SS_NOPREFIX | SS_ENDELLIPSIS,
            );
        }
        panel.control("BUTTON", "", ACTION, (24, 272, 154, 34), WS_TABSTOP);
        panel.control(
            "BUTTON",
            "Aircraft profiles…",
            BROWSE,
            (184, 272, 140, 34),
            WS_TABSTOP,
        );
        panel.control(
            "BUTTON",
            "Options…",
            OPTIONS,
            (330, 272, 106, 34),
            WS_TABSTOP,
        );
        panel.catalog_visible = true;
        let heading = panel.control(
            "STATIC",
            "Installed aircraft",
            0,
            (24, 22, 412, 37),
            SS_NOPREFIX,
        );
        SendMessageW(heading, WM_SETFONT, panel.heading_font as usize, 0);
        panel.control(
            "LISTBOX",
            "",
            LIST,
            (24, 67, 412, 161),
            WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32,
        );
        panel.control("STATIC", "", DETAILS, (24, 238, 412, 29), SS_NOPREFIX);
        panel.control("BUTTON", "Back", BACK, (24, 272, 90, 34), WS_TABSTOP);
        panel.control(
            "BUTTON",
            "Edit profiles…",
            EDIT,
            (296, 272, 140, 34),
            WS_TABSTOP,
        );
        panel.show_catalog(false);
        panel
    }

    unsafe fn control(
        &mut self,
        class: &str,
        text: &str,
        id: u16,
        bounds: (i32, i32, i32, i32),
        style: u32,
    ) -> HWND {
        let (x, y, width, height) = bounds;
        let hwnd = CreateWindowExW(
            if id == LIST { WS_EX_CLIENTEDGE } else { 0 },
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | style,
            x,
            y,
            width,
            height,
            self.hwnd,
            id as usize as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        SendMessageW(hwnd, WM_SETFONT, self.body_font as usize, 0);
        if self.catalog_visible {
            self.catalog_controls.push(hwnd);
        } else {
            self.overview_controls.push(hwnd);
        }
        hwnd
    }

    unsafe fn set(&self, id: u16, text: &str) {
        SetDlgItemTextW(self.hwnd, id as i32, wide(text).as_ptr());
    }

    unsafe fn show_catalog(&mut self, visible: bool) {
        self.catalog_visible = visible;
        for (group, shown) in [
            (&self.overview_controls, !visible),
            (&self.catalog_controls, visible),
        ] {
            for hwnd in group {
                ShowWindow(*hwnd, if shown { SW_SHOWNA } else { SW_HIDE });
            }
        }
        if visible {
            self.revision = None;
            self.refresh_catalog();
            SetFocus(GetDlgItem(self.hwnd, LIST as i32));
        } else {
            self.summary = None;
            self.refresh_overview();
            SetFocus(GetDlgItem(self.hwnd, BROWSE as i32));
        }
    }

    unsafe fn refresh_overview(&mut self) {
        let overview = with_supervisor(|s| s.overview());
        if self.summary.as_ref() == Some(&overview) {
            return;
        }
        self.set(HEADING, overview.heading);
        self.set(HINT, overview.hint);
        self.set(SIMULATOR, overview.simulator);
        self.set(AIRCRAFT, overview.aircraft.as_deref().unwrap_or("—"));
        self.set(GAUGE, &overview.gauge);
        self.set(PROFILE, &overview.profile);
        let label = match overview.action {
            Some(SetupAction::Resume) => "Resume connection",
            Some(SetupAction::ChooseGauge) => "Choose gauge…",
            Some(SetupAction::SetUpDcs) => "Choose DCS folder…",
            Some(SetupAction::ChooseRuntime) => "Choose SimConnect…",
            None => "",
        };
        self.set(ACTION, label);
        ShowWindow(
            GetDlgItem(self.hwnd, ACTION as i32),
            if label.is_empty() { SW_HIDE } else { SW_SHOWNA },
        );
        self.summary = Some(overview);
    }

    unsafe fn selected(&self) -> Option<&Profile> {
        let list = GetDlgItem(self.hwnd, LIST as i32);
        self.profiles
            .get(SendMessageW(list, LB_GETCURSEL, 0, 0) as usize)
    }

    unsafe fn refresh_catalog(&mut self) {
        let (revision, root) = with_supervisor(|s| (s.catalog_revision(), s.root.join("profiles")));
        if self.revision == Some(revision) {
            return;
        }
        let catalog = match Store::open(root).and_then(|store| store.list()) {
            Ok(catalog) => catalog,
            Err(error) if error.raw_os_error() == Some(32) => return,
            Err(_) => {
                self.revision = Some(revision);
                self.catalog_message = "Could not open aircraft profiles.".into();
                self.set(DETAILS, &self.catalog_message);
                return;
            }
        };
        self.revision = Some(revision);
        let selected = self.selected().map(|p| p.profile_uuid.clone());
        self.profiles = catalog.profiles;
        self.catalog_message = if self.profiles.is_empty() {
            "No aircraft found yet. Use Edit profiles to scan a folder.".into()
        } else {
            "Profiles are applied automatically when you fly.".into()
        };
        let list = GetDlgItem(self.hwnd, LIST as i32);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        let mut widest = 0;
        // Measure using the same font as the list so long livery titles are scrollable.
        let dc = GetDC(list);
        let previous_font = if dc.is_null() {
            null_mut()
        } else {
            SelectObject(dc, self.body_font)
        };
        for profile in &self.profiles {
            let simulator = match profile.aircraft.simulator {
                Simulator::Msfs2020 => "MSFS 2020",
                Simulator::Msfs2024 => "MSFS 2024",
                Simulator::Dcs => "DCS",
            };
            let title = wide(&format!("{simulator}  ·  {}", profile.name));
            SendMessageW(list, LB_ADDSTRING, 0, title.as_ptr() as isize);
            if !dc.is_null() {
                let mut size = SIZE::default();
                GetTextExtentPoint32W(dc, title.as_ptr(), (title.len() - 1) as i32, &mut size);
                widest = widest.max(size.cx);
            }
        }
        if !dc.is_null() {
            SelectObject(dc, previous_font);
            ReleaseDC(list, dc);
        }
        SendMessageW(list, LB_SETHORIZONTALEXTENT, (widest + 12) as usize, 0);
        if let Some(index) =
            selected.and_then(|id| self.profiles.iter().position(|p| p.profile_uuid == id))
        {
            SendMessageW(list, LB_SETCURSEL, index, 0);
        }
        self.update_selection();
    }

    unsafe fn update_selection(&self) {
        if let Some(profile) = self.selected() {
            self.set(
                DETAILS,
                &format!(
                    "Airspeed {} KIAS   ·   VSI ±{} ft/min",
                    profile.gauges.airspeed.full_scale_kias,
                    profile.gauges.vertical_speed.full_scale_fpm,
                ),
            );
        } else {
            self.set(DETAILS, &self.catalog_message);
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.heading_font);
            DeleteObject(self.body_font);
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_CTLCOLORSTATIC => {
            let dc = w as HDC;
            SetBkColor(dc, GetSysColor(COLOR_WINDOW));
            SetTextColor(dc, GetSysColor(COLOR_WINDOWTEXT));
            return GetSysColorBrush(COLOR_WINDOW) as LRESULT;
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            return 0;
        }
        WM_NCDESTROY => {
            PANEL.with(|panel| {
                panel.borrow_mut().take();
            });
        }
        WM_ACTIVATE if w & 0xffff != WA_INACTIVE as usize => PANEL.with(|state| {
            if let Ok(mut state) = state.try_borrow_mut() {
                if let Some(panel) = state.as_mut().filter(|panel| panel.catalog_visible) {
                    panel.revision = None;
                    panel.refresh_catalog();
                }
            }
        }),
        WM_COMMAND => {
            let id = (w & 0xffff) as u16;
            let notification = (w >> 16) as u16;
            let action = PANEL.with(|state| {
                let mut state = state.try_borrow_mut().ok()?;
                let panel = state.as_mut()?;
                match id {
                    BROWSE => panel.show_catalog(true),
                    BACK => panel.show_catalog(false),
                    LIST if notification == LBN_SELCHANGE as u16 => panel.update_selection(),
                    _ => {}
                }
                Some((
                    panel.tray,
                    panel.summary.as_ref().and_then(|view| view.action),
                    panel.selected().map(|p| p.profile_uuid.clone()),
                ))
            });
            if let Some((tray, action, selected)) = action {
                match id {
                    EDIT | LIST if id == EDIT || notification == LBN_DBLCLK as u16 => {
                        windows::edit_profiles(tray, hwnd, selected);
                    }
                    OPTIONS => windows::menu(tray, hwnd, GetDlgItem(hwnd, OPTIONS as i32)),
                    ACTION => {
                        let button = GetDlgItem(hwnd, ACTION as i32);
                        match action {
                            Some(SetupAction::Resume) => windows::command(tray, hwnd, 2, &[]),
                            Some(SetupAction::ChooseGauge) => {
                                windows::choose_gauge(tray, hwnd, button)
                            }
                            Some(SetupAction::SetUpDcs) => windows::command(tray, hwnd, 12, &[]),
                            Some(SetupAction::ChooseRuntime) => {
                                windows::command(tray, hwnd, 5, &[])
                            }
                            None => {}
                        }
                    }
                    _ => {}
                }
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, message, w, l)
}

pub(crate) unsafe fn show(tray: HWND, catalog: bool) -> io::Result<()> {
    let existing = PANEL.with(|panel| panel.borrow().as_ref().map(|panel| panel.hwnd));
    let hwnd = if let Some(hwnd) = existing {
        PANEL.with(|panel| panel.borrow_mut().as_mut().unwrap().show_catalog(catalog));
        hwnd
    } else {
        let name = wide("RoundInstrumentsDashboard");
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: name.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(io::Error::last_os_error());
        }
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let ex_style = WS_EX_CONTROLPARENT | WS_EX_APPWINDOW;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: WIDTH,
            bottom: HEIGHT,
        };
        AdjustWindowRectEx(&mut rect, style, 0, ex_style);
        let hwnd = CreateWindowExW(
            ex_style,
            name.as_ptr(),
            wide("Round Instruments").as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            tray,
            null_mut(),
            class.hInstance,
            null(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut panel = Panel::new(hwnd, tray);
        if catalog {
            panel.show_catalog(true);
        }
        PANEL.with(|state| *state.borrow_mut() = Some(panel));
        hwnd
    };
    ShowWindow(hwnd, SW_RESTORE);
    SetForegroundWindow(hwnd);
    Ok(())
}

pub(crate) unsafe fn refresh() {
    PANEL.with(|state| {
        let Ok(mut state) = state.try_borrow_mut() else {
            return;
        };
        if let Some(panel) = state.as_mut() {
            if panel.catalog_visible {
                panel.refresh_catalog();
            } else {
                panel.refresh_overview();
            }
        }
    });
}

pub(crate) unsafe fn route(message: &MSG) -> bool {
    let panel = PANEL.with(|state| {
        state
            .borrow()
            .as_ref()
            .map(|panel| (panel.hwnd, panel.catalog_visible))
    });
    let Some((hwnd, catalog)) = panel else {
        return false;
    };
    if GetAncestor(message.hwnd, GA_ROOT) != hwnd {
        return false;
    }
    if message.message == WM_KEYDOWN && message.wParam == VK_ESCAPE as usize {
        if catalog {
            PANEL.with(|state| state.borrow_mut().as_mut().unwrap().show_catalog(false));
        } else {
            DestroyWindow(hwnd);
        }
        return true;
    }
    IsDialogMessageW(hwnd, message) != 0
}
