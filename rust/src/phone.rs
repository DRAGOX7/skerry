//! Passes files between this PC and one phone, straight over the Wi-Fi they share. It only listens while you have it open.
//!
//! The address in the code has two parts. The first, a long random path, goes over the network. The second, after the #, is the key:
//! a browser never sends that part, so only who scanned the code has it. Names, file contents and answers are all encrypted with it,
//! because a plain http page on a home network can't have a certificate. The first device that proves it has the key is the only one
//! that is served.

use crate::json;
use crate::seal::{letters, random, same, Key, TAG};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PIECE: usize = 256 << 10;
const MESSAGE: usize = 64 << 10;
const HEAD: usize = 16 << 10;
/// So many lines at a time, and so many files on their way here.
const MANY: usize = 16;
const COMING: usize = 4;
const WAITS: Duration = Duration::from_secs(300);
const QUIET: Duration = Duration::from_secs(600);
const LONGEST: Duration = Duration::from_secs(7200);
const PAGE: &str = include_str!("../../DynamicIsland/Assets/phone.html");

/// A file on its way, how far it is, and whether it comes from the phone.
#[derive(Clone, PartialEq, Debug)]
pub struct Now { pub name: String, pub part: f64, pub coming: bool }

/// What the island shows of it. `arrived`: files that came since it was last asked.
#[derive(Clone, Default)]
pub struct Told { pub phone: Option<&'static str>, pub now: Option<Now>, /** The last one that went over whole. */ pub sent: Option<String>, pub arrived: Vec<String> }

struct Incoming { name: String, temp: PathBuf, size: u64, got: u64, next: u32, file: std::fs::File }

#[derive(Default)]
struct Work {
    device: Option<String>,
    /// A file keeps its number while the link is open.
    ids: Vec<String>,
    stream: u32,
    to_send: HashMap<u32, String>,
    coming: HashMap<u32, Arc<Mutex<Option<Incoming>>>>,
    /// Files that are whole, and the number of their last piece.
    complete: HashMap<u32, u32>,
}

struct All {
    path: String,
    message: [u8; 32],
    down: [u8; 32],
    up: [u8; 32],
    folder: Option<PathBuf>,
    offer: Mutex<Vec<String>>,
    told: Mutex<Told>,
    work: Mutex<Work>,
    lines: Mutex<(u32, HashMap<u32, TcpStream>)>,
    stop: AtomicBool,
    opened: Instant,
    /// Since it opened, in milliseconds.
    seen: AtomicU64,
    said: AtomicU64,
    wake: std::boxed::Box<dyn Fn() + Send + Sync>,
}

pub struct Phone { all: Arc<All>, door: (IpAddr, u16), pub address: String }

impl Phone {
    /// `folder`: where files from the phone go.
    pub fn start(at: Ipv4Addr, folder: Option<PathBuf>, wake: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        let secret: [u8; 16] = random();
        // three keys out of one secret, so that no two kinds of traffic share one
        let both: [u8; 32] = std::array::from_fn(|i| secret[i % 16]);
        let keys = Key::new(&both)?.close(&[0; 12], &[], &[0; 96])?;
        let key = |i: usize| -> [u8; 32] { keys[32 * i..][..32].try_into().unwrap() };
        let path = format!("/{}", letters(&random::<9>()));
        let l = TcpListener::bind((at, 0)).ok()?;
        let port = l.local_addr().ok()?.port();
        let all = Arc::new(All::new(path, [key(0), key(1), key(2)], folder, std::boxed::Box::new(wake)));
        let own = all.clone();
        std::thread::Builder::new().name("phone".into()).stack_size(128 << 10).spawn(move || for s in l.incoming() {
            if own.stop.load(Relaxed) { return; }
            let Ok(s) = s else { std::thread::sleep(Duration::from_millis(50)); continue };
            let Some(n) = own.enter(&s) else { continue };
            let one = own.clone();
            if std::thread::Builder::new().stack_size(256 << 10).spawn(move || { one.serve(s); one.lines.lock().unwrap().1.remove(&n); }).is_err() { own.lines.lock().unwrap().1.remove(&n); }
        }).ok()?;
        Some(Self { address: format!("http://{at}:{port}{}#{}", all.path, letters(&secret)), all, door: (at.into(), port) })
    }

