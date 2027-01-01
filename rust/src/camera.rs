//! The mirror: your camera, only while the widget shows it. No picture is kept or sent anywhere.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A picture, already mirrored and cut to the widget's size.
#[derive(Clone)]
pub struct Frame { pub px: Arc<Vec<u8>>, pub w: u32, pub h: u32 }
#[derive(Clone)]
pub enum Sight { Starting, Live(Frame), /** It only repeats one still picture: covered, off, or a virtual camera with nothing in it. */ Still, Failed(&'static str) }

struct Shared { sight: Mutex<Sight>, stop: AtomicBool, /** The island has not looked at the last one yet. */ waits: AtomicBool, size: AtomicU64 }
pub struct Camera(Arc<Shared>);

impl Camera {
    pub fn start(pretend: Option<Option<PathBuf>>, size: (u32, u32), told: impl Fn() + Send + Sync + 'static) -> Self {
        let s = Arc::new(Shared { sight: Mutex::new(Sight::Starting), stop: false.into(), waits: false.into(), size: 0.into() });
        let c = Self(s.clone());
        c.resize(size);
        std::thread::spawn(move || {
            let say = |v: Sight| { *s.sight.lock().unwrap() = v; if !s.waits.swap(true, Relaxed) { told(); } };
            let what = match pretend { Some(d) => { made_up(d, &s, &say); Ok(()) } None => real::watch(&s, &say) };
            if let Err(e) = what { say(Sight::Failed(e)); }
        });
        c
    }
    pub fn resize(&self, (w, h): (u32, u32)) { self.0.size.store((w as u64) << 32 | h as u64, Relaxed); }
    pub fn take(&self) -> Sight { self.0.waits.store(false, Relaxed); self.0.sight.lock().unwrap().clone() }
}
impl Drop for Camera { fn drop(&mut self) { self.0.stop.store(true, Relaxed); } }

impl Shared { fn size(&self) -> (u32, u32) { let n = self.size.load(Relaxed); ((n >> 32) as u32, n as u32) } }

/// For tests: a pattern that moves. camera.txt can say "still" or "none".
fn made_up(folder: Option<PathBuf>, s: &Shared, say: &dyn Fn(Sight)) {
    let how = folder.and_then(|d| std::fs::read_to_string(d.join("camera.txt")).ok()).unwrap_or_default();
    std::thread::sleep(Duration::from_millis(150));
    if how.trim() == "none" { return say(Sight::Failed("No camera found")); }
    let (mut still, mut t, (w, h)) = (Same::default(), 0u32, (320u32, 180u32));
    while !s.stop.load(Relaxed) {
        let px: Vec<u8> = (0..w * h).flat_map(|i| { let (x, y) = (i % w, i / w); [(x * 200 / w) as u8, (y * 200 / h) as u8, (x + t) as u8, 255] }).collect();
        if how.trim() != "still" { t += 3; }
        if still.seen(&px) { say(Sight::Still); } else if !s.waits.load(Relaxed) { say(Sight::Live(fit(&px, w, h, s.size()))); }
        std::thread::sleep(Duration::from_millis(33));
    }
}

/// A real sensor always has some noise, so the same picture for two seconds means that there is no live view.
#[derive(Default)]
struct Same { hash: i64, times: u32, since: Option<Instant> }
impl Same {
    fn seen(&mut self, px: &[u8]) -> bool {
        let h = px.iter().step_by(997).fold(17i64, |h, b| h.wrapping_mul(31).wrapping_add(*b as i64));
        if h != self.hash || self.times == 0 { (self.hash, self.times, self.since) = (h, 1, Some(Instant::now())); return false; }
        self.times += 1;
        self.times > 10 && self.since.is_some_and(|s| s.elapsed().as_secs() >= 2)
    }
}

/// Fills the size, cuts what is too much on both sides, and turns left and right around, as a mirror does.
fn fit(px: &[u8], w: u32, h: u32, (tw, th): (u32, u32)) -> Frame {
    let (tw, th) = (tw.max(1), th.max(1));
    let k = (w as f64 / tw as f64).min(h as f64 / th as f64);
    let (x0, y0) = ((w as f64 - tw as f64 * k) / 2.0, (h as f64 - th as f64 * k) / 2.0);
    let span = |i: u32, from: f64, most: u32| { let a = (from + i as f64 * k) as u32; let z = (from + (i + 1) as f64 * k) as u32; (a.min(most - 1), z.clamp(a + 1, most.max(a + 1)).min(most)) };
    let across: Vec<_> = (0..tw).rev().map(|x| span(x, x0, w)).collect();
    let mut out = Vec::with_capacity((tw * th * 4) as usize);
    for y in 0..th {
        let (a, z) = span(y, y0, h);
        for &(l, r) in &across {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for yy in a..z { for p in px[((yy * w + l) * 4) as usize..((yy * w + r) * 4) as usize].chunks_exact(4) { for i in 0..3 { sum[i] += p[i] as u32; } n += 1; } }
            let n = n.max(1);
            out.extend_from_slice(&[(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255]);
        }
    }
    Frame { px: Arc::new(out), w: tw, h: th }
}

mod real {
    use super::*;
    use std::sync::mpsc::channel;
    use windows::core::{Interface, Result};
    use windows::Devices::Enumeration::Panel;
    use windows::Foundation::TypedEventHandler;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Capture::Frames::*;
    use windows::Media::Capture::*;
    use windows::Storage::Streams::Buffer;
    use windows::Win32::Foundation::E_ACCESSDENIED;
    use windows::Win32::System::WinRT::IBufferByteAccess;

    /// The camera that faces you, then any other real one, then virtual ones, which Windows often lists first and which usually show nothing.
    fn rank(g: &MediaFrameSourceGroup) -> u8 {
        let id = g.Id().map(|s| s.to_string().to_uppercase()).unwrap_or_default();
        if id.contains(r"\ROOT#") || id.contains(r"\SWD#") { return 2; }
        let front = |i: MediaFrameSourceInfo| i.DeviceInformation().and_then(|d| d.EnclosureLocation()).and_then(|e| e.Panel()).is_ok_and(|p| p == Panel::Front);
        if g.SourceInfos().is_ok_and(|s| s.into_iter().any(front)) { 0 } else { 1 }
    }
    fn colour(g: &MediaFrameSourceGroup) -> bool { g.SourceInfos().is_ok_and(|s| s.into_iter().any(|i| i.SourceKind().is_ok_and(|k| k == MediaFrameSourceKind::Color))) }

    const BUSY: &str = "Camera is busy or unavailable";

    pub fn watch(s: &Shared, say: &dyn Fn(Sight)) -> std::result::Result<(), &'static str> {
        let done = crate::com::with(|| run(s, say)).ok_or(BUSY)?;
        done.unwrap_or_else(|e| Err(if e.code() == E_ACCESSDENIED { "Allow camera access for desktop apps in Windows Settings" } else { BUSY }))
    }

    fn run(s: &Shared, say: &dyn Fn(Sight)) -> Result<std::result::Result<(), &'static str>> {
        let mut all: Vec<_> = MediaFrameSourceGroup::FindAllAsync()?.join()?.into_iter().filter(colour).collect();
        all.sort_by_key(rank);
        let Some(group) = all.first() else { return Ok(Err("No camera found")) };
        if s.stop.load(Relaxed) { return Ok(Ok(())); }
        let how = MediaCaptureInitializationSettings::new()?;
        how.SetSourceGroup(group)?;
        how.SetSharingMode(MediaCaptureSharingMode::ExclusiveControl)?;
        how.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
        how.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
        let capture = MediaCapture::new()?;
        let seen = (|| {
            capture.InitializeWithSettingsAsync(&how)?.join()?;
            if s.stop.load(Relaxed) { return Ok(Ok(())); }
            let Some(source) = capture.FrameSources()?.into_iter().filter_map(|p| p.Value().ok()).find(|v| v.Info().and_then(|i| i.SourceKind()).is_ok_and(|k| k == MediaFrameSourceKind::Color)) else { return Ok(Err("No camera found")) };
            let reader = capture.CreateFrameReaderAsync(&source)?.join()?;
            let (tell, came) = channel();
            let token = reader.FrameArrived(&TypedEventHandler::new(move |_, _| { let _ = tell.send(()); Ok(()) }))?;
            let ok = reader.StartAsync()?.join()? == MediaFrameReaderStartStatus::Success;
            if ok { look(s, say, &reader, &came); }
            let _ = reader.RemoveFrameArrived(token);
            let _ = reader.StopAsync().and_then(|a| a.join());
            let _ = reader.Close();
            Ok(if ok { Ok(()) } else { Err(BUSY) })
        })();
        let _ = capture.Close(); // the light on the camera goes out here
        seen
    }

    fn look(s: &Shared, say: &dyn Fn(Sight), reader: &MediaFrameReader, came: &std::sync::mpsc::Receiver<()>) {
        let (mut same, mut room) = (Same::default(), None);
        while !s.stop.load(Relaxed) {
            if came.recv_timeout(Duration::from_millis(200)).is_err() { continue; }
            while came.try_recv().is_ok() {}
            if s.waits.load(Relaxed) { continue; }
            let _ = (|| -> Result<()> {
                let frame = reader.TryAcquireLatestFrame()?;
                let b = SoftwareBitmap::ConvertWithAlpha(&frame.VideoMediaFrame()?.SoftwareBitmap()?, BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?;
                let _ = frame.Close();
                let (w, h) = (b.PixelWidth()? as u32, b.PixelHeight()? as u32);
                let n = w * h * 4;
                if room.as_ref().is_none_or(|(m, _)| *m != n) { room = Some((n, Buffer::Create(n)?)); }
                let buffer = &room.as_ref().unwrap().1;
                b.CopyToBuffer(buffer)?;
                let _ = b.Close();
                let px = unsafe { std::slice::from_raw_parts(buffer.cast::<IBufferByteAccess>()?.Buffer()?, n as usize) };
                if same.seen(px) { say(Sight::Still); } else { say(Sight::Live(fit(px, w, h, s.size()))); }
                Ok(())
            })();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirror_turns_left_and_right() {
        let px: Vec<u8> = (0..4 * 2).flat_map(|i| [(i % 4 * 50) as u8, 0, 0, 255]).collect();
        let f = fit(&px, 4, 2, (2, 2));
        assert_eq!(f.px.chunks(4).map(|p| p[0]).collect::<Vec<_>>(), [100, 50, 100, 50]); // the middle, turned around
        let big = fit(&px, 4, 2, (8, 4));
        assert_eq!((big.px.len(), big.px[0], big.px[7 * 4]), (128, 150, 0));
    }

    #[test]
    fn it_stops_when_it_is_let_go() {
        let n = Arc::new(AtomicU64::new(0));
        let m = n.clone();
        let c = Camera::start(Some(None), (40, 30), move || { m.fetch_add(1, Relaxed); });
        std::thread::sleep(Duration::from_millis(400));
        assert!(matches!(c.take(), Sight::Live(f) if f.w == 40 && f.h == 30));
        assert_eq!(n.load(Relaxed), 1); // it waits until the island has looked
        drop(c);
        std::thread::sleep(Duration::from_millis(100));
        let after = n.load(Relaxed);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(n.load(Relaxed), after);
    }
}
