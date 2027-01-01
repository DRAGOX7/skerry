//! Where coding agents report: http://127.0.0.1:47823/agent/{name}, and scripts: /job. Only programs on this PC reach it. Each gets an empty answer at
//! once, so that no agent ever waits; only a question to you keeps the line open until you answer, or for so long.

use crate::json;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// After this long without a click the island lets go, and the agent asks by itself.
pub const PATIENCE: Duration = Duration::from_secs(50);
/// A question stays longer while you are busy with it, but never longer than this.
const LONGEST: Duration = Duration::from_secs(170);
const HEAD: usize = 64 << 10;
/// What a tool gets can hold whole files.
const BODY: usize = 32 << 20;
/// So many at a time. More than that is no agent.
const MANY: usize = 48;

pub enum Said { Event { agent: String, body: Vec<u8> }, Ask { agent: String, body: Vec<u8>, question: bool, line: Line }, /** Nobody waits for this answer any more. */ Gone(u32), /** A script tells how far it is. */ Job(Vec<u8>) }

enum Word { Answer(String), Release }

/// An agent that waits for your answer. When this goes, it is let go.
pub struct Line { pub key: u32, back: Sender<Word>, until: Arc<Mutex<Instant>> }
impl Line {
    pub fn answer(&self, json: String) { let _ = self.back.send(Word::Answer(json)); }
    pub fn release(&self) { let _ = self.back.send(Word::Release); }
    /// You are busy with it.
    pub fn stay(&self) { *self.until.lock().unwrap() = Instant::now() + PATIENCE; }
    #[cfg(test)]
    pub fn none(key: u32) -> Self { Self { key, back: channel().0, until: Arc::new(Mutex::new(Instant::now())) } }
}
impl Drop for Line { fn drop(&mut self) { self.release(); } }

pub struct Listener { said: Receiver<Said> }

impl Listener {
    /// Nothing: another program has the port.
    pub fn start(port: u16, wake: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        let l = TcpListener::bind(("127.0.0.1", port)).ok()?;
        let (tell, said) = channel();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        std::thread::Builder::new().stack_size(128 << 10).spawn(move || {
            static NOW: AtomicUsize = AtomicUsize::new(0);
            for s in l.incoming() {
                let Ok(s) = s else { std::thread::sleep(Duration::from_millis(50)); continue };
                if NOW.fetch_add(1, Relaxed) >= MANY { NOW.fetch_sub(1, Relaxed); continue; }
                let (tell, wake) = (tell.clone(), wake.clone());
                let ok = std::thread::Builder::new().stack_size(256 << 10).spawn(move || { serve(s, &|w| { let _ = tell.send(w); wake(); }); NOW.fetch_sub(1, Relaxed); });
                if ok.is_err() { NOW.fetch_sub(1, Relaxed); }
            }
        }).ok()?;
        Some(Self { said })
    }
    pub fn next(&self) -> Option<Said> { self.said.try_recv().ok() }
}

fn find(b: &[u8], what: &[u8]) -> Option<usize> { b.windows(what.len()).position(|w| w == what) }
fn starts(s: &str, with: &str) -> bool { s.get(..with.len()).is_some_and(|a| a.eq_ignore_ascii_case(with)) }

/// The path and what was sent. Nothing: not a request for the island.
fn request(s: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let ends = Instant::now() + Duration::from_secs(2);
    let mut b = vec![];
    let mut part = vec![0u8; 16 << 10];
    let mut more = |b: &mut Vec<u8>| -> Option<usize> {
        s.set_read_timeout(Some(ends.saturating_duration_since(Instant::now()).max(Duration::from_millis(1)))).ok()?;
        let n = s.read(&mut part).ok()?;
        b.extend_from_slice(&part[..n]);
        Some(n)
    };
    let head = loop { if let Some(i) = find(&b, b"\r\n\r\n") { break i; } if b.len() > HEAD || more(&mut b)? == 0 { return None; } };
    let text = String::from_utf8_lossy(&b[..head]).into_owned();
    let mut lines = text.split("\r\n");
    let path = lines.next()?.split(' ').nth(1)?.to_string();
    let mut long = 0;
    for l in lines {
        // agents are programs. A browser says where it comes from, so this is a web page poking at the port
        if starts(l, "Origin:") { return None; }
        if starts(l, "Content-Length:") { long = l[15..].trim().parse().ok().filter(|n| *n <= BODY)?; }
    }
    b.drain(..head + 4);
    while b.len() < long { if Instant::now() > ends || more(&mut b)? == 0 { break; } }
    b.truncate(long);
    Some((path, b))
}

fn reply(s: &mut TcpStream, json: &str) {
    let _ = s.write_all(format!("HTTP/1.1 200 OK\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n{json}", if json.is_empty() { "" } else { "Content-Type: application/json\r\n" }, json.len()).as_bytes());
    let _ = s.shutdown(std::net::Shutdown::Write);
}

const QUESTIONS: &str = "/questions";

