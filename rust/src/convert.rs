//! Converts pictures, sound and video with the codecs built into Windows. The result goes next to the original under a new name;
//! the original is never changed or overwritten.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::{Interface, Result, HSTRING};
use windows::Foundation::{IPropertyValue, PropertyType, PropertyValue};
use windows::Graphics::Imaging::*;
use windows::Media::MediaProperties::*;
use windows::Media::Transcoding::*;
use windows::Storage::{CreationCollisionOption, StorageFile, StorageFolder, Streams::IRandomAccessStream};
use windows::Win32::Foundation::{E_ACCESSDENIED, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::MoveFileW;
use windows::Win32::System::WinRT::CreateRandomAccessStreamOnFile;
use windows_future::AsyncActionProgressHandler;

const IMAGES: [&str; 12] = ["png", "jpg", "jpeg", "jfif", "bmp", "gif", "tif", "tiff", "webp", "heic", "heif", "avif"];
const SOUND: [&str; 6] = ["mp3", "m4a", "aac", "wav", "flac", "wma"];
const VIDEO: [&str; 7] = ["mp4", "m4v", "mov", "avi", "wmv", "mkv", "webm"];
pub const SMALL: &str = "Small JPG";
const SMALL_SIDE: f64 = 1600.0;

fn ending(path: &str) -> String { Path::new(path).extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase()) }

/// What this file can become. Empty when there is nothing to offer.
pub fn targets(path: &str) -> Vec<&'static str> {
    let own = ending(path);
    let is = |all: &[&str]| all.contains(&own.as_str());
    let all: &[&'static str] = if is(&IMAGES) { &["PNG", "JPG", SMALL] } else if is(&SOUND) { &["MP3", "M4A", "WAV"] } else if is(&VIDEO) { &["MP4", "MP3"] } else { &[] };
    all.iter().copied().filter(|t| t.to_lowercase() != own && !(*t == "JPG" && matches!(own.as_str(), "jpeg" | "jfif"))).collect()
}

/// A name that is not taken: "photo.jpg", "photo (2).jpg" and so on.
fn free(folder: &Path, stem: &str, ending: &str) -> PathBuf {
    let mut p = folder.join(format!("{stem}{ending}"));
    let mut i = 2;
    while p.exists() { p = folder.join(format!("{stem} ({i}){ending}")); i += 1; }
    p
}

/// Gives a finished file its name. Never over another one, even if that came a moment ago.
pub fn settle(made: &Path, folder: &Path, stem: &str, ending: &str) -> Option<PathBuf> {
    for _ in 0..50 {
        let to = free(folder, stem, ending);
        if unsafe { MoveFileW(&HSTRING::from(made), &HSTRING::from(to.as_path())) }.is_ok() { return Some(to); }
        if !to.exists() { return None; }
    }
    None
}

const FAILED: &str = "That didn't work. The original is untouched.";