    /// The files the phone can have.
    pub fn offer(&self, files: Vec<String>) { *self.all.offer.lock().unwrap() = files; }
    pub fn told(&self) -> Told { let mut t = self.all.told.lock().unwrap(); let now = t.clone(); t.arrived.clear(); now }

    /// Nobody uses it any more.
    pub fn expired(&self) -> bool {
        let (on, quiet) = (self.all.told.lock().unwrap().phone.is_some(), self.all.opened.elapsed().saturating_sub(Duration::from_millis(self.all.seen.load(Relaxed))));
        self.all.opened.elapsed() > LONGEST || quiet > if on { QUIET } else { WAITS }
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.all.stop.store(true, Relaxed);
        for s in self.all.lines.lock().unwrap().1.values() { let _ = s.shutdown(Shutdown::Both); }
        // the door is waiting for someone: this is the last one
        let _ = TcpStream::connect_timeout(&self.door.into(), Duration::from_millis(300));
        let left: Vec<_> = self.all.work.lock().unwrap().coming.drain().map(|c| c.1).collect();
        for f in left { if let Some(f) = f.lock().unwrap().take() { f.drop_it(); } }
    }
}

impl Incoming { fn drop_it(self) { let Self { file, temp, .. } = self; drop(file); let _ = std::fs::remove_file(temp); } }

/// Which file, which piece of it. Never the same twice under one key.
fn nonce(stream: u32, piece: u32) -> [u8; 12] { let mut n = [0; 12]; n[..4].copy_from_slice(&stream.to_le_bytes()); n[4..8].copy_from_slice(&piece.to_le_bytes()); n }

fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() { match c { '"' | '\\' => { o.push('\\'); o.push(c); } c if (c as u32) < 32 => o += &format!("\\u{:04x}", c as u32), c => o.push(c) } }
    o + "\""
}

fn send(s: &mut TcpStream, code: u32, body: &[u8], kind: &str, more: &str) -> std::io::Result<()> {
    let mut b = format!("HTTP/1.1 {code} {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{more}\r\n", if code == 200 { "OK" } else { "No" }, body.len()).into_bytes();
    b.extend_from_slice(body);
    s.write_all(&b)
}
fn answer(s: &mut TcpStream, code: u32, body: &[u8]) -> std::io::Result<()> { send(s, code, body, "application/octet-stream", "") }

/// Reads some more, but not after this moment.
fn more(s: &mut TcpStream, to: &mut [u8], ends: Instant) -> Option<usize> {
    s.set_read_timeout(Some(ends.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?)).ok()?;
    s.read(to).ok().filter(|n| *n > 0)
}

impl All {
    fn new(path: String, [message, down, up]: [[u8; 32]; 3], folder: Option<PathBuf>, wake: std::boxed::Box<dyn Fn() + Send + Sync>) -> Self {
        Self { path, message, down, up, folder, offer: Default::default(), told: Default::default(), work: Default::default(), lines: Default::default(), stop: AtomicBool::new(false), opened: Instant::now(), seen: AtomicU64::new(0), said: AtomicU64::new(0), wake }
    }

    fn enter(&self, s: &TcpStream) -> Option<u32> {
        let mut l = self.lines.lock().unwrap();
        if l.1.len() >= MANY || self.stop.load(Relaxed) { return None; }
        let n = l.0;
        l.0 += 1;
        l.1.insert(n, s.try_clone().ok()?);
        Some(n)
    }

    fn here(&self) { self.seen.store(self.opened.elapsed().as_millis() as u64, Relaxed); }
    fn tell(&self, change: impl FnOnce(&mut Told)) { if self.stop.load(Relaxed) { return; } change(&mut self.told.lock().unwrap()); (self.wake)(); }
    fn far(&self, name: &str, part: f64, coming: bool) {
        let now = self.opened.elapsed().as_millis() as u64;
        if now.saturating_sub(self.said.load(Relaxed)) < 150 { return; }
        self.said.store(now, Relaxed);
        self.tell(|t| t.now = Some(Now { name: name.into(), part, coming }));
    }

