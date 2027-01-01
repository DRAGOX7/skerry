//! What the PC plays, turned into five levels for the bars and 24 finer ones for the spectrum under the cover (AudioService.cs). Nothing is kept: only the last 1024 samples exist.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use windows::core::Result;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

const SIZE: usize = 1024;
pub const FINE: usize = 24;
/// Five for the bars, then the finer ones.
pub type Levels = [f32; 5 + FINE];
const EDGES: [f64; 6] = [45.0, 160.0, 450.0, 1300.0, 3800.0, 11000.0];

pub struct Analyser { ring: [f32; SIZE], at: usize, window: [f64; SIZE] }

impl Analyser {
    pub fn new() -> Self {
        let window = std::array::from_fn(|i| 0.5 * (1.0 - (std::f64::consts::TAU * i as f64 / (SIZE - 1) as f64).cos()));
        Self { ring: [0.0; SIZE], at: 0, window }
    }

    pub fn push(&mut self, sample: f32) {
        self.ring[self.at] = sample;
        self.at = (self.at + 1) % SIZE;
    }

    pub fn levels(&self, rate: f64) -> Levels {
        let mut re: [f64; SIZE] = std::array::from_fn(|i| self.ring[(self.at + i) % SIZE] as f64 * self.window[i]);
        let mut im = [0.0; SIZE];
        fft(&mut re, &mut im);
        let bin = rate / SIZE as f64;
        // higher bands carry less energy in music: a lift keeps all of them lively
        let level = |lo: usize, hi: usize, lift: f64| {
            let peak = (lo..hi).map(|k| re[k].hypot(im[k]) / (SIZE as f64 / 4.0)).fold(0.0, f64::max);
            ((20.0 * (peak + 1e-9).log10() + lift + 52.0) / 46.0).clamp(0.0, 1.0) as f32
        };
        std::array::from_fn(|b| {
            if b < 5 {
                let lo = ((EDGES[b] / bin) as usize).max(1);
                return level(lo, ((EDGES[b + 1] / bin) as usize).max(lo + 1).min(SIZE / 2 - 1), b as f64 * 4.5);
            }
            // spaced as the ear hears: 60 Hz to 14 kHz
            let b = (b - 5) as f64;
            let edge = |b: f64| 60.0 * (14000.0f64 / 60.0).powf(b / FINE as f64) / bin;
            let lo = (edge(b) as usize).max(1);
            level(lo, (edge(b + 1.0).ceil() as usize).max(lo + 1).min(SIZE / 2 - 1), 20.0 * b / (FINE - 1) as f64)
        })
    }
}

fn fft(re: &mut [f64; SIZE], im: &mut [f64; SIZE]) {
    let mut j = 0;
    for i in 1..SIZE {
        let mut bit = SIZE >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j ^= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2;
    while len <= SIZE {
        let (wi, wr) = (-std::f64::consts::TAU / len as f64).sin_cos();
        for i in (0..SIZE).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for a in i..i + len / 2 {
                let b = a + len / 2;
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr; im[b] = im[a] - ti;
                re[a] += tr; im[a] += ti;
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

type Shared = [AtomicU32; 5 + FINE];

/// Listens on a thread of its own for as long as it lives.
pub struct Sound { levels: Arc<Shared>, stop: Arc<AtomicBool> }

impl Sound {
    /// `pretend`: a made-up tune is analysed in place of the real sound (for tests).
    pub fn start(pretend: bool) -> Self {
        let levels: Arc<Shared> = Arc::new(std::array::from_fn(|_| AtomicU32::new(0)));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, s) = (levels.clone(), stop.clone());
        let _ = std::thread::Builder::new().name("sound".into()).stack_size(256 * 1024).spawn(move || {
            while !s.load(Relaxed) {
                // the speakers were unplugged or changed: take the new ones a moment later
                if listen(&l, &s, pretend).is_err() { std::thread::sleep(Duration::from_millis(1000)); }
            }
        });
        Self { levels, stop }
    }

    pub fn levels(&self) -> Levels { std::array::from_fn(|i| f32::from_bits(self.levels[i].load(Relaxed))) }
}

impl Drop for Sound { fn drop(&mut self) { self.stop.store(true, Relaxed); } }

struct Format(*mut WAVEFORMATEX);
impl Drop for Format { fn drop(&mut self) { unsafe { CoTaskMemFree(Some(self.0 as _)) } } }

fn listen(levels: &Shared, stop: &AtomicBool, pretend: bool) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let id = Text(device.GetId()?);
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = Format(client.GetMixFormat()?);
        let (channels, rate, bits) = ((*format.0).nChannels.max(1) as usize, (*format.0).nSamplesPerSec as f64, (*format.0).wBitsPerSample);
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 1_000_000, 0, format.0, None)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let (mut analyser, mut turns, mut quiet) = (Analyser::new(), 0u32, 0u32);
        while !stop.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(30));
            let mut heard = false;
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if !pretend {
                    let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let count = frames as usize * channels;
                    // Windows mixes in 32-bit floats; 16-bit is the only other thing seen in practice
                    if silent { for _ in 0..frames { analyser.push(0.0); } }
                    else if bits == 32 { for f in std::slice::from_raw_parts(data as *const f32, count).chunks_exact(channels) { analyser.push(f.iter().sum::<f32>() / channels as f32); } }
                    else if bits == 16 { for f in std::slice::from_raw_parts(data as *const i16, count).chunks_exact(channels) { analyser.push(f.iter().map(|&v| v as f32 / 32768.0).sum::<f32>() / channels as f32); } }
                    heard = true;
                }
                capture.ReleaseBuffer(frames)?;
            }
            turns += 1;
            if pretend {
                for i in 0..(rate * 0.031) as u32 {
                    let t = turns as f32 * 0.031 + i as f32 / rate as f32;
                    analyser.push([(90.0, 5.1), (280.0, 6.8), (800.0, 8.5), (2400.0, 10.2)].iter().map(|&(f, m): &(f32, f32)| 0.12 * (0.5 + 0.5 * (t * m).sin()).powi(3) * (std::f32::consts::TAU * f * t).sin()).sum());
                }
                heard = true;
            }
            quiet = if heard { 0 } else { quiet + 1 };
            if heard { for (to, v) in levels.iter().zip(analyser.levels(rate)) { to.store(v.to_bits(), Relaxed); } }
            else if quiet == 7 { for to in levels { to.store(0, Relaxed); } }
            // other speakers were chosen: start again on those
            if turns % 64 == 0 && Text(devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.GetId()?).0.to_string().ok() != id.0.to_string().ok() { break; }
        }
        let _ = client.Stop();
    }
    Ok(())
}

struct Text(windows::core::PWSTR);
impl Drop for Text { fn drop(&mut self) { unsafe { CoTaskMemFree(Some(self.0.0 as _)) } } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lifts_its_own_band_most() {
        for (tone, band) in [(100.0, 0), (300.0, 1), (900.0, 2), (2500.0, 3), (8000.0, 4)] {
            let mut a = Analyser::new();
            for i in 0..SIZE { a.push(0.05 * (std::f32::consts::TAU * tone * i as f32 / 48000.0).sin()); }
            let l = a.levels(48000.0);
            // without the lift that higher bands get on purpose
            let plain = |b: usize| l[b] - b as f32 * 4.5 / 46.0;
            let best = (0..5).max_by(|&x, &y| plain(x).total_cmp(&plain(y))).unwrap();
            assert_eq!(best, band, "{tone} Hz: {l:?}");
        }
    }

    #[test]
    fn silence_is_flat() { assert_eq!(Analyser::new().levels(48000.0), [0.0; 5 + FINE]); }
}
