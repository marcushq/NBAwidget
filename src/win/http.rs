//! HTTPS through WinHTTP: Windows supplies the TLS, proxy and gzip code.

use super::util::wide;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;

const MAX_BODY: usize = 8 * 1024 * 1024;

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Result<Handle, String> {
        if raw.is_null() { Err(last_error()) } else { Ok(Handle(raw)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn last_error() -> String {
    match unsafe { GetLastError() } {
        ERROR_WINHTTP_NAME_NOT_RESOLVED | ERROR_WINHTTP_CANNOT_CONNECT => "không có mạng".into(),
        ERROR_WINHTTP_TIMEOUT => "máy chủ không trả lời".into(),
        code => format!("lỗi mạng {code}"),
    }
}

fn check(ok: i32) -> Result<(), String> {
    if ok == 0 { Err(last_error()) } else { Ok(()) }
}

pub struct Client(Handle);

impl Client {
    pub fn new() -> Result<Client, String> {
        unsafe {
            let session = Handle::new(WinHttpOpen(
                wide(nbacore::brand::ID).as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
            WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 10_000);
            let all = WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE;
            WinHttpSetOption(session.0, WINHTTP_OPTION_DECOMPRESSION, (&all as *const u32).cast(), 4);
            Ok(Client(session))
        }
    }

    pub fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let rest = url.strip_prefix("https://").ok_or("địa chỉ không an toàn")?;
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        unsafe {
            let connection = Handle::new(WinHttpConnect(self.0 .0, wide(host).as_ptr(), 443, 0))?;
            let request = Handle::new(WinHttpOpenRequest(
                connection.0, wide("GET").as_ptr(), wide(path).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
            check(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
            check(WinHttpReceiveResponse(request.0, null_mut()))?;

            let (mut status, mut size) = (0u32, 4u32);
            check(WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(),
                (&mut status as *mut u32).cast(), &mut size, null_mut()))?;
            if status != 200 {
                return Err(format!("HTTP {status}"));
            }

            let mut body = Vec::with_capacity(256 * 1024);
            loop {
                let mut read = 0;
                body.reserve(16 * 1024);
                let space = body.spare_capacity_mut();
                check(WinHttpReadData(request.0, space.as_mut_ptr().cast(), space.len() as u32, &mut read))?;
                if read == 0 {
                    return Ok(body);
                }
                // SAFETY: WinHTTP has just written this many bytes there.
                body.set_len(body.len() + read as usize);
                if body.len() > MAX_BODY {
                    return Err("phản hồi quá lớn".into());
                }
            }
        }
    }
}