/// Takes as long as it takes. `told` hears how far it is, 0 to 1. What went wrong is said in words for you; nothing when you stopped it.
pub fn run(path: &str, target: &str, told: impl Fn(f64) + Send + 'static, stop: &AtomicBool) -> std::result::Result<String, &'static str> {
    let from = Path::new(path);
    let (Some(folder), Some(stem)) = (from.parent(), from.file_stem().map(|s| s.to_string_lossy())) else { return Err(FAILED) };
    let small = target == SMALL;
    let end = if small { ".jpg".into() } else { format!(".{}", target.to_lowercase()) };
    // under a name of its own while it is made, so that half a file never looks like a whole one
    let temp = folder.join(format!("~{}{end}", crate::seal::random::<4>().map(|b| format!("{b:02x}")).concat()));
    let done = if IMAGES.contains(&ending(path).as_str()) { picture(path, &temp, target, stop) } else { media(path, &temp, target, told, stop) };
    let r = done.and_then(|_| settle(&temp, folder, &format!("{stem}{}", if small { " small" } else { "" }), &end).ok_or(FAILED));
    let _ = std::fs::remove_file(&temp);
    if stop.load(Relaxed) { if let Ok(p) = &r { let _ = std::fs::remove_file(p); } return Err(""); }
    r.map(|p| p.display().to_string())
}

fn plain(e: windows::core::Error) -> &'static str { if e.code() == E_ACCESSDENIED { "This folder does not allow new files" } else { FAILED } }

fn picture(path: &str, temp: &Path, target: &str, stop: &AtomicBool) -> std::result::Result<(), &'static str> {
    const NONE: &str = "Windows has no codec for this picture";
    let input: IRandomAccessStream = unsafe { CreateRandomAccessStreamOnFile(&HSTRING::from(path), GENERIC_READ.0) }.map_err(|_| FAILED)?;
    let d = BitmapDecoder::CreateAsync(&input).and_then(|a| a.join()).map_err(|_| NONE)?;
    let px = (|| -> Result<_> {
        // phone photos are stored sideways with a note to turn them, so the size that counts is the turned one
        let (w, h, tw) = (d.PixelWidth()?, d.PixelHeight()?, d.OrientedPixelWidth()?);
        let k = if target == SMALL { (SMALL_SIDE / w.max(h) as f64).min(1.0) } else { 1.0 };
        let less = |n: u32| ((n as f64 * k).round_ties_even() as u32).max(1);
        let t = BitmapTransform::new()?;
        t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
        t.SetScaledWidth(less(w))?;
        t.SetScaledHeight(less(h))?;
        let px = d.GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Straight, &t, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::ColorManageToSRgb)?.join()?.DetachPixelData()?;
        Ok((px, if tw != w { (less(h), less(w)) } else { (less(w), less(h)) }))
    })();
    let (mut px, (w, h)) = px.map_err(|_| NONE)?;
    if stop.load(Relaxed) { return Err(""); }
    let jpg = target != "PNG";
    // a JPG has nothing see-through: that becomes white, not black
    if jpg { for p in px.chunks_exact_mut(4).filter(|p| p[3] != 255) { let a = p[3] as u32; for c in &mut p[..3] { *c = ((*c as u32 * a + 255 * (255 - a)) / 255) as u8; } p[3] = 255; } }
    std::fs::File::create(temp).map_err(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { "This folder does not allow new files" } else { FAILED })?;
    (|| -> Result<()> {
        let out: IRandomAccessStream = unsafe { CreateRandomAccessStreamOnFile(&HSTRING::from(temp), (GENERIC_READ | GENERIC_WRITE).0) }?;
        let e = if jpg {
            let how = BitmapPropertySet::new()?;
            let v: IPropertyValue = PropertyValue::CreateSingle(if target == SMALL { 0.82 } else { 0.92 })?.cast()?;
            how.Insert(&HSTRING::from("ImageQuality"), &BitmapTypedValue::Create(&v, PropertyType::Single)?)?;
            BitmapEncoder::CreateWithEncodingOptionsAsync(BitmapEncoder::JpegEncoderId()?, &out, &how)?.join()?
        } else { BitmapEncoder::CreateAsync(BitmapEncoder::PngEncoderId()?, &out)?.join()? };
        e.SetPixelData(BitmapPixelFormat::Bgra8, if jpg { BitmapAlphaMode::Ignore } else { BitmapAlphaMode::Straight }, w, h, 96.0, 96.0, &px)?;
        e.FlushAsync()?.join()?;
        out.Close()
    })().map_err(plain)
}