    fn serve(&self, mut s: TcpStream) {
        let _ = (s.set_nodelay(true), s.set_write_timeout(Some(Duration::from_secs(60))));
        let (mut b, mut part) = (Vec::new(), vec![0u8; HEAD]);
        loop {
            let ends = Instant::now() + Duration::from_secs(30);
            let end = loop {
                if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") { break i; }
                if b.len() >= HEAD { return; }
                let Some(n) = more(&mut s, &mut part, ends) else { return };
                b.extend_from_slice(&part[..n]);
            };
            let head = String::from_utf8_lossy(&b[..end]).into_owned();
            let mut lines = head.split("\r\n");
            let mut first = lines.next().unwrap_or("").split(' ');
            let (Some(verb), Some(path)) = (first.next(), first.next()) else { return };
            let path = path.split('?').next().unwrap_or("");
            let length = lines.filter_map(|l| l.split_once(':')).filter(|l| l.0.eq_ignore_ascii_case("content-length")).last().map_or(Some(0), |l| l.1.trim().parse::<usize>().ok()).unwrap_or(usize::MAX);
            // anything that doesn't know the path gets nothing, and isn't told why
            if !path.is_char_boundary(self.path.len()) || !same(path.get(..self.path.len()).unwrap_or("").as_bytes(), self.path.as_bytes()) || length > MESSAGE.max(PIECE + TAG) { let _ = answer(&mut s, 404, &[]); return; }

            b.drain(..end + 4);
            let ends = Instant::now() + Duration::from_secs(60);
            while b.len() < length { let Some(n) = more(&mut s, &mut part, ends) else { return }; b.extend_from_slice(&part[..n]); }
            let rest = b.split_off(length);
            let body = std::mem::replace(&mut b, rest);

            let parts: Vec<&str> = path[self.path.len()..].split('/').filter(|p| !p.is_empty()).collect();
            let done = match (verb, &parts[..]) {
                ("GET", []) => self.page(&mut s),
                ("POST", ["m"]) => self.message(&mut s, &body),
                ("GET", ["d", id]) if id.parse::<u32>().is_ok() => self.send_file(&mut s, id.parse().unwrap()),
                ("POST", ["u", id, n]) if id.parse::<u32>().is_ok() && n.parse::<u32>().is_ok() => self.receive(&mut s, id.parse().unwrap(), n.parse().unwrap(), &body),
                _ => { let _ = answer(&mut s, 404, &[]); return; }
            };
            if done.is_err() || self.stop.load(Relaxed) { return; }
        }
    }

    fn page(&self, s: &mut TcpStream) -> std::io::Result<()> {
        let once = letters(&random::<12>());
        send(s, 200, PAGE.replace("%NONCE%", &once).as_bytes(), "text/html; charset=utf-8", &format!("Content-Security-Policy: default-src 'none'; script-src 'nonce-{once}'; style-src 'nonce-{once}'; connect-src 'self'; img-src data: blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n"))
    }

    // -------------------------------------------------------- messages: everything that isn't a file

    fn message(&self, s: &mut TcpStream, body: &[u8]) -> std::io::Result<()> {
        let key = Key::new(&self.message);
        // without the key, or changed on the way
        let Some((key, plain)) = key.filter(|_| body.len() >= 12 + TAG && body.len() <= MESSAGE).and_then(|k| { let p = k.open(body[..12].try_into().unwrap(), &[1], &body[12..])?; Some((k, p)) }) else { return answer(s, 400, &[]) };
        let n: [u8; 12] = random();
        let mut out = n.to_vec();
        out.extend(key.close(&n, &[2], self.reply(&plain).as_bytes()).unwrap_or_default());
        answer(s, 200, &out)
    }

