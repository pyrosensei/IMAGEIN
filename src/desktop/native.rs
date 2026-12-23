//! Single-window Win32 host. HWNDs and GDI objects stay on this thread.
//! Reentrant callbacks (notably a modal file picker) never borrow App twice.
use crate::{
    paint::{from_win, rgb, winrect},
    *,
};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{
        Com::*,
        LibraryLoader::GetModuleHandleW,
        SystemServices::{SS_ENDELLIPSIS, SS_NOPREFIX},
    },
    UI::{
        Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, EM_SETSEL},
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP},
        WindowsAndMessaging::*,
    },
};

thread_local! {static WINDOW:RefCell<Option<App>>=const{RefCell::new(None)};}
const TYPING: usize = 1;
const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
const EX_STYLE: u32 = WS_EX_CONTROLPARENT;
pub(crate) fn read<T>(f: impl FnOnce(&App) -> T) -> Option<T> {
    WINDOW.with(|cell| cell.try_borrow().ok()?.as_ref().map(f))
}
pub(crate) fn update<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    WINDOW.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}
fn cursor_monitor() -> HMONITOR {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
    }
}
fn work(monitor: HMONITOR) -> Rect {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return rect(0, 0, 1024, 720);
    }
    from_win(info.rcWork)
}
fn desired(quick: bool, monitor: HMONITOR, client_h: Option<i32>) -> Rect {
    let work = work(monitor);
    let mut dpi = 96;
    let mut vertical = 96;
    unsafe {
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
    }
    let logical = if quick {
        rect(0, 0, 506, client_h.unwrap_or(448))
    } else {
        rect(0, 0, 1050, client_h.unwrap_or(656))
    };
    let mut outer = winrect(logical.scale(dpi as f32 / 96.));
    unsafe {
        AdjustWindowRectExForDpi(&mut outer, STYLE, 0, EX_STYLE, dpi);
    }
    let width = (outer.right - outer.left).min(work.w - 8);
    let height = (outer.bottom - outer.top).min(work.h - 8);
    rect(
        work.x + (work.w - width) / 2,
        work.y + (work.h - height) / 2,
        width,
        height,
    )
}
pub(crate) fn client(hwnd: HWND) -> Rect {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        from_win(r)
    }
}