fn media(path: &str, temp: &Path, target: &str, told: impl Fn(f64) + Send + 'static, stop: &AtomicBool) -> std::result::Result<(), &'static str> {
    let prepared = (|| -> Result<_> {
        let high = AudioEncodingQuality::High;
        let how = match target { "MP3" => MediaEncodingProfile::CreateMp3(high), "M4A" => MediaEncodingProfile::CreateM4a(high), "WAV" => MediaEncodingProfile::CreateWav(high), _ => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto) }?;
        let from = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
        let folder = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(temp.parent().unwrap_or(Path::new(""))))?.join()?;
        let to = folder.CreateFileAsync(&HSTRING::from(temp.file_name().unwrap_or_default()), CreationCollisionOption::FailIfExists)?.join()?;
        MediaTranscoder::new()?.PrepareFileTranscodeAsync(&from, &to, &how)?.join()
    })().map_err(plain)?;
    if !prepared.CanTranscode().unwrap_or(false) { return Err(if prepared.FailureReason() == Ok(TranscodeFailureReason::CodecNotFound) { "Windows has no codec for this file" } else { "This file can't be converted" }); }
    (|| -> Result<()> {
        let work = prepared.TranscodeAsync()?;
        let told = std::sync::Mutex::new(told);
        work.SetProgress(&AsyncActionProgressHandler::new(move |_, p| { told.lock().unwrap()(*p / 100.0); Ok(()) }))?;
        while work.Status()? == windows_future::AsyncStatus::Started {
            if stop.load(Relaxed) { work.Cancel()?; }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        work.GetResults()
    })().map_err(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(p: &str) -> (u32, u32, [u8; 4]) {
        let s: IRandomAccessStream = unsafe { CreateRandomAccessStreamOnFile(&HSTRING::from(p), GENERIC_READ.0) }.unwrap();
        let d = BitmapDecoder::CreateAsync(&s).unwrap().join().unwrap();
        let px = d.GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Straight, &BitmapTransform::new().unwrap(), ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage).unwrap().join().unwrap().DetachPixelData().unwrap();
        (d.PixelWidth().unwrap(), d.PixelHeight().unwrap(), [px[0], px[1], px[2], px[3]])
    }

    /// 2000 by 1000, with a clear corner.
    fn png(p: &Path) {
        std::fs::File::create(p).unwrap();
        let out: IRandomAccessStream = unsafe { CreateRandomAccessStreamOnFile(&HSTRING::from(p), (GENERIC_READ | GENERIC_WRITE).0) }.unwrap();
        let e = BitmapEncoder::CreateAsync(BitmapEncoder::PngEncoderId().unwrap(), &out).unwrap().join().unwrap();
        let px: Vec<u8> = (0..2_000_000).flat_map(|i| if i % 2000 < 100 && i / 2000 < 100 { [0, 0, 0, 0] } else { [200, 120, 40, 255] }).collect();
        e.SetPixelData(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Straight, 2000, 1000, 96.0, 96.0, &px).unwrap();
        e.FlushAsync().unwrap().join().unwrap();
        out.Close().unwrap();
    }

    fn wave(seconds: u32) -> Vec<u8> {
        let n = 44100 * seconds;
        let mut b = vec![];
        b.extend(b"RIFF"); b.extend((36 + n * 2).to_le_bytes()); b.extend(b"WAVEfmt "); b.extend(16u32.to_le_bytes()); b.extend([1, 0, 1, 0]); b.extend(44100u32.to_le_bytes()); b.extend(88200u32.to_le_bytes()); b.extend([2, 0, 16, 0]); b.extend(b"data"); b.extend((n * 2).to_le_bytes());
        for i in 0..n { b.extend((((i as f64 * 0.06).sin() * 9000.0) as i16).to_le_bytes()); }
        b
    }

    #[test]
    fn what_a_file_can_become() {
        for (n, t) in [("a.PNG", &["JPG", SMALL][..]), ("a.jpeg", &["PNG", SMALL]), ("a.jfif", &["PNG", SMALL]), ("a.heic", &["PNG", "JPG", SMALL]), ("a.wav", &["MP3", "M4A"]), ("a.flac", &["MP3", "M4A", "WAV"]), ("a.mp4", &["MP3"]), ("a.mov", &["MP4", "MP3"]), ("a.txt", &[]), ("a", &[])] { assert_eq!(targets(&format!(r"C:\x\{n}")), t, "{n}"); }
    }

    #[test]
    fn it_converts_and_leaves_the_rest_alone() { crate::com::with(|| {
        let d = std::env::temp_dir().join(format!("skerry-convert-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, no) = (d.join("Harbour.png"), AtomicBool::new(false));
        png(&a);
        let from = a.display().to_string();
        let before = std::fs::read(&a).unwrap();
        let one = run(&from, "JPG", |_| {}, &no).unwrap();
        assert!(one.ends_with("Harbour.jpg"));
        let (w, h, px) = size(&one);
        assert!((w, h) == (2000, 1000) && px[..3].iter().all(|c| *c > 250), "{px:?}");
        assert!(run(&from, "JPG", |_| {}, &no).unwrap().ends_with("Harbour (2).jpg"));
        let small = run(&from, SMALL, |_| {}, &no).unwrap();
        assert!(small.ends_with("Harbour small.jpg") && { let s = size(&small); (s.0, s.1) == (1600, 800) });
        assert_eq!(std::fs::read(&a).unwrap(), before);
        let bad = d.join("Bad.png");
        std::fs::write(&bad, "no picture").unwrap();
        assert_eq!(run(&bad.display().to_string(), "JPG", |_| {}, &no), Err("Windows has no codec for this picture"));
        assert_eq!(run(&from, "JPG", |_| {}, &AtomicBool::new(true)), Err(""));

        let w = d.join("Waves.wav");
        std::fs::write(&w, wave(20)).unwrap();
        let far = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let f = far.clone();
        let mp3 = run(&w.display().to_string(), "MP3", move |p| f.lock().unwrap().push(p), &no);
        println!("sound: {:?}, {} steps", mp3.as_ref().map(|p| std::fs::metadata(p).unwrap().len()), far.lock().unwrap().len());
        assert!(mp3.is_ok() && far.lock().unwrap().iter().all(|p| (0.0..=1.0).contains(p)));
        let w2 = d.join("Broken.wav");
        std::fs::write(&w2, "nothing").unwrap();
        assert!(run(&w2.display().to_string(), "MP3", |_| {}, &no).is_err());
        // nothing half finished is left
        let mut left: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["Bad.png", "Broken.wav", "Harbour (2).jpg", "Harbour small.jpg", "Harbour.jpg", "Harbour.png", "Waves.mp3", "Waves.wav"]);
        std::fs::remove_dir_all(&d).unwrap();
    }); }
}