    fn reply(&self, m: &[u8]) -> String {
        let text = |n: &str| json::at(m, &[n]).and_then(json::text).unwrap_or_default();
        let number = |n: &str| json::at(m, &[n]).and_then(json::number).filter(|v| *v >= 0.0 && v.fract() == 0.0 && *v < 9e15).map(|v| v as u64);
        let error = |e: &str| format!("{{\"error\":{}}}", quote(e));
        let op = text("op");
        if op == "hi" {
            let id = letters(&random::<16>());
            { let mut w = self.work.lock().unwrap(); if w.device.is_some() { return error("used"); } w.device = Some(id.clone()); }
            self.here();
            self.tell(|t| t.phone = Some(match text("name").as_str() { "iPhone" => "iPhone", "iPad" => "iPad", "Android" => "Android phone", _ => "Phone" }));
            return format!("{{\"d\":{}}}", quote(&id));
        }
        if !self.work.lock().unwrap().device.as_ref().is_some_and(|d| same(text("d").as_bytes(), d.as_bytes())) { return error("used"); }
        self.here();
        match op.as_str() {
            "list" => {
                let files = self.offer.lock().unwrap().clone();
                let mut w = self.work.lock().unwrap();
                let all: Vec<_> = files.iter().filter_map(|p| {
                    let size = std::fs::metadata(p).ok().filter(|m| m.is_file())?.len();
                    let i = w.ids.iter().position(|i| i == p).unwrap_or_else(|| { w.ids.push(p.clone()); w.ids.len() - 1 });
                    Some(format!("{{\"i\":{},\"name\":{},\"size\":{size}}}", i + 1, quote(crate::clips::name(p))))
                }).collect();
                format!("{{\"files\":[{}]}}", all.join(","))
            }
            "get" => {
                let mut w = self.work.lock().unwrap();
                let path = number("i").and_then(|i| w.ids.get((i as usize).wrapping_sub(1)).cloned());
                // it may have left the shelf since the phone saw it
                let Some(path) = path.filter(|p| self.offer.lock().unwrap().contains(p) && Path::new(p).is_file()) else { return error("gone") };
                w.stream += 1;
                let id = w.stream;
                w.to_send.insert(id, path);
                format!("{{\"id\":{id}}}")
            }
            "up" => {
                let (Some(size), Some(folder)) = (number("size"), self.folder.as_ref().filter(|f| f.is_dir())) else { return error("folder") };
                if room(folder).is_some_and(|r| r < size + (200 << 20)) { return error("full"); }
                let name = safe_name(&text("name"));
                let mut w = self.work.lock().unwrap();
                if w.coming.len() >= COMING { return error("busy"); }
                w.stream += 1;
                let id = w.stream;
                let temp = folder.join(format!("{name}.{id}.fromphone"));
                let Ok(file) = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(&temp) else { return error("folder") };
                w.coming.insert(id, Arc::new(Mutex::new(Some(Incoming { name, temp, size, got: 0, next: 0, file }))));
                format!("{{\"id\":{id}}}")
            }
            "cancel" => {
                let gone = number("id").and_then(|i| self.work.lock().unwrap().coming.remove(&(i as u32)));
                if let Some(f) = gone.and_then(|g| g.lock().unwrap().take()) { f.drop_it(); self.tell(|t| t.now = None); }
                "{\"ok\":true}".into()
            }
            _ => error("unknown"),
        }
    }

    // -------------------------------------------------------- files

    fn send_file(&self, s: &mut TcpStream, id: u32) -> std::io::Result<()> {
        // each is good for one go
        let path = self.work.lock().unwrap().to_send.remove(&id);
        let Some((path, mut f)) = path.and_then(|p| { let f = std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).ok()?; Some((p, f)) }) else { return answer(s, 404, &[]) };
        let name = crate::clips::name(&path).to_string();
        let r = (|| {
            let size = f.metadata()?.len();
            let pieces = size.div_ceil(PIECE as u64).max(1);
            let key = Key::new(&self.down).ok_or(std::io::ErrorKind::Unsupported)?;
            s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n", size + pieces * TAG as u64).as_bytes())?;
            let (mut plain, mut sent) = (vec![0u8; PIECE], 0);
            for n in 0..pieces {
                if self.stop.load(Relaxed) { return Err(std::io::ErrorKind::Interrupted.into()); }
                let want = (size - sent).min(PIECE as u64) as usize;
                f.read_exact(&mut plain[..want])?;
                s.write_all(&key.close(&nonce(id, n as u32), &[(n == pieces - 1) as u8], &plain[..want]).ok_or(std::io::ErrorKind::Unsupported)?)?;
                sent += want as u64;
                self.here();
                self.far(&name, if size == 0 { 1.0 } else { sent as f64 / size as f64 }, false);
            }
            Ok(())
        })();
        self.tell(|t| { t.now = None; if r.is_ok() { t.sent = Some(name); } });
        r
    }

    fn receive(&self, s: &mut TcpStream, id: u32, n: u32, body: &[u8]) -> std::io::Result<()> {
        let (f, had) = { let w = self.work.lock().unwrap(); (w.coming.get(&id).cloned(), w.complete.get(&id) == Some(&n)) };
        if had { return answer(s, 200, &[]); } // it arrived, only our answer got lost
        let Some(held) = f.filter(|_| body.len() >= TAG) else { return answer(s, 404, &[]) };
        let mut held = held.lock().unwrap();
        let Some(f) = held.as_mut() else { return answer(s, 404, &[]) };
        if n + 1 == f.next { return answer(s, 200, &[]); }
        let size = (body.len() - TAG) as u64;
        let last = f.got + size == f.size;
        let fine = n == f.next && f.got + size <= f.size && (last || size == PIECE as u64);
        let Some(plain) = Key::new(&self.up).filter(|_| fine).and_then(|k| k.open(&nonce(id, n), &[last as u8], body)) else { return answer(s, 400, &[]) };
        let give_up = |held: &mut Option<Incoming>| { self.work.lock().unwrap().coming.remove(&id); if let Some(f) = held.take() { f.drop_it(); } self.tell(|t| t.now = None); };
        if f.file.write_all(&plain).is_err() { give_up(&mut held); return answer(s, 500, &[]); }
        f.got += size;
        f.next += 1;
        self.here();
        self.far(&f.name, if f.size == 0 { 1.0 } else { f.got as f64 / f.size as f64 }, true);
        if last {
            let Incoming { name, temp, file, .. } = held.take().unwrap();
            drop(file);
            let (stem, end) = halves(&name);
            let made = temp.parent().and_then(|d| crate::convert::settle(&temp, d, stem, end));
            let mut w = self.work.lock().unwrap();
            w.coming.remove(&id);
            let Some(made) = made else { drop(w); let _ = std::fs::remove_file(&temp); self.tell(|t| t.now = None); return answer(s, 500, &[]); };
            w.complete.insert(id, n);
            drop(w);
            // it came from outside: let Windows treat it like any other download
            let made = made.display().to_string();
            let _ = std::fs::write(format!("{made}:Zone.Identifier"), "[ZoneTransfer]\r\nZoneId=3\r\n");
            self.tell(|t| { t.now = None; t.arrived.push(made); });
        }
        answer(s, 200, &[])
    }
}

