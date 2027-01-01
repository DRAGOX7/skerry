//! What plays, from Windows' own media controls. Runs on its own thread and wakes only when Windows reports a change.

use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::core::{Interface, Result};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::DataReader;

#[derive(Clone, Default)]
pub struct Song {
    pub there: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds, and when that was true. A length of 0 means the player does not say.
    pub position: f64,
    pub at: Option<Instant>,
    pub length: f64,
    /// The cover's file, as the player gave it.
    pub cover: Option<Arc<Vec<u8>>>,
    /// More than one app has something to play.
    pub others: bool,
}

impl Song {
    /// How far the song is now.
    pub fn now(&self) -> f64 {
        let on = if self.playing { self.at.map_or(0.0, |t| t.elapsed().as_secs_f64()) } else { 0.0 };
        if self.length > 0.0 { (self.position + on).clamp(0.0, self.length) } else { self.position + on }
    }

    /// What a button does to a song that no player stands behind.
    pub fn pretend(&mut self, order: Order) {
        self.position = self.now();
        self.at = Some(Instant::now());
        match order { Order::Toggle => self.playing = !self.playing, Order::Seek(to) => self.position = to, Order::Next | Order::Previous => self.position = 0.0, Order::Other => {} }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order { Toggle, Next, Previous, Seek(f64), /** The next app that has something to play. */ Other }

pub struct Media { pub song: Arc<Mutex<Song>>, tell: mpsc::Sender<News> }

impl Media {
    /// `only`: follow just the player whose id holds this text (for tests).
    pub fn start(only: Option<String>, changed: impl Fn() + Send + 'static) -> Self {
        let song: Arc<Mutex<Song>> = Arc::default();
        let to = song.clone();
        let (tell, news) = mpsc::channel();
        let own = tell.clone();
        let _ = std::thread::Builder::new().name("media".into()).stack_size(256 * 1024).spawn(move || { let _ = follow(only, &to, changed, own, news); });
        Self { song, tell }
    }

    pub fn order(&self, order: Order) { let _ = self.tell.send(News::Order(order)); }
}

enum News { Players, Playback, Time, Track, Order(Order) }

fn follow(only: Option<String>, song: &Mutex<Song>, changed: impl Fn(), tell: mpsc::Sender<News>, news: mpsc::Receiver<News>) -> Result<()> {
    unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
    // right after signing in, Windows may not be ready to answer yet
    let mut tries = 0;
    let manager = loop {
        match GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|r| r.join()) {
            Ok(m) => break m,
            Err(e) if tries >= 40 => return Err(e),
            Err(_) => { tries += 1; std::thread::sleep(Duration::from_secs(3)); }
        }
    };
    let t = tell.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(News::Players); Ok(()) }))?;
    let t = tell.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(News::Players); Ok(()) }))?;
    let _ = tell.send(News::Players);

    let mut now: Option<Followed> = None;
    let mut again: Option<Instant> = None;
    let mut chosen: Option<String> = None; // the app you switched to, until it goes away
    loop {
        let first = match again {
            None => news.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            Some(at) => news.recv_timeout(at.saturating_duration_since(Instant::now())),
        };
        let (mut players, mut track) = (false, false);
        match first {
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Err(_) => { track = true; again = None; }
            Ok(first) => for n in std::iter::once(first).chain(news.try_iter()) {
                match n { News::Players => (players, track) = (true, true), News::Track => track = true, News::Order(Order::Other) => { chosen = after(&players_now(&manager), now.as_ref().map(|f| id(&f.0))); (players, track) = (true, true); } News::Order(o) => if let Some(f) = &now { let _ = f.obey(o); }, _ => {} }
            }
        }
        if players {
            let next = pick(&manager, only.as_deref(), &mut chosen, now.as_ref().map(|f| &f.0));
            if next.as_ref().map(|s| s.as_raw()) != now.as_ref().map(|f| f.0.as_raw()) { now = next.and_then(|s| Followed::new(s, &tell).ok()); }
        }
        let old = song.lock().unwrap().clone();
        let mut fresh = now.as_ref().map_or_else(Song::default, |f| f.look(&old, track));
        if players { fresh.others = players_now(&manager).len() > 1; }
        if fresh.title != old.title && fresh.there { again = Some(Instant::now() + Duration::from_millis(1200)); } // players often still show the last cover right after a skip
        *song.lock().unwrap() = fresh;
        changed();
    }
}

type Session = GlobalSystemMediaTransportControlsSession;

/// A player that tells us what changes, until it is dropped.
struct Followed(Session, [i64; 3]);

