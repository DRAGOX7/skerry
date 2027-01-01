//! One page from the internet, for the weather, your calendars and what you translate. Nothing else in the island goes online.

use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

#[derive(Debug, PartialEq)]
pub enum Fail { Status(u32), Big, Away, Slow }

/// Closed when it goes.
struct Open(*mut c_void);
impl Open { fn new(h: *mut c_void) -> Result<Self, Fail> { if h.is_null() { Err(Fail::Away) } else { Ok(Self(h)) } } }
impl Drop for Open { fn drop(&mut self) { let _ = unsafe { WinHttpCloseHandle(self.0) }; } }

/// The host, the port, the rest and whether it is safe on the way. Nothing: not an address of the web.
pub fn parts(url: &str) -> Option<(&str, u16, &str, bool)> {
    let safe = url.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://"));
    let rest = if safe { &url[8..] } else if url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://")) { &url[7..] } else { return None };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(end);
    let (host, port) = match host.rsplit_once(':') { Some((h, p)) if !h.ends_with(']') || !p.is_empty() => (h, p.parse().ok()?), _ => (host, if safe { 443 } else { 80 }) };
    (!host.is_empty() && !host.contains(|c: char| c.is_whitespace() || c == '@')).then_some((host, port, path.split('#').next().unwrap(), safe))
}

pub fn get(url: &str, patience: Duration, most: usize) -> Result<Vec<u8>, Fail> { match talk(url, patience, most)? { (200..300, b) => Ok(b), (s, _) => Err(Fail::Status(s)) } }

/// The page's number, and what it says, whether all went well or not.
pub fn talk(url: &str, patience: Duration, most: usize) -> Result<(u32, Vec<u8>), Fail> {
    let (host, port, path, safe) = parts(url).ok_or(Fail::Away)?;
    let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    let ends = Instant::now() + patience;
    let away = |e: windows::core::Error| if e.code().0 as u32 == 0x8007_2EE2 { Fail::Slow } else { Fail::Away };
    unsafe {
        let session = Open::new(WinHttpOpen(w!("Skerry/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let t = patience.as_millis() as i32;
        WinHttpSetTimeouts(session.0, t, t, t, t).map_err(away)?;
        let _ = WinHttpSetOption(Some(session.0), WINHTTP_OPTION_DECOMPRESSION, Some(&(WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE).to_le_bytes()));
        let there = Open::new(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
        let r = Open::new(WinHttpOpenRequest(there.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if safe { WINHTTP_FLAG_SECURE } else { Default::default() }))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(away)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(away)?;
        let (mut status, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut _ as _), &mut n, std::ptr::null_mut()).map_err(away)?;
        let (mut all, mut b) = (Vec::new(), vec![0u8; 1 << 15]);
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n).map_err(away)?;
            if n == 0 { return Ok((status, all)); }
            all.extend_from_slice(&b[..n as usize]);
            if all.len() > most { return Err(Fail::Big); }
            if Instant::now() > ends { return Err(Fail::Slow); }
        }
    }
}

/// Words as they go into an address.
pub fn escape(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_in_its_parts() {
        assert_eq!(parts("https://a.example.com/x/y?z=1#q"), Some(("a.example.com", 443, "/x/y?z=1", true)));
        assert_eq!(parts("HTTP://localhost:8080"), Some(("localhost", 8080, "", false)));
        assert_eq!([parts("ftp://a"), parts("https://"), parts("https://me@x/"), parts("nonsense"), parts("https://a:b/")], [None; 5]);
        assert_eq!(escape("São Paulo&x"), "S%C3%A3o%20Paulo%26x");
    }

    #[test]
    fn reads_from_a_server_of_our_own() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || for (i, s) in l.incoming().enumerate() {
            let mut s = s.unwrap(); let mut b = [0; 2000]; let n = s.read(&mut b).unwrap();
            assert!(b[..n].starts_with(b"GET /a%20b?c=1 HTTP/1.1"));
            let _ = s.write_all(if i == 1 { b"HTTP/1.1 404 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n" } else { b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello" });
        });
        let url = format!("http://127.0.0.1:{port}/a%20b?c=1");
        let t = Duration::from_secs(5);
        assert_eq!(get(&url, t, 100), Ok(b"hello".to_vec()));
        assert_eq!(get(&url, t, 100), Err(Fail::Status(404)));
        assert_eq!(get(&url, t, 3), Err(Fail::Big));
        assert_eq!(get("http://127.0.0.1:1/", Duration::from_secs(3), 9), Err(Fail::Away));
    }
}