fn room(folder: &Path) -> Option<u64> {
    let mut n = 0;
    unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&windows::core::HSTRING::from(folder), Some(&mut n), None, None) }.ok()?;
    Some(n)
}

/// A name and its ending, with the dot.
fn halves(name: &str) -> (&str, &str) { match name.rfind('.') { Some(i) if i + 1 < name.len() => name.split_at(i), _ => (name, "") } }

/// Signs that are not seen, but turn words around or hide what comes after.
fn hidden(c: char) -> bool { c.is_control() || matches!(c, '\u{AD}' | '\u{600}'..='\u{605}' | '\u{61C}' | '\u{6DD}' | '\u{70F}' | '\u{8E2}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}') }

/// Only a name, never a place, and nothing in it that hides what it is.
fn safe_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("");
    let name: String = name.chars().filter(|c| !"<>:\"|?*".contains(*c) && !hidden(*c)).collect();
    let name = name.trim_matches([' ', '.']);
    let (mut stem, mut end) = halves(name);
    if end.chars().count() > 20 { (stem, end) = (name, ""); }
    let stem: String = stem.chars().take(120).collect();
    let stem = stem.trim_end_matches([' ', '.']);
    let root = stem.split('.').next().unwrap_or("").to_uppercase();
    let taken = ["CON", "PRN", "AUX", "NUL"].contains(&root.as_str()) || root.chars().count() == 4 && (root.starts_with("COM") || root.starts_with("LPT"));
    let stem = if stem.is_empty() || taken { format!("file {stem}") } else { stem.into() };
    format!("{}{end}", stem.trim())
}

// ------------------------------------------------------------------ this PC

/// The address phones on the same Wi-Fi can reach. Skips what only exists inside this PC, such as WSL and VPNs.
pub fn local_address() -> Option<Ipv4Addr> {
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::*;
    unsafe fn v4(a: &SOCKET_ADDRESS) -> Option<Ipv4Addr> { unsafe { let s = a.lpSockaddr.as_ref()?; (s.sa_family == AF_INET).then(|| Ipv4Addr::from((*(a.lpSockaddr as *const SOCKADDR_IN)).sin_addr.S_un.S_addr.to_ne_bytes())) } }
    let mut b = vec![0u64; 4096];
    for _ in 0..4 {
        let mut n = (b.len() * 8) as u32;
        let e = unsafe { GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(b.as_mut_ptr() as _), &mut n) };
        if e == 111 { b = vec![0; n as usize / 8 + 512]; continue; } // more room
        if e != 0 { return None; }
        let (mut found, mut a) = (vec![], b.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH);
        unsafe { while let Some(i) = a.as_ref() {
            a = i.Next;
            if i.OperStatus != IfOperStatusUp || !matches!(i.IfType, 71 | 6 | 117) { continue; }
            let about = format!("{}{}", i.Description.to_string().unwrap_or_default(), i.FriendlyName.to_string().unwrap_or_default()).to_lowercase();
            if ["virtual", "hyper-v", "vpn", "tap-", "wintun", "wireguard"].iter().any(|w| about.contains(w)) { continue; }
            let (mut way, mut g) = (false, i.FirstGatewayAddress);
            while let Some(w) = g.as_ref() { way |= v4(&w.Address).is_some_and(|a| !a.is_unspecified()); g = w.Next; }
            let mut u = i.FirstUnicastAddress;
            while let Some(w) = u.as_ref() { if way && let Some(a) = v4(&w.Address).filter(|a| !a.is_link_local()) { found.push((i.IfType != 71, a)); } u = w.Next; }
        } }
        return found.iter().min_by_key(|f| f.0).map(|f| f.1);
    }
    None
}