/// The name in the path, as it was before it went into an address.
fn name(path: &str) -> String {
    let p = &path[..path.len() - if path.len() >= QUESTIONS.len() && path.is_char_boundary(path.len() - QUESTIONS.len()) && path[path.len() - QUESTIONS.len()..].eq_ignore_ascii_case(QUESTIONS) { QUESTIONS.len() } else { 0 }];
    let p = p.get(7..).unwrap_or("agent").split('?').next().unwrap().trim_matches('/');
    let (mut out, b, mut i) = (vec![], p.as_bytes(), 0);
    while i < b.len() {
        if let (b'%', Some(v)) = (b[i], p.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) { out.push(v); i += 3; } else { out.push(b[i]); i += 1; }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn serve(mut s: TcpStream, tell: &dyn Fn(Said)) {
    let Some((path, body)) = request(&mut s) else { return reply(&mut s, "") };
    if starts(&path, "/job") && !body.is_empty() { reply(&mut s, ""); return tell(Said::Job(body)); }
    if !starts(&path, "/agent") || body.is_empty() { return reply(&mut s, ""); }
    let agent = name(&path);
    if json::at(&body, &["hook_event_name"]).and_then(json::text).as_deref() != Some("PermissionRequest") {
        reply(&mut s, "");
        return tell(Said::Event { agent, body });
    }
    static KEYS: AtomicU32 = AtomicU32::new(1);
    let key = KEYS.fetch_add(1, Relaxed);
    let (back, words) = channel();
    let until = Arc::new(Mutex::new(Instant::now() + PATIENCE));
    // answered in the agent's own window first: it hangs up, which ends the reading
    if let Ok(mut other) = s.try_clone() {
        let back = back.clone();
        let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let _ = other.set_read_timeout(Some(LONGEST)); let mut b = [0; 256]; while other.read(&mut b).is_ok_and(|n| n > 0) {} let _ = back.send(Word::Release); });
    }
    let question = path.to_ascii_lowercase().ends_with(QUESTIONS);
    tell(Said::Ask { agent, body, question, line: Line { key, back, until: until.clone() } });
    let limit = Instant::now() + LONGEST;
    let answer = loop {
        let left = (*until.lock().unwrap()).min(limit).saturating_duration_since(Instant::now());
        if left.is_zero() { break String::new(); }
        match words.recv_timeout(left) { Ok(Word::Answer(j)) => break j, Ok(Word::Release) | Err(RecvTimeoutError::Disconnected) => break String::new(), Err(RecvTimeoutError::Timeout) => {} }
    };
    tell(Said::Gone(key));
    reply(&mut s, &answer);
    let _ = s.shutdown(std::net::Shutdown::Both); // ends the reading, too
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(port: u16, path: &str, more: &str, body: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(format!("POST {path} HTTP/1.1\r\nHost: x\r\n{more}Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
        let mut t = String::new();
        let _ = s.read_to_string(&mut t);
        t
    }

    #[test]
    fn agents_are_heard_and_answered() {
        let (tx, woke) = channel();
        let l = Listener::start(0, || {}).is_some();
        assert!(l);
        let port = { let t = TcpListener::bind("127.0.0.1:0").unwrap(); t.local_addr().unwrap().port() };
        let l = Listener::start(port, move || { let _ = tx.send(()); }).unwrap();
        assert!(Listener::start(port, || {}).is_none());
        let next = || { woke.recv_timeout(Duration::from_secs(3)).unwrap(); l.next().unwrap() };

        assert!(ask(port, "/agent/my%20tool", "", r#"{"state":"working"}"#).ends_with("Content-Length: 0\r\nConnection: close\r\n\r\n"));
        assert!(matches!(next(), Said::Event { agent, body } if agent == "my tool" && body == br#"{"state":"working"}"#));
        ask(port, "/agent/x", "Origin: https://a.b\r\n", "{}");
        ask(port, "/other", "", "{}");
        ask(port, "/agent/x", "", "");
        let big = format!(r#"{{"state":"{}"}}"#, "x".repeat(3 << 20));
        ask(port, "/agent/claude", "", &big);
        assert!(matches!(next(), Said::Event { body, .. } if body.len() == big.len()));

        let asks = r#"{"hook_event_name":"PermissionRequest"}"#;
        let t = std::thread::spawn(move || ask(port, "/agent/claude/questions", "", asks));
        let Said::Ask { agent, question: true, line, .. } = next() else { panic!() };
        assert_eq!(agent, "claude");
        line.answer("{\"a\":\"é\"}".into());
        assert!(matches!(next(), Said::Gone(k) if k == line.key));
        assert!(t.join().unwrap().ends_with("Content-Type: application/json\r\nContent-Length: 10\r\nConnection: close\r\n\r\n{\"a\":\"é\"}"));

        // let go, and hung up
        let t = std::thread::spawn(move || ask(port, "/agent/claude", "", asks));
        let Said::Ask { question: false, line, .. } = next() else { panic!() };
        drop(line);
        assert!(matches!(next(), Said::Gone(_)));
        assert!(t.join().unwrap().contains("Content-Length: 0"));
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(format!("POST /agent/claude HTTP/1.1\r\nContent-Length: {}\r\n\r\n{asks}", asks.len()).as_bytes()).unwrap();
        let Said::Ask { line, .. } = next() else { panic!() };
        drop(s);
        assert!(matches!(next(), Said::Gone(k) if k == line.key));
    }
}
