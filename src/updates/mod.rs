use super::tr;
use shanami_task_manager::windows::wide;
use std::{ffi::c_void, io, ptr};
use windows::{
    Win32::{
        Networking::WinHttp::*,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{PCWSTR, w},
};
const RELEASES: &str = "https://github.com/misutesu-desu/shanami-task-manager/releases";
struct Internet(*mut c_void);
impl Internet {
    fn new(p: *mut c_void) -> io::Result<Self> {
        if p.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(p))
        }
    }
}
impl Drop for Internet {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn location() -> io::Result<String> {
    unsafe {
        let session = Internet::new(WinHttpOpen(
            w!("Shanami/0.1.0"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 4000, 4000, 5000, 5000).map_err(io::Error::other)?;
        let conn = Internet::new(WinHttpConnect(session.0, w!("github.com"), 443, 0))?;
        let req = Internet::new(WinHttpOpenRequest(
            conn.0,
            w!("HEAD"),
            w!("/misutesu-desu/shanami-task-manager/releases/latest"),
            None,
            None,
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()),
        )
        .map_err(io::Error::other)?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).map_err(io::Error::other)?;
        WinHttpReceiveResponse(req.0, ptr::null_mut()).map_err(io::Error::other)?;
        let mut status = 0u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&raw mut status).cast()),
            &mut 4,
            ptr::null_mut(),
        )
        .map_err(io::Error::other)?;
        if !matches!(status, 301 | 302 | 303 | 307 | 308) {
            return Err(io::Error::other(format!("HTTP {status}")));
        }
        let mut buf = [0u16; 1024];
        let mut len = 2048;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_LOCATION,
            None,
            Some(buf.as_mut_ptr().cast()),
            &mut len,
            ptr::null_mut(),
        )
        .map_err(io::Error::other)?;
        String::from_utf16(&buf[..len as usize / 2]).map_err(io::Error::other)
    }
}
fn version(text: &str) -> io::Result<[u32; 3]> {
    let mut fields = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut value = [0; 3];
    for v in &mut value {
        let s = fields.next().ok_or(io::ErrorKind::InvalidData)?;
        if !s.bytes().all(|b| b.is_ascii_digit()) || s.len() > 1 && s.starts_with('0') {
            return Err(io::ErrorKind::InvalidData.into());
        }
        *v = s.parse().map_err(|_| io::ErrorKind::InvalidData)?;
    }
    if fields.next().is_some() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(value)
}
fn check(
    response: io::Result<String>,
    current: &str,
    open: impl FnOnce(&str) -> io::Result<()>,
) -> io::Result<String> {
    let url = response?;
    if url == RELEASES {
        return Ok(tr("Henüz yayınlanmış sürüm yok.", "No releases yet.").into());
    }
    let tag = url
        .strip_prefix(&format!("{RELEASES}/tag/"))
        .ok_or(io::ErrorKind::InvalidData)?;
    if version(tag)? > version(current)? {
        open(&url)?;
        Ok(tr(
            "Yeni sürüm tarayıcıda açıldı.",
            "New release opened in browser.",
        )
        .into())
    } else {
        Ok(tr("Sürüm güncel.", "Up to date.").into())
    }
}
pub fn run() -> io::Result<String> {
    check(location(), env!("CARGO_PKG_VERSION"), |url| {
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide(url).as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    })
    .map_err(|e| {
        io::Error::other(format!(
            "{} ({e})",
            tr("Sürüm kontrolü başarısız", "Update check failed")
        ))
    })
}
#[test]
fn validate_before_opening() {
    let url = |v| Ok(format!("{RELEASES}/tag/{v}"));
    let never = |_: &str| panic!("unexpected browser launch");
    for tag in ["v1.2.3", "1.2.2"] {
        check(url(tag), "1.2.3", never).unwrap();
    }
    for tag in [
        "v1.2",
        "2.0.0/asset",
        "v1.2.4?redirect",
        "1.2.03",
        "v1.2.4-pre",
    ] {
        assert!(check(url(tag), "1.2.3", never).is_err())
    }
    for kind in [io::ErrorKind::NotConnected, io::ErrorKind::TimedOut] {
        assert!(check(Err(kind.into()), "1.2.3", never).is_err())
    }
    assert!(check(Ok("https://example.org/tag/v2.0.0".into()), "1.2.3", never).is_err());
    check(Ok(RELEASES.into()), "1.2.3", never).unwrap();
    let mut opened = String::new();
    check(url("v1.10.0"), "1.2.3", |s| {
        opened = s.into();
        Ok(())
    })
    .unwrap();
    assert_eq!(opened, format!("{RELEASES}/tag/v1.10.0"));
}
