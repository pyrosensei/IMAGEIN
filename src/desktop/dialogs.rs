//! Owned system dialogs and shell actions. Main commands are not dispatched
//! during the nested modal loop (the window is already borrowed by the caller).
use crate::wide;
use imagein::Format;
use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    System::Com::CoTaskMemFree,
    UI::{Controls::Dialogs::*, Shell::*, WindowsAndMessaging::*},
};

pub fn pick(owner: HWND, save: Option<(&Path, Format)>) -> Result<Option<PathBuf>, String> {
    let mut buffer = vec![0u16; 32768];
    let mut initial = vec![0u16];
    let mut ext = vec![0u16];
    let mut flags =
        OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_DONTADDTORECENT;
    let (title, filter) = if let Some((suggest, f)) = save {
        let name: Vec<_> = suggest
            .file_name()
            .unwrap_or_default()
            .encode_wide()
            .collect();
        if name.len() >= buffer.len() {
            return Err("Choose a shorter file name.".into());
        }
        buffer[..name.len()].copy_from_slice(&name);
        initial = suggest
            .parent()
            .unwrap_or(Path::new(""))
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        ext = wide(f.ext());
        let pattern = if f == Format::Jpg {
            "*.jpg;*.jpeg".into()
        } else {
            format!("*.{}", f.ext())
        };
        // No overwrite prompt. It would suggest that replacement is allowed.
        // The exclusive commit catches existing names, including the source.
        (
            "Save a new copy",
            format!("{} image\0{pattern}\0", f.name()),
        )
    } else {
        flags |= OFN_FILEMUSTEXIST;
        (
            "Open one picture",
            "Pictures\0*.jpg;*.jpeg;*.png;*.webp\0All files\0*.*\0".into(),
        )
    };
    let filter = wide(&filter);
    let title = wide(title);
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrTitle: title.as_ptr(),
        lpstrDefExt: ext.as_ptr(),
        lpstrInitialDir: initial.as_ptr(),
        Flags: flags,
        ..Default::default()
    };
    // SAFETY: all strings and the mutable buffer are kept alive until return.
    let ok = unsafe {
        if save.is_some() {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }
    };
    if ok == 0 {
        let code = unsafe { CommDlgExtendedError() };
        if code == 0 {
            return Ok(None);
        }
        return Err(format!("Windows could not open the file dialog ({code})."));
    }
    let end = buffer
        .iter()
        .position(|&c| c == 0)
        .ok_or("The path is too long.")?;
    Ok(Some(PathBuf::from(OsString::from_wide(&buffer[..end]))))
}

pub fn menu(hwnd: HWND, button: HWND, labels: &[&str], selected: usize) -> Option<usize> {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (idx, label) in labels.iter().enumerate() {
            let flags = if idx == selected {
                MF_CHECKED
            } else {
                MF_STRING
            };
            AppendMenuW(menu, flags, idx + 1, wide(label).as_ptr());
        }
        let mut r = RECT::default();
        GetWindowRect(button, &mut r);
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN,
            r.left,
            r.bottom,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        (choice as usize)
            .checked_sub(1)
            .filter(|&i| i < labels.len())
    }
}

pub fn reveal(path: &Path) -> Result<(), ()> {
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let mut id = null_mut();
        if SHParseDisplayName(path.as_ptr(), null_mut(), &mut id, 0, null_mut()) < 0 || id.is_null()
        {
            return Err(());
        }
        let hr = SHOpenFolderAndSelectItems(id, 0, null(), 0);
        CoTaskMemFree(id.cast());
        if hr < 0 { Err(()) } else { Ok(()) }
    }
}
#[cfg(not(imagein_store))]
pub fn explorer(hwnd: HWND, enable: bool) {
    let prompt = if enable {
        "Add Resize with IMAGEIN… for this user?\n\nThis copies IMAGEIN into %LOCALAPPDATA%\\IMAGEIN\\Explorer and registers one command for JPG, JPEG, PNG and WebP. On Windows 11 it appears under Show more options. Your default viewer stays the same."
    } else {
        "Remove the IMAGEIN right-click command for this user and its managed copy? This leaves the portable application and your pictures in place."
    };
    let title = wide("IMAGEIN · File Explorer");
    if unsafe {
        MessageBoxW(
            hwnd,
            wide(prompt).as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        )
    } != IDYES
    {
        return;
    }
    let (message, kind) = match imagein::integration::change(enable) {
        Ok(v) => (v, MB_ICONINFORMATION),
        Err(e) => (e, MB_ICONERROR),
    };
    unsafe {
        MessageBoxW(hwnd, wide(&message).as_ptr(), title.as_ptr(), MB_OK | kind);
    }
}