/// Whether phones get past Windows' firewall to this program. Reads the rules only; changing them is up to you. Nothing: not decided yet.
pub fn let_in() -> Option<bool> {
    use windows::core::Interface;
    use windows::Win32::NetworkManagement::WindowsFirewall::*;
    use windows::Win32::System::Com::{CoCreateInstance, IDispatch, CLSCTX_INPROC_SERVER};
    use windows::Win32::System::Ole::IEnumVARIANT;
    use windows::Win32::System::Variant::{VariantClear, VARIANT, VT_DISPATCH};
    let me = std::env::current_exe().ok()?.display().to_string().to_lowercase();
    // can't tell: don't send you looking
    crate::com::with(|| (|| -> windows::core::Result<Option<bool>> { unsafe {
        let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
        let here = policy.CurrentProfileTypes()?;
        let each: IEnumVARIANT = policy.Rules()?._NewEnum()?.cast()?;
        let mut answer = None;
        loop {
            let (mut v, mut n) = ([VARIANT::default()], 0);
            if each.Next(&mut v, &mut n).is_err() || n == 0 { return Ok(answer); }
            let rule = if v[0].Anonymous.Anonymous.vt == VT_DISPATCH { (*v[0].Anonymous.Anonymous.Anonymous.pdispVal).as_ref().and_then(|d: &IDispatch| d.cast::<INetFwRule>().ok()) } else { None };
            let _ = VariantClear(&mut v[0]);
            let Some(r) = rule else { continue };
            let app = r.ApplicationName().map(|n| n.to_string()).unwrap_or_default();
            if app.is_empty() || crate::controls::expand(&app).to_lowercase() != me { continue; }
            if r.Direction()? != NET_FW_RULE_DIR_IN || !r.Enabled()?.as_bool() || r.Profiles()? & here == 0 { continue; }
            if r.Action()? == NET_FW_ACTION_BLOCK { return Ok(Some(false)); } // a block wins over any allow
            answer = Some(true);
        }
    } })().unwrap_or(Some(true))).unwrap_or(Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// Does what the page on the phone does.
    struct Caller { at: String, path: String, keys: Vec<u8>, device: String }
    impl Caller {
        fn new(address: &str) -> Self {
            let (a, k) = address.split_once('#').unwrap();
            let rest = a.strip_prefix("http://").unwrap();
            let i = rest.find('/').unwrap();
            let code = |c: u8| b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".iter().position(|x| *x == c).unwrap() as u32;
            let secret: Vec<u8> = k.as_bytes().chunks(4).flat_map(|c| { let v = (0..4).fold(0, |v, i| v << 6 | c.get(i).map_or(0, |c| code(*c))); (0..c.len() - 1).map(move |i| (v >> (16 - 8 * i)) as u8).collect::<Vec<_>>() }).collect();
            let both: [u8; 32] = std::array::from_fn(|i| secret[i % 16]);
            Self { at: rest[..i].into(), path: rest[i..].into(), keys: Key::new(&both).unwrap().close(&[0; 12], &[], &[0; 96]).unwrap(), device: String::new() }
        }
        fn key(&self, i: usize) -> Key { Key::new(self.keys[32 * i..][..32].try_into().unwrap()).unwrap() }
        fn http(&self, verb: &str, path: &str, body: &[u8]) -> (u32, Vec<u8>) {
            let mut s = TcpStream::connect(&self.at).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            s.write_all(format!("{verb} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\ncontent-length: {}\r\n\r\n", body.len()).as_bytes()).unwrap();
            s.write_all(body).unwrap();
            s.shutdown(Shutdown::Write).unwrap();
            let mut all = vec![];
            let _ = s.read_to_end(&mut all);
            let i = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            (std::str::from_utf8(&all[9..12]).unwrap().parse().unwrap(), all[i + 4..].to_vec())
        }
        fn ask(&self, m: &str) -> String {
            let n: [u8; 12] = random();
            let mut b = n.to_vec();
            b.extend(self.key(0).close(&n, &[1], m.replace("$", &quote(&self.device)).as_bytes()).unwrap());
            let (code, r) = self.http("POST", &format!("{}/m", self.path), &b);
            assert_eq!(code, 200);
            String::from_utf8(self.key(0).open(r[..12].try_into().unwrap(), &[2], &r[12..]).unwrap()).unwrap()
        }
        fn id(&self, m: &str) -> u32 { let r = self.ask(m); json::at(r.as_bytes(), &["id"]).and_then(json::number).unwrap_or_else(|| panic!("{r}")) as u32 }
        fn up(&self, id: u32, n: u32, last: bool, plain: &[u8]) -> u32 { self.http("POST", &format!("{}/u/{id}/{n}", self.path), &self.key(2).close(&nonce(id, n), &[last as u8], plain).unwrap()).0 }
    }

    #[test]
    fn files_go_both_ways_and_nothing_else_does() {
        let d = std::env::temp_dir().join(format!("skerry-phone-{}", std::process::id()));
        let here = d.join("downloads");
        std::fs::create_dir_all(&here).unwrap();
        let big: Vec<u8> = (0..700_000u32).map(|i| (i * 7 + i / 251) as u8).collect();
        let (a, e) = (d.join("Harbour \"plan\".bin".replace('"', "'")), d.join("Empty.txt"));
        std::fs::write(&a, &big).unwrap();
        std::fs::write(&e, "").unwrap();
        let woken = Arc::new(AtomicUsize::new(0));
        let w = woken.clone();
        let p = Phone::start(Ipv4Addr::LOCALHOST, Some(here.clone()), move || { w.fetch_add(1, Relaxed); }).unwrap();
        p.offer(vec![a.display().to_string(), e.display().to_string(), d.join("no such file").display().to_string()]);
        let mut c = Caller::new(&p.address);

        // the page, with a policy of its own; and a wrong path
        let (code, page) = c.http("GET", &c.path, &[]);
        let page = String::from_utf8(page).unwrap();
        assert!(code == 200 && page.contains("nonce=") && !page.contains("%NONCE%") && !page.contains(p.address.split_once('#').unwrap().1));
        assert_eq!([c.http("GET", "/", &[]).0, c.http("GET", "/AAAAAAAAAAAA", &[]).0, c.http("POST", &format!("{}/m", c.path), &[1; 40]).0, c.http("GET", &format!("{}/d/1", c.path), &[]).0], [404, 404, 400, 404]);
        assert!(c.ask("{\"op\":\"list\",\"d\":\"\"}").contains("used"));

        // the first one that says hello is the only one
        assert!(p.told().phone.is_none());
        let hi = c.ask("{\"op\":\"hi\",\"name\":\"iPhone\"}");
        c.device = json::at(hi.as_bytes(), &["d"]).and_then(json::text).unwrap();
        assert!(c.ask("{\"op\":\"hi\",\"name\":\"Android\"}").contains("used") && c.ask("{\"op\":\"list\",\"d\":\"x\"}").contains("used"));
        assert!(p.told().phone == Some("iPhone") && woken.load(Relaxed) > 0 && !p.expired());

        let list = c.ask("{\"op\":\"list\",\"d\":$}");
        let files = json::items(json::at(list.as_bytes(), &["files"]).unwrap()).len();
        assert!(files == 2 && list.contains("\"size\":700000") && !list.contains("downloads"), "{list}");

        // to the phone, in pieces
        for (i, want) in [(1, &big[..]), (2, &[][..])] {
            let id = c.id(&format!("{{\"op\":\"get\",\"d\":$,\"i\":{i}}}"));
            let (code, got) = c.http("GET", &format!("{}/d/{id}", c.path), &[]);
            let n = got.chunks(PIECE + TAG).count();
            let plain: Vec<u8> = got.chunks(PIECE + TAG).enumerate().flat_map(|(k, b)| c.key(1).open(&nonce(id, k as u32), &[(k + 1 == n) as u8], b).unwrap()).collect();
            assert!(code == 200 && plain == want);
            assert_eq!(c.http("GET", &format!("{}/d/{id}", c.path), &[]).0, 404); // only once
        }
        assert!(c.ask("{\"op\":\"get\",\"d\":$,\"i\":9}").contains("gone") && c.ask("{\"op\":\"get\",\"d\":$,\"i\":0}").contains("gone"));
        p.offer(vec![e.display().to_string()]);
        assert!(c.ask("{\"op\":\"get\",\"d\":$,\"i\":1}").contains("gone"));

        // and back: pieces twice, out of turn, and with the wrong mark
        std::fs::write(here.join("Boat.jpg"), "mine").unwrap();
        let id = c.id(&format!("{{\"op\":\"up\",\"d\":$,\"name\":\"../../Boat.jpg\",\"size\":{}}}", big.len()));
        assert_eq!([c.up(id, 1, false, &big[PIECE..2 * PIECE]), c.up(id, 0, true, &big[..PIECE]), c.up(id, 0, false, &big[..PIECE]), c.up(id, 0, false, &big[..PIECE]), c.up(id, 1, false, &big[PIECE..2 * PIECE]), c.up(id, 2, true, &big[2 * PIECE..]), c.up(id, 2, true, &big[2 * PIECE..])], [400, 400, 200, 200, 200, 200, 200]);
        assert_eq!((std::fs::read(here.join("Boat (2).jpg")).unwrap() == big, std::fs::read(here.join("Boat.jpg")).unwrap()), (true, b"mine".to_vec()));
        assert!(std::fs::read_to_string(here.join("Boat (2).jpg:Zone.Identifier")).unwrap().contains("ZoneId=3"));
        let t = p.told();
        assert!(t.sent.as_deref() == Some("Empty.txt") && t.arrived.len() == 1 && t.now.is_none() && p.told().arrived.is_empty());
        let id = c.id("{\"op\":\"up\",\"d\":$,\"name\":\"Nothing.txt\",\"size\":0}");
        assert!(c.up(id, 0, true, &[]) == 200 && here.join("Nothing.txt").exists());

        // no more than four at a time; what was stopped leaves nothing
        let ids: Vec<u32> = (0..4).map(|i| c.id(&format!("{{\"op\":\"up\",\"d\":$,\"name\":\"n{i}\",\"size\":9000000}}"))).collect();
        assert!(c.ask("{\"op\":\"up\",\"d\":$,\"name\":\"n\",\"size\":5}").contains("busy") && c.ask("{\"op\":\"up\",\"d\":$,\"name\":\"n\",\"size\":-5}").contains("folder") && c.ask("{\"op\":\"what\",\"d\":$}").contains("unknown"));
        c.ask(&format!("{{\"op\":\"cancel\",\"d\":$,\"id\":{}}}", ids[0]));
        assert_eq!(c.up(ids[0], 0, false, &big[..PIECE]), 404);
        assert!(c.ask("{\"op\":\"up\",\"d\":$,\"name\":\"n\",\"size\":90000000000000}").contains("full"));
        let at = c.at.clone();
        drop(p);
        let mut left: Vec<_> = std::fs::read_dir(&here).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["Boat (2).jpg", "Boat.jpg", "Nothing.txt"]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(TcpStream::connect_timeout(&at.parse().unwrap(), Duration::from_millis(600)).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_name_is_only_a_name() {
        for (n, want) in [("../../x.txt", "x.txt"), (r"C:\Windows\a.dll", "a.dll"), ("", "file"), ("..", "file"), ("con.txt", "file con.txt"), ("COM7", "file COM7"), ("common.txt", "common.txt"), ("a:b.txt", "ab.txt"), ("gpj\u{202E}.exe", "gpj.exe"), (" a . ", "a"), ("بحر.jpg", "بحر.jpg"), (".hidden", "hidden"), ("a.txt:evil", "a.txtevil")] { assert_eq!(safe_name(n), want, "{n}"); }
        assert!(safe_name(&("x".repeat(400) + ".jpg")).len() == 124 && !safe_name(&("a.".to_string() + &"y".repeat(50))).is_empty());
    }

    /// Only looks.
    #[test]
    fn this_pc_can_be_asked() { println!("an address: {}, let in: {:?}", local_address().is_some(), let_in()); }
}