impl App {
    pub(crate) fn focus_id(&self) -> Id {
        unsafe {
            let hwnd = GetFocus();
            if hwnd.is_null() || hwnd == self.hwnd {
                0
            } else {
                GetDlgCtrlID(hwnd) as Id
            }
        }
    }
    fn invalidate(&self) {
        unsafe {
            RedrawWindow(
                self.hwnd,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ALLCHILDREN,
            );
        }
    }
    pub(crate) fn focus(&mut self, id: Id, select: bool) {
        let Some(node) = self.scene.node(id).filter(|n| n.interactive()) else {
            return;
        };
        let r = node.r;
        let edit = node.face == Face::Edit;
        let hwnd = self.controls[&id];
        let visible = (client(self.hwnd).h as f32 / self.scale) as i32;
        if r.y < self.scroll || r.bottom() > self.scroll + visible {
            self.scroll = (r.y - visible / 3).max(0);
            self.layout()
        }
        unsafe {
            SetFocus(hwnd);
            if select && edit {
                SendMessageW(hwnd, EM_SETSEL, 0, -1);
            }
        }
        self.invalidate();
    }
    fn tab(&mut self, reverse: bool) {
        let ids: Vec<_> = self
            .scene
            .nodes
            .iter()
            .filter(|n| n.interactive())
            .map(|n| n.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let i = ids.iter().position(|&id| id == self.focus_id());
        let next = if reverse {
            i.map_or(ids.len() - 1, |i| (i + ids.len() - 1) % ids.len())
        } else {
            i.map_or(0, |i| (i + 1) % ids.len())
        };
        self.focus(ids[next], true);
    }
    pub(crate) fn debounce(&self, delayed: bool) {
        unsafe {
            KillTimer(self.hwnd, TYPING);
            if delayed {
                SetTimer(self.hwnd, TYPING, 120, None);
            }
        }
    }
    pub(crate) fn close(&mut self) {
        if self.session.stage != Stage::Saving {
            self.session.cancel_intent();
            unsafe {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            }
        }
    }
    pub(crate) fn resize_mode(&self) {
        let m = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
        let r = desired(self.quick && self.page != Page::Editor, m, None);
        unsafe {
            ShowWindow(self.hwnd, SW_RESTORE);
            SetWindowPos(
                self.hwnd,
                null_mut(),
                r.x,
                r.y,
                r.w,
                r.h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    pub(crate) fn color_title(&self) {
        let dark = i32::from(self.theme == 1);
        unsafe {
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                std::ptr::from_ref(&dark).cast(),
                4,
            );
        }
    }
    pub(crate) fn set_text(&mut self, id: Id, text: &str) {
        self.fields.insert(id, text.into());
        if let Some(&ctrl) = self.controls.get(&id) {
            unsafe {
                SetWindowTextW(ctrl, wide(text).as_ptr());
            }
        }
    }
    pub(crate) fn get_text(&self, id: Id) -> String {
        let hwnd = self.controls[&id];
        unsafe {
            let mut buf = vec![0u16; GetWindowTextLengthW(hwnd) as usize + 1];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }
    pub(crate) fn to_end(&self, id: Id) {
        unsafe {
            SendMessageW(self.controls[&id], EM_SETSEL, usize::MAX, -1);
        }
    }
    fn control(&mut self, node: &Node) -> HWND {
        let id = node.id;
        let edit = node.face == Face::Edit;
        let label = node.face == Face::Label;
        let class = if edit {
            "EDIT"
        } else if label {
            "STATIC"
        } else {
            "BUTTON"
        };
        let flags = if edit {
            WS_TABSTOP | ES_AUTOHSCROLL as u32
        } else if label {
            SS_NOPREFIX | SS_ENDELLIPSIS
        } else {
            WS_TABSTOP | BS_OWNERDRAW as u32 | BS_NOTIFY as u32
        };
        let title = if edit { &self.fields[&id] } else { &node.name };
        unsafe {
            let child = CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(title).as_ptr(),
                WS_CHILD | flags,
                0,
                0,
                1,
                1,
                self.hwnd,
                id as usize as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!child.is_null(), "create a named Windows control");
            if edit {
                SendMessageW(child, EM_SETLIMITTEXT, 32767, 0);
            }
            self.controls.insert(id, child);
            child
        }
    }
    pub(crate) fn layout(&mut self) {
        let size = client(self.hwnd);
        if size.w == 0 || size.h == 0 {
            return;
        }
        let (w, h) = (
            (size.w as f32 / self.scale).round() as i32,
            (size.h as f32 / self.scale).round() as i32,
        );
        let mut next = Scene::build(self, w, h);
        // Grow a compact window for extra rows when the work area permits.
        if self.quick
            && self.page != Page::Editor
            && next.total > h + 2
            && !unsafe { IsZoomed(self.hwnd) != 0 }
        {
            let m = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
            let r = desired(true, m, Some(next.total));
            let mut outer = RECT::default();
            unsafe {
                GetWindowRect(self.hwnd, &mut outer);
            }
            let old = from_win(outer);
            if r.h > old.h + 1 {
                unsafe {
                    SetWindowPos(
                        self.hwnd,
                        null_mut(),
                        old.x,
                        old.y.min(work(m).bottom() - r.h),
                        old.w,
                        r.h,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                next = Scene::build(
                    self,
                    w,
                    (client(self.hwnd).h as f32 / self.scale).round() as i32,
                );
            }
        }
        self.scroll = next.offset;
        unsafe {
            DragAcceptFiles(
                self.hwnd,
                (self.page == Page::Main && self.session.stage != Stage::Saving) as i32,
            );
            for (&id, &child) in &self.controls {
                if next.node(id).is_none() {
                    ShowWindow(child, SW_HIDE);
                }
            }
            for n in &next.nodes {
                let ctrl = if let Some(&child) = self.controls.get(&n.id) {
                    child
                } else {
                    self.control(n)
                };
                let mut r = n.r;
                r.y -= next.offset;
                let r = r.scale(self.scale);
                if n.face != Face::Edit
                    && self.scene.node(n.id).is_none_or(|prev| prev.name != n.name)
                {
                    SetWindowTextW(ctrl, wide(&n.name).as_ptr());
                }
                let bold = matches!(n.id, MAX_LABEL | MAX | RESULT | SOURCE);
                let font = self
                    .painter
                    .get_mut()
                    .fonts
                    .get((n.size as f32 * self.scale).round() as i32, bold);
                SendMessageW(ctrl, WM_SETFONT, font as usize, 0);
                EnableWindow(ctrl, n.enabled as i32);
                SetWindowPos(
                    ctrl,
                    null_mut(),
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOREDRAW,
                );
            }
        }
        self.scene = next;
        paint::request_display(self);
        self.invalidate();
    }
    fn scroll_by(&mut self, amount: i32) {
        let h = (client(self.hwnd).h as f32 / self.scale) as i32;
        let next = (self.scroll + amount).clamp(0, (self.scene.total - h).max(0));
        if next != self.scroll {
            self.scroll = next;
            self.layout()
        }
    }
    fn key(&mut self, key: u16, ctrl: bool, shift: bool) -> bool {
        if self.session.stage == Stage::Saving {
            return key == VK_ESCAPE || key == VK_RETURN;
        }
        let id = self.focus_id();
        let edit = self.scene.node(id).is_some_and(|n| n.face == Face::Edit);
        if key == VK_ESCAPE {
            if self.page != Page::Main {
                self.activate_page(Page::Main)
            } else {
                self.close()
            }
            return true;
        }
        if key == VK_TAB {
            self.tab(shift);
            return true;
        }
        if key == VK_RETURN {
            self.enter();
            return true;
        }
        if key == VK_NEXT || key == VK_PRIOR {
            self.scroll_by(if key == VK_NEXT { 155 } else { -155 });
            return true;
        }
        if ctrl && key == VK_A && edit {
            self.focus(id, true);
            return true;
        }
        if self.page == Page::Editor
            && matches!(key, VK_UP | VK_DOWN)
            && self.editor_nudge(
                id,
                (if key == VK_UP { 1 } else { -1 }) * if shift { 10 } else { 1 },
            )
        {
            return true;
        }
        if self.page != Page::Main {
            return ctrl && matches!(key, VK_O | VK_S | VK_Q);
        }
        if ctrl {
            match key {
                VK_O => self.command(OPEN),
                VK_S if shift => self.command(ELSEWHERE),
                VK_S => self.save(None),
                VK_Q => self.close(),
                VK_L => self.focus(MAX, true),
                VK_0 => self.command(FIT),
                VK_1 => self.command(ACTUAL),
                _ => return false,
            }
            return true;
        }
        // Arrow keys traverse the visible choices, Enter or Space applies one.
        if matches!(key, VK_LEFT | VK_RIGHT) {
            for group in [
                &FORMATS[..],
                &[PRESET, PRESET + 1, PRESET + 2, PRESET + 3],
                &[FIT, ACTUAL, NATIVE],
            ] {
                if let Some(position) = group.iter().position(|&v| v == id) {
                    let step = if key == VK_LEFT { group.len() - 1 } else { 1 };
                    self.focus(group[(position + step) % group.len()], false);
                    return true;
                }
            }
        }
        if !edit && matches!(key, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) && self.zoom != Zoom::Fit {
            let dx = i32::from(key == VK_RIGHT) - i32::from(key == VK_LEFT);
            let dy = i32::from(key == VK_DOWN) - i32::from(key == VK_UP);
            self.pan(dx * 40, dy * 40);
            return true;
        }
        false
    }
    fn pan(&mut self, dx: i32, dy: i32) {
        let Some(photo) = self.session.photo.as_ref() else {
            return;
        };
        let dims = if self.zoom == Zoom::Source {
            photo.pixels.dims()
        } else {
            self.session
                .proof
                .as_ref()
                .map_or(photo.pixels.dims(), |p| p.pixels.dims())
        };
        self.center.0 = (self.center.0 + dx as f64 / dims.0 as f64).clamp(0., 1.);
        self.center.1 = (self.center.1 + dy as f64 / dims.1 as f64).clamp(0., 1.);
        paint::request_display(self);
        self.invalidate()
    }
    fn mouse_down(&mut self, x: i32, y: i32) {
        if self.page != Page::Main {
            return;
        }
        for d in &self.scene.draws {
            if let Draw::Image(r, kind) = d {
                let area = rect(r.x, r.y - self.scroll, r.w, r.h).scale(self.scale);
                let Some(pos) = paint::placement(self, area, *kind) else {
                    continue;
                };
                let dst = pos.dest;
                if dst.contains(x, y) {
                    if self.quick {
                        self.command(MODE)
                    } else if self.zoom == Zoom::Fit {
                        self.center = (
                            (x - dst.x) as f64 / dst.w as f64,
                            (y - dst.y) as f64 / dst.h as f64,
                        );
                        self.zoom = Zoom::Copy;
                        self.layout()
                    } else {
                        self.drag = Some((x, y));
                        unsafe {
                            SetCapture(self.hwnd);
                        }
                    }
                    break;
                }
            }
        }
    }
}

fn drop_path(h: HDROP) -> Result<PathBuf, String> {
    unsafe {
        let count = DragQueryFileW(h, u32::MAX, null_mut(), 0);
        let files = if count == 1 {
            let n = DragQueryFileW(h, 0, null_mut(), 0);
            let mut path = vec![0u16; n as usize + 1];
            DragQueryFileW(h, 0, path.as_mut_ptr(), n + 1);
            Ok(PathBuf::from(OsString::from_wide(&path[..n as usize])))
        } else {
            Err("Drop one picture at a time. No files were processed.".into())
        };
        DragFinish(h);
        files
    }
}

// SAFETY: registered only for this class on its owning thread. LPARAMs are
// interpreted solely for their documented synchronous messages, never retained.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    unsafe {
        match msg {
            WM_CLOSE => {
                if read(|a| a.session.stage != Stage::Saving).unwrap_or(false) {
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return 0;
            }
            WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => {
                update(|a| {
                    let id = a.focus_id();
                    if a.scene.node(id).is_some_and(Node::interactive) {
                        a.last_focus = id;
                    }
                });
            }
            WM_SETFOCUS => {
                update(|a| {
                    let id = if a.scene.node(a.last_focus).is_some_and(Node::interactive) {
                        a.last_focus
                    } else {
                        a.scene
                            .nodes
                            .iter()
                            .find(|n| n.interactive())
                            .map_or(0, |n| n.id)
                    };
                    a.focus(id, false);
                });
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_GETMINMAXINFO => {
                let p = &mut *(l as *mut MINMAXINFO);
                let m = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let area = work(m);
                let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
                p.ptMinTrackSize.x = ((468. * scale) as i32).min(area.w);
                p.ptMinTrackSize.y = ((320. * scale) as i32).min(area.h);
                return 0;
            }
            WM_DPICHANGED => {
                apply_icons(hwnd, (w & 0xffff) as u32);
                update(App::editor_up);
                let r = from_win(*(l as *const RECT));
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                update(|a| {
                    a.scale = (w & 0xffff) as f32 / 96.;
                    a.layout()
                });
                return 0;
            }
            WM_SIZE => {
                update(App::editor_up);
                if w != SIZE_MINIMIZED as usize {
                    update(App::layout);
                } else {
                    update(|a| a.session.request_display(None, None));
                }
                return 0;
            }
            WM_COMMAND => {
                let id = w as Id;
                let code = (w >> 16) as u32;
                update(|a| {
                    if a.scene.node(id).is_none() {
                        return;
                    }
                    match code {
                        BN_CLICKED => a.command(id),
                        EN_CHANGE => a.edit_changed(id),
                        EN_SETFOCUS | EN_KILLFOCUS | BN_SETFOCUS | BN_KILLFOCUS => a.invalidate(),
                        _ => {}
                    }
                });
                return 0;
            }
            WM_DRAWITEM => {
                let item = &*(l as *const DRAWITEMSTRUCT);
                read(|a| {
                    if let Ok(mut painter) = a.painter.try_borrow_mut() {
                        painter.button(a, item)
                    }
                });
                return 1;
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                let id = GetDlgCtrlID(l as HWND) as Id;
                let dc = w as HDC;
                if let Some((fg, bg)) =
                    read(|a| a.scene.node(id).map(|n| (n.color, n.bg))).flatten()
                {
                    SetBkMode(dc, OPAQUE as i32);
                    SetTextColor(dc, rgb(fg));
                    SetBkColor(dc, rgb(bg));
                    SetDCBrushColor(dc, rgb(bg));
                    return GetStockObject(DC_BRUSH) as isize;
                }
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                read(|a| {
                    if let Ok(mut painter) = a.painter.try_borrow_mut() {
                        painter.window(a, dc, client(hwnd))
                    }
                });
                EndPaint(hwnd, &ps);
                return 0;
            }
            WM_PRINTCLIENT => {
                read(|a| {
                    if let Ok(mut painter) = a.painter.try_borrow_mut() {
                        painter.window(a, w as HDC, client(hwnd))
                    }
                });
                return 0;
            }
            WM_DROPFILES => {
                let path = drop_path(w as HDROP);
                update(|a| a.open(path));
                return 0;
            }
            WM_LBUTTONDOWN => {
                update(|a| {
                    if a.page == Page::Editor {
                        if a.editor_down(x, y) {
                            SetCapture(hwnd);
                        }
                    } else {
                        a.mouse_down(x, y)
                    }
                });
                return 0;
            }
            WM_LBUTTONUP => {
                update(|a| {
                    a.drag = None;
                    a.editor_up();
                });
                ReleaseCapture();
                return 0;
            }
            WM_CAPTURECHANGED => {
                update(|a| {
                    a.drag = None;
                    a.editor_up();
                });
                return 0;
            }
            WM_MOUSEMOVE => {
                update(|a| {
                    if a.page == Page::Editor {
                        a.editor_move(x, y);
                    } else if let Some((px, py)) = a.drag {
                        a.drag = Some((x, y));
                        a.pan(px - x, py - y)
                    }
                });
                return 0;
            }
            WM_MOUSEWHEEL => {
                let clicks = (w >> 16) as i16 as i32;
                update(|a| a.scroll_by(-clicks * 52 / 120));
                return 0;
            }
            READY => {
                update(App::received);
                return 0;
            }
            UPDATE_READY => {
                update(App::update_reply);
                return 0;
            }
            REDRAW => {
                update(App::layout);
                return 0;
            }
            WM_TIMER if w == TYPING => {
                update(|a| {
                    a.debounce(false);
                    a.session.begin();
                    a.layout()
                });
                return 0;
            }
            #[cfg(feature = "qa")]
            WM_TIMER if w == qa::TIMER => {
                qa::step(hwnd);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}
// Keep the package's own shell identity. Supply native handles as well,
// including exact small/large sizes for the current monitor. LR_SHARED
// handles belong to Windows and can remain attached to the window class.
fn window_icon(dpi: u32, small: bool) -> HICON {
    unsafe {
        let module = GetModuleHandleW(null());
        let name = 101usize as *const u16;
        let (x, y) = if small {
            (SM_CXSMICON, SM_CYSMICON)
        } else {
            (SM_CXICON, SM_CYICON)
        };
        let h = LoadImageW(
            module,
            name,
            IMAGE_ICON,
            GetSystemMetricsForDpi(x, dpi),
            GetSystemMetricsForDpi(y, dpi),
            LR_SHARED,
        );
        if h.is_null() {
            LoadIconW(module, name)
        } else {
            h
        }
    }
}
fn apply_icons(hwnd: HWND, dpi: u32) {
    for (kind, small) in [(ICON_BIG, false), (ICON_SMALL, true)] {
        let h = window_icon(dpi, small);
        if !h.is_null() {
            unsafe {
                SendMessageW(hwnd, WM_SETICON, kind as usize, h as isize);
            }
        }
    }
}
pub fn run(
    quick: bool,
    path: Option<Result<PathBuf, String>>,
    picker: bool,
    offline: bool,
    startup_owner: bool,
) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let initialized = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let class = wide("IMAGEINWindow.2");
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: window_icon(GetDpiForSystem(), false),
            hIconSm: window_icon(GetDpiForSystem(), true),
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return;
        }
        let r = desired(quick, cursor_monitor(), None);
        let title = wide("IMAGEIN");
        let hwnd = CreateWindowExW(
            EX_STYLE,
            class.as_ptr(),
            title.as_ptr(),
            STYLE,
            r.x,
            r.y,
            r.w,
            r.h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        apply_icons(hwnd, GetDpiForWindow(hwnd));
        let mut app = App::new(hwnd, quick, offline);
        app.startup_owner = startup_owner;
        app.scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
        app.color_title();
        WINDOW.with(|c| *c.borrow_mut() = Some(app));
        update(|a| {
            if let Some(file) = path {
                a.open(file)
            } else {
                a.layout()
            }
        });
        ShowWindow(hwnd, SW_SHOWNORMAL);
        update(|a| {
            a.focus(
                if a.scene.node(OPEN).is_some() && a.session.stage == Stage::Empty {
                    OPEN
                } else {
                    MAX
                },
                true,
            )
        });
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
        if picker {
            PostMessageW(hwnd, WM_COMMAND, OPEN as usize, 0);
        }
        timing::mark("controls");
        update(|a| a.check_updates(false));
        let mut stage = Stage::Empty;
        #[cfg(feature = "qa")]
        qa::start(hwnd);
        let mut event = MSG::default();
        while GetMessageW(&mut event, null_mut(), 0, 0) > 0 {
            // Native buttons still own clicks, keyboard focus and accessibility.
            // Only redraw on entry/leave. There is no polling or animation timer.
            const MOUSE_LEAVE: u32 = 0x02a3;
            if matches!(event.message, WM_MOUSEMOVE | MOUSE_LEAVE) {
                update(|a| {
                    let id = GetDlgCtrlID(event.hwnd) as Id;
                    let hover = if event.message == WM_MOUSEMOVE
                        && a.controls.get(&id) == Some(&event.hwnd)
                        && a.scene
                            .node(id)
                            .is_some_and(|n| n.interactive() && n.face != Face::Edit)
                    {
                        Some(id)
                    } else if event.message == MOUSE_LEAVE && a.hover != Some(id) {
                        return;
                    } else {
                        None
                    };
                    if a.hover != hover {
                        if let Some(old) = a.hover {
                            InvalidateRect(a.controls[&old], null(), 0);
                        }
                        a.hover = hover;
                        if hover.is_some() {
                            TrackMouseEvent(&mut TRACKMOUSEEVENT {
                                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: event.hwnd,
                                dwHoverTime: 0,
                            });
                            InvalidateRect(event.hwnd, null(), 0);
                        }
                    }
                });
            }
            if event.message == WM_KEYDOWN {
                if (event.wParam == VK_RETURN as usize
                    || event.wParam == VK_S as usize && GetKeyState(VK_CONTROL as i32) < 0)
                    && event.lParam & (1 << 30) != 0
                {
                    continue;
                }
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                let shift = GetKeyState(VK_SHIFT as i32) < 0;
                if update(|a| a.key(event.wParam as u16, ctrl, shift)).unwrap_or(false) {
                    continue;
                }
            }
            TranslateMessage(&event);
            DispatchMessageW(&event);
            // A result posted during the modal OS picker could have been
            // delivered within that nested message pump. Drain it here too.
            update(App::received);
            update(App::update_reply);
            if timing::enabled()
                && let Some(current) = read(|a| a.session.stage)
                && current != stage
            {
                stage = current;
                if let Some(status) = match current {
                    Stage::Ready => Some("ready"),
                    Stage::Saved => Some("saved"),
                    Stage::Error => Some("error"),
                    _ => None,
                } {
                    RedrawWindow(hwnd, null(), null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
                    timing::mark(status);
                }
            }
        }
        WINDOW.with(|c| *c.borrow_mut() = None);
        if initialized {
            CoUninitialize()
        }
    }
}
