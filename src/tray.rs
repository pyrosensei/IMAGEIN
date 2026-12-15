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
    UI::{Shell::*, WindowsAndMessaging::*},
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
        uID: 1,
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
fn menu(hwnd: HWND, point: WPARAM) {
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
        let (x, y) = (point as i16 as i32, (point >> 16) as i16 as i32);
        SetForegroundWindow(hwnd);
        let choice = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            x,
            y,
            0,
            hwnd,
            null(),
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
                if matches!(event, WM_CONTEXTMENU | NIN_SELECT | 1025) && !MENU.replace(true) {
                    menu(hwnd, w);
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
