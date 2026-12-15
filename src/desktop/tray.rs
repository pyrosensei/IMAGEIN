//! A per-session tray with no decoder, preview, hotkeys or polling.
//! The sign-in entry belongs to this user only. An absent Run value after
//! initialization is an opt-out, even if removed outside IMAGEIN.
use crate::wide;
use std::{
    cell::Cell,
    env, io,
    path::Path,
    process::Command,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_SET_VALUE},
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const KEY: &str = r"Software\IMAGEIN";
const NAME: &str = "IMAGEIN";
const INIT: &str = "StartupInitialized";
const EVENT: u32 = WM_APP + 19;
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;
const ICON_ID: u32 = 1;
const CLASS: &str = "IMAGEIN.Tray.1";
thread_local! {
    static RESTART:Cell<u32>=const {Cell::new(0)};
    static DEMO:Cell<Option<bool>>=const {Cell::new(None)};
    static MENU:Cell<bool>=const{Cell::new(false)};
}

fn startup_command(exe: &Path) -> io::Result<String> {
    let path = exe.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let cmd = format!("\"{path}\" --tray");
    if !exe.is_absolute() || path.contains(['"', '%', '\0']) || cmd.encode_utf16().count() >= 260 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(cmd)
}
#[derive(PartialEq, Debug)]
enum State {
    New,
    Enabled,
    Disabled,
    Other,
}
fn state(existing: Option<&str>, initialized: bool, command: &str) -> State {
    match existing {
        Some(s) if s == command => State::Enabled,
        Some(_) => State::Other,
        None if initialized => State::Disabled,
        None => State::New,
    }
}
fn optional<T>(r: io::Result<T>) -> io::Result<Option<T>> {
    match r {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        s => s.map(Some),
    }
}
// None reads, Some(true/false) applies an explicit choice. First run defaults
// to enabled exactly once, without taking over another executable's entry.
fn settings(first: bool, change: Option<bool>) -> io::Result<State> {
    if let Some(value) = DEMO.get() {
        let enabled = change.unwrap_or(value);
        DEMO.set(Some(enabled));
        return Ok(if enabled {
            State::Enabled
        } else {
            State::Disabled
        });
    }
    let cmd = startup_command(&env::current_exe()?)?;
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let existing = optional(
        user.open_subkey(RUN)
            .and_then(|k| k.get_value::<String, _>(NAME)),
    )?;
    let initialized = optional(
        user.open_subkey(KEY)
            .and_then(|k| k.get_value::<u32, _>(INIT)),
    )?
    .is_some();
    let before = state(existing.as_deref(), initialized, &cmd);
    if before == State::Other {
        return Ok(before);
    }
    let Some(enable) = change.or_else(|| (first && before == State::New).then_some(true)) else {
        return Ok(before);
    };
    user.create_subkey(KEY)?.0.set_value(INIT, &1u32)?;
    if enable {
        user.create_subkey(RUN)?.0.set_value(NAME, &cmd)?;
    } else if before == State::Enabled {
        user.open_subkey_with_flags(RUN, KEY_SET_VALUE)?
            .delete_value(NAME)?;
    }
    Ok(if enable {
        State::Enabled
    } else {
        State::Disabled
    })
}
fn launch(arg: &str) -> bool {
    env::current_exe()
        .and_then(|exe| Command::new(exe).arg(arg).spawn())
        .is_ok()
}
pub fn ensure() {
    if unsafe { FindWindowW(wide(CLASS).as_ptr(), null()) }.is_null() {
        launch("--tray-first");
    }
}
fn icon(hwnd: HWND, add: bool) -> bool {
    let mut d = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: EVENT,
        ..Default::default()
    };
    unsafe {
        if !add {
            return Shell_NotifyIconW(NIM_DELETE, &d) != 0;
        }
        d.hIcon = LoadIconW(GetModuleHandleW(null()), 101usize as *const u16);
        let name = wide(if DEMO.get().is_some() {
            "IMAGEIN · Preview"
        } else {
            "IMAGEIN · Resize and compress"
        });
        d.szTip[..name.len()].copy_from_slice(&name);
        if d.hIcon.is_null() || Shell_NotifyIconW(NIM_ADD, &d) == 0 {
            return false;
        }
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        if Shell_NotifyIconW(NIM_SETVERSION, &d) == 0 {
            Shell_NotifyIconW(NIM_DELETE, &d);
            return false;
        }
        true
    }
}
fn alert(hwnd: HWND, msg: &str) {
    unsafe {
        MessageBoxW(
            hwnd,
            wide(msg).as_ptr(),
            wide("IMAGEIN").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}
fn anchor(icon: Option<RECT>, event: u32, point: WPARAM, cursor: POINT) -> RECT {
    if let Some(r) = icon.filter(|r| r.left < r.right && r.top < r.bottom) {
        return r;
    }
    // Version 4 supplies signed coordinates for select events. WM_CONTEXTMENU
    // does not guarantee coordinates, and keyboard invocation can send (-1,-1).
    let (x, y) = (point as i16 as i32, (point >> 16) as i16 as i32);
    let (x, y) = if matches!(event, NIN_SELECT | NIN_KEYSELECT) && (x, y) != (-1, -1) {
        (x, y)
    } else {
        (cursor.x, cursor.y)
    };
    RECT {
        left: x,
        top: y,
        right: x + 1,
        bottom: y + 1,
    }
}

fn placement(icon: RECT, overflow: Option<RECT>) -> (i32, i32, RECT) {
    let x = icon.left + (icon.right - icon.left) / 2;
    let y = icon.top + (icon.bottom - icon.top) / 2;
    let avoid = overflow
        .filter(|r| r.left <= x && x < r.right && r.top <= y && y < r.bottom)
        .unwrap_or(icon);
    (x, avoid.top, avoid)
}

fn menu_position(hwnd: HWND, event: u32, point: WPARAM) -> (i32, i32, RECT) {
    let id = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        ..Default::default()
    };
    // Query before foreground activation can dismiss the hidden-icons flyout.
    unsafe {
        let mut r = RECT::default();
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let icon = anchor(
            (Shell_NotifyIconGetRect(&id, &mut r) == 0).then_some(r),
            event,
            point,
            cursor,
        );
        let center = POINT {
            x: icon.left + (icon.right - icon.left) / 2,
            y: icon.top + (icon.bottom - icon.top) / 2,
        };
        let root = GetAncestor(WindowFromPoint(center), GA_ROOT);
        let mut name = [0; 64];
        let n = GetClassNameW(root, name.as_mut_ptr(), name.len() as i32);
        let overflow = matches!(
            String::from_utf16_lossy(&name[..n as usize]).as_str(),
            "TopLevelWindowForOverflowXamlIsland" | "NotifyIconOverflowWindow"
        ) && GetWindowRect(root, &mut r) != 0;
        placement(icon, overflow.then_some(r))
    }
}

fn menu(hwnd: HWND, event: u32, point: WPARAM) {
    let (x, y, avoid) = menu_position(hwnd, event, point);
    let active = settings(false, None);
    let on = matches!(active, Ok(State::Enabled));
    let blocked = active.is_err() || matches!(active, Ok(State::Other));
    let action = unsafe {
        let m = CreatePopupMenu();
        if m.is_null() {
            return;
        }
        AppendMenuW(m, MF_STRING, 1, wide("Open IMAGEIN").as_ptr());
        AppendMenuW(m, MF_STRING, 2, wide("Open image…").as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(
            m,
            if blocked {
                MF_GRAYED
            } else if on {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            },
            3,
            wide(if blocked {
                "Start with Windows · unavailable"
            } else if DEMO.get().is_some() {
                "Start with Windows · preview"
            } else {
                "Start with Windows"
            })
            .as_ptr(),
        );
        AppendMenuW(m, MF_STRING, 4, wide("Exit tray").as_ptr());
        SetForegroundWindow(hwnd);
        let choice = TrackPopupMenuEx(
            m,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_CENTERALIGN | TPM_VERTICAL,
            x,
            y,
            hwnd,
            &TPMPARAMS {
                cbSize: size_of::<TPMPARAMS>() as u32,
                rcExclude: avoid,
            },
        );
        DestroyMenu(m);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        choice
    };
    match action {
        1 | 2 => {
            if !launch(if action == 1 { "--editor" } else { "--pick" }) {
                alert(hwnd, "Could not open IMAGEIN.")
            }
        }
        3 if !blocked => {
            if !matches!(
                settings(false, Some(!on)),
                Ok(State::Enabled | State::Disabled)
            ) {
                alert(
                    hwnd,
                    "Could not update Start with Windows. Check your startup settings.",
                );
            }
        }
        4 => unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        },
        _ => {}
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            EVENT => {
                let event = (l as u32) & 0xffff;
                if matches!(event, WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT)
                    && !MENU.replace(true)
                {
                    menu(hwnd, event, w);
                    MENU.set(false);
                }
                0
            }
            WM_DESTROY => {
                icon(hwnd, false);
                PostQuitMessage(0);
                0
            }
            _ if msg != 0 && msg == RESTART.get() => {
                if !icon(hwnd, true) {
                    DestroyWindow(hwnd);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
pub fn run(first: bool, preview: bool) {
    unsafe {
        // The tray has a separate process and never enters the editor's DPI setup.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide(if preview {
            "IMAGEIN.Tray.Preview"
        } else {
            CLASS
        });
        let mutex = CreateMutexW(null(), 0, class.as_ptr());
        if mutex.is_null() {
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(mutex);
            return;
        }
        if preview {
            DEMO.set(Some(true));
        }
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        RESTART.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if !hwnd.is_null() && icon(hwnd, true) {
            if first && settings(true, None).is_err() {
                alert(
                    hwnd,
                    "Could not enable Start with Windows. IMAGEIN still works manually.",
                );
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        CloseHandle(mutex);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn right_click_centers_over_the_icon_and_clears_the_whole_flyout() {
        let r = RECT {
            left: 43,
            top: 209,
            right: 63,
            bottom: 229,
        };
        let flyout = RECT {
            left: 23,
            top: 188,
            right: 284,
            bottom: 299,
        };
        let icon = anchor(Some(r), WM_CONTEXTMENU, 0, POINT::default());
        let (x, y, avoid) = placement(icon, Some(flyout));
        assert_eq!((x, y, avoid.bottom), (53, 188, 299));
        let (x, y, _) = placement(icon, None);
        assert_eq!((x, y), (53, 209));
    }

    #[test]
    fn tray_fallback_handles_keyboard_negative_displays_and_missing_coordinates() {
        let mouse = POINT { x: -430, y: 882 };
        let packed = (500 << 16) | (-50i16 as u16 as usize);
        for (event, point, expected) in [
            (WM_CONTEXTMENU, packed, (-430, 882)),
            (NIN_KEYSELECT, usize::MAX, (-430, 882)),
            (NIN_KEYSELECT, packed, (-50, 500)),
            (NIN_SELECT, packed, (-50, 500)),
        ] {
            let icon = anchor(Some(RECT::default()), event, point, mouse);
            let (x, y, _) = placement(icon, Some(RECT::default()));
            assert_eq!((x, y), expected);
        }
    }
    #[test]
    fn explorer_does_not_touch_startup_even_after_tray_exit() {
        for (entry, initialized, expected) in [
            (None, false, State::New),
            (None, true, State::Disabled),
            (Some("stable --tray"), true, State::Other),
        ] {
            for mode in ["--portable", "--quick"] {
                let mut current = state(entry, initialized, "managed --tray");
                if crate::regular_editor(mode) {
                    current = State::Enabled;
                }
                assert_eq!(current, expected);
            }
        }
        assert!(crate::regular_editor(""));
    }
    #[test]
    fn defaults_once_and_respects_opt_out() {
        let cmd = startup_command(Path::new(r"C:\My Files\IMAGEIN.exe")).unwrap();
        assert_eq!(cmd, r#""C:\My Files\IMAGEIN.exe" --tray"#);
        assert_eq!(state(None, false, &cmd), State::New);
        assert_eq!(state(None, true, &cmd), State::Disabled);
        assert_eq!(state(Some(&cmd), true, &cmd), State::Enabled);
        assert_eq!(state(Some("other"), false, &cmd), State::Other);
        assert!(startup_command(Path::new("IMAGEIN.exe")).is_err());
        DEMO.set(Some(true));
        assert_eq!(settings(false, Some(false)).unwrap(), State::Disabled);
        assert_eq!(settings(true, None).unwrap(), State::Disabled);
        assert_eq!(settings(false, Some(true)).unwrap(), State::Enabled);
        DEMO.set(None);
    }
}
