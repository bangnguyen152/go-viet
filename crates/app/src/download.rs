//! Minimal HTTPS download through WinHTTP, which uses the certificates, proxy
//! and TLS updates of Windows. Only the update button leads here.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Networking::WinHttp::*;

use crate::win::wide;

const TIMEOUT_MS: i32 = 20_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    NotFound,
    TooLarge,
    Failed,
}

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, Error> {
        if handle.is_null() {
            Err(Error::Failed)
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn check(ok: i32) -> Result<(), Error> {
    if ok == 0 { Err(Error::Failed) } else { Ok(()) }
}

/// Splits a URL into host, port, path and whether it is encrypted.
fn split(url: &str) -> Option<(&str, u16, &str, bool)> {
    let (rest, secure) = match url.strip_prefix("https://") {
        Some(rest) => (rest, true),
        None if cfg!(feature = "update-test") => (url.strip_prefix("http://")?, false),
        None => return None,
    };
    let (host, path) = rest.split_at(rest.find('/')?);
    let (host, port) = match host.split_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (host, if secure { 443 } else { 80 }),
    };
    Some((host, port, path, secure))
}

/// Downloads a file of at most `limit` bytes. Redirects are followed, but
/// Windows refuses any that lead from HTTPS to HTTP.
pub fn get(url: &str, limit: usize) -> Result<Vec<u8>, Error> {
    let (host, port, path, secure) = split(url).ok_or(Error::Failed)?;
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide("GoViet").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        check(WinHttpSetTimeouts(
            session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS,
        ))?;
        let server = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            if secure { WINHTTP_FLAG_SECURE } else { 0 },
        ))?;
        check(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
        check(WinHttpReceiveResponse(request.0, null_mut()))?;

        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        check(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ))?;
        match status {
            200 => {}
            404 => return Err(Error::NotFound),
            _ => return Err(Error::Failed),
        }

        let mut body = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0;
            check(WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            ))?;
            if read == 0 {
                return Ok(body);
            }
            if body.len() + read as usize > limit {
                return Err(Error::TooLarge);
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Error, get, split};

    /// Needs the internet: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn github_release_with_redirect() {
        let latest = "https://github.com/bangnguyen152/pulse-bar/releases/latest/download";
        let file = get(&format!("{latest}/manifest.json"), 65536).unwrap();
        assert!(file.starts_with(b"{"));
        assert_eq!(
            get(&format!("{latest}/manifest.json"), 10),
            Err(Error::TooLarge)
        );
        assert_eq!(get(&format!("{latest}/missing"), 10), Err(Error::NotFound));
    }

    #[test]
    fn only_https() {
        assert_eq!(split("https://a.b/c/d"), Some(("a.b", 443, "/c/d", true)));
        assert_eq!(split("ftp://a.b/c"), None);
        if !cfg!(feature = "update-test") {
            assert_eq!(split("http://a.b/c"), None);
        }
    }
}