impl Followed {
    fn new(s: Session, tell: &mpsc::Sender<News>) -> Result<Self> {
        let (t, u, v) = (tell.clone(), tell.clone(), tell.clone());
        let a = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(News::Playback); Ok(()) }))?;
        let b = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = u.send(News::Track); Ok(()) }))?;
        let c = s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = v.send(News::Time); Ok(()) }))?;
        Ok(Self(s, [a, b, c]))
    }

    fn obey(&self, order: Order) -> Result<()> {
        // not waited for: the player answers by reporting its new state
        match order {
            Order::Toggle => self.0.TryTogglePlayPauseAsync()?, Order::Next => self.0.TrySkipNextAsync()?, Order::Previous => self.0.TrySkipPreviousAsync()?,
            Order::Other => return Ok(()),
            Order::Seek(to) => self.0.TryChangePlaybackPositionAsync((to * 1e7) as i64)?,
        };
        Ok(())
    }

    fn look(&self, old: &Song, track: bool) -> Song {
        let mut n = old.clone();
        n.playing = self.0.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
        let _ = self.time(&mut n);
        if track {
            let p = self.0.TryGetMediaPropertiesAsync().and_then(|p| p.join());
            let text = |t: Result<windows::core::HSTRING>| t.map(|t| t.to_string()).unwrap_or_default();
            if let Ok(p) = p {
                (n.title, n.artist, n.album) = (text(p.Title()), text(p.Artist()), text(p.AlbumTitle()));
                let file = cover(&p).ok();
                if file.as_ref() != old.cover.as_deref() { n.cover = file.map(Arc::new); }
            }
        }
        n.there = !n.title.is_empty() || n.playing;
        n
    }

    fn time(&self, n: &mut Song) -> Result<()> {
        let t = self.0.GetTimelineProperties()?;
        let secs = |t: windows::Foundation::TimeSpan| t.Duration as f64 / 1e7;
        let end = secs(t.EndTime()?);
        n.length = (if end > 0.0 { end } else { secs(t.MaxSeekTime()?) } - secs(t.StartTime()?)).max(0.0);
        // Windows counts from 1601, Rust from 1970
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) + 11_644_473_600.0;
        let age = now - t.LastUpdatedTime()?.UniversalTime as f64 / 1e7;
        n.position = secs(t.Position()?) + if n.playing && (0.0..43_200.0).contains(&age) { age } else { 0.0 };
        n.at = Some(Instant::now());
        Ok(())
    }
}

impl Drop for Followed {
    fn drop(&mut self) { let _ = self.0.RemovePlaybackInfoChanged(self.1[0]); let _ = self.0.RemoveMediaPropertiesChanged(self.1[1]); let _ = self.0.RemoveTimelinePropertiesChanged(self.1[2]); }
}

fn id(s: &Session) -> String { s.SourceAppUserModelId().map(|i| i.to_string()).unwrap_or_default() }
fn plays(s: &Session) -> bool { s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing) }

/// The apps that have something to play right now.
fn players_now(manager: &GlobalSystemMediaTransportControlsSessionManager) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for s in manager.GetSessions().into_iter().flatten() { let i = id(&s); if !all.contains(&i) { all.push(i); } }
    all
}

/// The one after this one, and after the last the first.
fn after(all: &[String], now: Option<String>) -> Option<String> {
    if all.len() < 2 { return None; }
    Some(all[all.iter().position(|a| Some(a) == now.as_ref()).map_or(0, |i| (i + 1) % all.len())].clone())
}

/// The app you chose, or one that is playing, or the one from before, or the one that Windows calls current.
fn pick(manager: &GlobalSystemMediaTransportControlsSessionManager, only: Option<&str>, chosen: &mut Option<String>, now: Option<&Session>) -> Option<Session> {
    let all: Vec<Session> = manager.GetSessions().ok()?.into_iter().collect();
    if let Some(only) = only { return all.into_iter().find(|s| id(s).contains(only)); }
    if let Some(c) = chosen { if let Some(s) = all.iter().find(|s| id(s) == *c) { return Some(s.clone()); } *chosen = None; }
    let old = now.map(id);
    let same = || all.iter().find(|s| Some(id(s)) == old);
    // two that play at once: stay with the one from before
    same().filter(|s| plays(s)).or_else(|| all.iter().find(|s| plays(s))).or_else(same).cloned().or_else(|| manager.GetCurrentSession().ok()).or_else(|| all.first().cloned())
}

fn cover(p: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Result<Vec<u8>> {
    let stream = p.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = stream.Size()?.min(8 << 20) as u32;
    let reader = DataReader::CreateDataReader(&stream)?;
    let got = reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0; got as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_app_comes_after_this_one() {
        let all: Vec<String> = ["a", "b", "c"].map(String::from).into();
        assert_eq!(after(&all, Some("a".into())).as_deref(), Some("b"));
        assert_eq!(after(&all, Some("c".into())).as_deref(), Some("a"));
        assert_eq!(after(&all, Some("gone".into())).as_deref(), Some("a"));
        assert_eq!(after(&all[..1], Some("a".into())), None);
    }

    #[test]
    fn a_pretend_song_obeys() {
        let mut s = Song { playing: true, length: 200.0, position: 199.99, at: Some(Instant::now()), ..Default::default() };
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(s.now(), 200.0);
        s.pretend(Order::Seek(50.0));
        assert!((s.now() - 50.0).abs() < 0.1);
        s.pretend(Order::Toggle);
        let at = s.now();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(s.now(), at);
    }
}
