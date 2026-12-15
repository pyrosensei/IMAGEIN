//! Optional local benchmark markers, only with --timings. No paths, file
//! contents, network, state files, timers or logging in ordinary launches.
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::System::Performance::QueryPerformanceCounter;
static ENABLED: AtomicBool = AtomicBool::new(false);
pub fn start() {
    ENABLED.store(true, Ordering::Relaxed);
    mark("main")
}
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}
pub fn mark(name: &str) {
    if enabled() {
        let mut tick = 0i64;
        unsafe {
            QueryPerformanceCounter(&mut tick);
        }
        eprintln!("{name} {tick}");
    }
}
