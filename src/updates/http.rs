//! Blocking WinHTTP handles are confined to a short-lived background thread.
//! No arbitrary host, redirect, cookies, credentials or response URLs.
use super::MAX_BODY;
use crate::wide;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(ptr: *mut c_void) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }
    fn option(&self, id: u32, value: u32) -> bool {
        unsafe { WinHttpSetOption(self.0, id, (&value as *const u32).cast(), 4) != 0 }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

pub(super) fn get() -> Option<Vec<u8>> {
    let start = Instant::now();
    let in_time = || start.elapsed() < Duration::from_secs(5);
    // SAFETY: each pointer outlives its synchronous call. Optional buffers
    // are null, WinHTTP owns each handle until dropped in reverse order.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide("IMAGEIN-Release-Check").as_ptr(),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 1300, 1300, 1300, 1500) == 0
            || !session.option(WINHTTP_OPTION_CONNECT_RETRIES, 1)
        {
            return None;
        }
        let host = Handle::new(WinHttpConnect(
            session.0,
            wide("api.github.com").as_ptr(),
            443,
            0,
        ))?;
        let request = Handle::new(WinHttpOpenRequest(
            host.0,
            wide("GET").as_ptr(),
            wide("/repos/pyrosensei/IMAGEIN/releases?per_page=20").as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if !request.option(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS,
        ) || !in_time()
            || WinHttpSendRequest(
                request.0,
                wide("Accept: application/vnd.github+json\r\n").as_ptr(),
                u32::MAX,
                null(),
                0,
                0,
                0,
            ) == 0
            || !in_time()
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        let mut size = 4;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
            || status != 200
        {
            return None;
        }
        let mut data = Vec::new();
        let mut block = [0u8; 8192];
        while in_time() {
            let mut read = 0;
            if WinHttpReadData(
                request.0,
                block.as_mut_ptr().cast(),
                block.len() as u32,
                &mut read,
            ) == 0
            {
                return None;
            }
            if read == 0 {
                return Some(data);
            }
            if data.len() + read as usize > MAX_BODY {
                return None;
            }
            data.extend_from_slice(&block[..read as usize]);
        }
    }
    None
}
