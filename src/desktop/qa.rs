//! Opt-in integration scenes, compiled out of the portable binary. This
//! exercises our own window only. It never opens Explorer or the registry.
use crate::{
    native::{client, read, update},
    *,
};
use imagein::jobs::Stage;
use std::{
    cell::Cell,
    fs,
    path::Path,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{Graphics::Gdi::*, Storage::Xps::PrintWindow, UI::WindowsAndMessaging::*};

pub const TIMER: usize = 907;
thread_local! {
    static STEP:Cell<u8>=const{Cell::new(0)};
    static SINCE:Cell<Option<Instant>>=const{Cell::new(None)};
}
fn capture(hwnd: HWND, destination: &Path) -> Result<(), String> {
    let r = client(hwnd);
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = r.w;
    bmi.bmiHeader.biHeight = -r.h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    if r.w < 1 || r.h < 1 {
        return Err("Empty test window".into());
    }
    let pixels = unsafe {
        let dc = GetDC(hwnd);
        let memory = CreateCompatibleDC(dc);
        let mut data = null_mut();
        let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut data, null_mut(), 0);
        if data.is_null() {
            return Err("No pixels".into());
        }
        let old = SelectObject(memory, bitmap);
        // Request a client-only print of our own native window. No desktop
        // capture, no unrelated applications or screen coordinates.
        let ok = PrintWindow(hwnd, memory, 1 | 2);
        GdiFlush();
        let raw = std::slice::from_raw_parts(data.cast::<u8>(), (r.w * r.h * 4) as usize);
        let mut rgb = Vec::with_capacity((r.w * r.h * 3) as usize);
        for bgra in raw.as_chunks::<4>().0 {
            rgb.extend([bgra[2], bgra[1], bgra[0]]);
        }
        SelectObject(memory, old);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(hwnd, dc);
        if ok == 0 {
            return Err("PrintWindow failed".into());
        }
        rgb
    };
    if destination.exists() {
        return Err("Use a new capture folder.".into());
    }
    image::save_buffer(
        destination,
        &pixels,
        r.w as u32,
        r.h as u32,
        image::ColorType::Rgb8,
    )
    .map_err(|e| e.to_string())
}
pub fn start(hwnd: HWND) {
    if std::env::var_os("IMAGEIN_QA").is_some() {
        SINCE.set(Some(Instant::now()));
        unsafe {
            SetTimer(hwnd, TIMER, 50, None);
        }
    }
}
fn edit(app: &mut App, text: &str) {
    app.set_text(MAX, text);
    app.edit_changed(MAX)
}
fn setup(a: &mut App, name: &str) {
    if matches!(name, "details" | "phone" | "ready" | "alpha" | "dawn") {
        edit(a, "200 KB");
    }
    match name {
        "quick" | "saved" | "inspect" | "compare" | "screen" | "scale" | "small"
        | "quick-small" | "bounds" | "focus" | "rapid" => edit(a, "137 KB"),
        "error" => edit(a, "1"),
        "invalid" => edit(a, "1.20.1 MB"),
        "transparent" => a.choose(FORMAT, 1),
        "webp" => a.choose(FORMAT, 3),
        "custom" => {
            a.choose(FORMAT, 1);
            a.choose(QUALITY, 3);
        }
        "details" => a.command(DETAILS),
        "appearance" => {
            a.command(APPEARANCE);
            a.command(THEME + 2);
            a.command(ACCENT + 2);
        }
        "explorer" => a.command(EXPLORER),
        "dawn" => {
            a.command(APPEARANCE);
            a.command(THEME + 2);
            a.command(ACCENT + 3);
            a.command(BACK);
        }
        "original" => edit(a, "1.5 MB"),
        "phone" | "empty" | "ready" | "alpha" | "missing" | "multiple" | "corrupt" => {}
        _ => panic!("Unknown scene {name}"),
    }
    if name == "compare" || name == "screen" {
        a.command(APPEARANCE);
        a.command(THEME + 1);
        a.command(ACCENT + 1);
        a.command(BACK);
        a.command(COMPARE);
        a.command(ACTUAL);
        a.center = (0.638, 0.636);
    }
    if name == "phone" {
        a.command(COMPARE);
        a.command(ACTUAL);
        a.center = (0.495, 0.47);
    }
    if name == "bounds" {
        a.command(DETAILS);
        a.set_text(WIDTH, "500");
        a.edit_changed(WIDTH);
        a.command(KEEP);
        a.command(BACK);
    }
    if name == "inspect" {
        assert!(a.quick);
        a.command(MODE);
        assert!(!a.quick);
    }
    if name == "rapid" {
        for n in 1..30 {
            edit(a, &format!("{} KB", n * 20));
            a.save(None);
        }
        edit(a, "137 KB");
        assert!(!a.session.queued());
    }
    if matches!(name, "scale" | "small" | "quick-small") {
        let (width, height, dpi) = match name {
            "scale" => (1430, 945, 1.5),
            "small" => (1180, 706, 1.5),
            _ => (912, 638, 2.0),
        };
        a.scale = dpi;
        unsafe {
            SetWindowPos(
                a.hwnd,
                null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOZORDER | SWP_NOMOVE | SWP_NOACTIVATE,
            );
        }
    }
    a.layout();
    if a.page == Page::Main && !matches!(name, "custom" | "empty") {
        a.focus(MAX, true)
    }
}
fn check(app: &App, name: &str) {
    let s = &app.session;
    match name {
        "missing" | "multiple" | "corrupt" | "error" | "invalid" | "transparent" | "bounds" => {
            assert_eq!(s.stage, Stage::Error)
        }
        "empty" | "explorer" | "appearance" => assert_eq!(s.stage, Stage::Empty),
        "saved" => assert_eq!(s.stage, Stage::Saved),
        _ => assert_eq!(s.stage, Stage::Ready, "{:?}", s.error),
    }
    if let Some(p) = &s.proof {
        assert!(p.request.byte_target().is_none_or(|limit| p.size < limit));
        assert!(s.photo.as_ref().unwrap().unchanged());
        if matches!(name, "original" | "alpha") {
            assert!(p.original)
        }
        if matches!(name, "rapid" | "quick" | "inspect" | "saved") {
            assert_eq!(p.request.ceiling, 137000)
        }
        if name == "saved" {
            assert_eq!(
                fs::read(s.saved.as_ref().unwrap()).unwrap(),
                p.bytes().unwrap()
            )
        }
        if name == "custom" {
            assert_eq!(p.request.quality, Some(85))
        }
    }
    if name == "appearance" {
        assert!(app.scene.node(OPEN).is_none() && app.scene.node(SAVE).is_none());
    }
    if name == "rapid" {
        assert!(s.saved.is_none())
    }
    for node in &app.scene.nodes {
        assert!(node.r.h > 0 && node.r.w > 0, "empty control {}", node.id);
    }
}
pub fn step(hwnd: HWND) {
    let name = std::env::var("IMAGEIN_QA").unwrap();
    let tick = STEP.get();
    if tick == 0 {
        update(|a| setup(a, &name));
        STEP.set(1);
        return;
    }
    if SINCE.get().unwrap().elapsed().as_secs() > 45 {
        panic!("test timed out {name}")
    }
    let stage = read(|a| a.session.stage).unwrap();
    if matches!(
        stage,
        Stage::Editing | Stage::Preparing | Stage::Reading | Stage::Saving
    ) {
        return;
    }
    if name == "saved" && stage == Stage::Ready {
        update(|a| a.save(None));
        return;
    }
    if tick < 3 {
        STEP.set(tick + 1);
        return;
    }
    unsafe {
        KillTimer(hwnd, TIMER);
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    }
    read(|a| check(a, &name));
    let out = PathBuf::from(std::env::var_os("IMAGEIN_QA_DIR").expect("IMAGEIN_QA_DIR required"));
    capture(hwnd, &out.join(format!("{name}.png"))).unwrap();
    eprintln!("scene {name} ok");
    unsafe {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
}
