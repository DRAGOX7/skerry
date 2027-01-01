//! What you copied: words, links, pictures and files. Kept only in memory, the newest first.

use crate::draw;
use std::sync::Arc;
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_BITFIELDS};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, SHCreateMemStream, DROPFILES, HDROP};

pub const MOST: usize = 30;

/// A screenshot is about 8 MB as it is copied, so only a PNG of it is kept, and a small square to show.
#[derive(Clone, PartialEq, Debug)]
pub struct Picture { pub png: Arc<Vec<u8>>, pub size: (u32, u32), pub small: Arc<Vec<u8>>, pub n: u32 }
#[derive(Clone, PartialEq, Debug)]
pub enum What { Words(String), Files(Vec<String>), Picture(Picture) }
/// `turn`: a higher one was copied later.
#[derive(Clone, PartialEq, Debug)]
pub struct Clip { pub what: What, pub turn: u64, /** When you copied it. */ pub at: f64 }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sort { Words, Link, Picture, Files }
pub const SORTS: [(Sort, &str); 4] = [(Sort::Words, "\u{E8D2}"), (Sort::Link, "\u{E71B}"), (Sort::Picture, "\u{EB9F}"), (Sort::Files, "\u{E8A5}")];

#[derive(Default)]
pub struct Clips { pub list: Vec<Clip>, turns: u64 }

impl Clips {
    pub fn turn(&mut self) -> u64 { self.turns += 1; self.turns }

    /// The same thing copied again moves up. Pictures take a moment to pack, so the turn says where one goes.
    pub fn add(&mut self, what: What, turn: u64) {
        let same = |c: &Clip| match (&c.what, &what) { (What::Picture(a), What::Picture(b)) => a.png == b.png, (a, b) => a == b };
        self.list.retain(|c| !same(c));
        let at = self.list.iter().position(|c| c.turn <= turn).unwrap_or(self.list.len());
        self.list.insert(at, Clip { what, turn, at: crate::when::local() });
        self.list.truncate(MOST);
    }

    pub fn raise(&mut self, turn: u64) {
        let Some(i) = self.list.iter().position(|c| c.turn == turn) else { return };
        let mut c = self.list.remove(i);
        c.turn = self.turn();
        self.list.insert(0, c);
    }

    /// The places in the list of what is searched for.
    pub fn found(&self, sort: Option<Sort>, words: &str) -> Vec<usize> {
        let words = words.trim().to_lowercase();
        self.list.iter().enumerate().filter(|(_, c)| sort.is_none_or(|s| c.what.sort() == s) && c.what.has(&words)).map(|c| c.0).collect()
    }
}

/// The last part of a path.
pub fn name(path: &str) -> &str { let p = path.trim_end_matches(['\\', '/']); let n = p.rsplit(['\\', '/']).next().unwrap_or(p); if n.is_empty() { path } else { n } }

impl What {
    pub fn sort(&self) -> Sort { match self { What::Picture(_) => Sort::Picture, What::Files(_) => Sort::Files, What::Words(s) => if link(s) { Sort::Link } else { Sort::Words } } }

    fn has(&self, words: &str) -> bool {
        words.is_empty() || match self {
            What::Words(s) => s.to_lowercase().contains(words),
            What::Files(f) => f.iter().any(|f| name(f).to_lowercase().contains(words)),
            What::Picture(_) => "image".starts_with(words),
        }
    }

    /// The words of its row. Never lays out a whole log file.
    pub fn row(&self) -> String {
        match self {
            What::Words(s) => s.chars().take(300).map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect::<String>().trim().into(),
            What::Files(f) => if let [one] = &f[..] { name(one).into() } else { format!("{} files", f.len()) },
            What::Picture(p) => format!("Image  {}×{}", p.size.0, p.size.1),
        }
    }

    /// The colour, if that is what you copied.
    pub fn colour(&self) -> Option<crate::colour::Rgb> {
        let What::Words(s) = self else { return None };
        if s.len() > 40 { return None; }
        let s = s.trim();
        let s = s.strip_prefix('#').unwrap_or(s);
        if !s.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
        let part = |i: usize, n: usize| u8::from_str_radix(&s[i * n..(i + 1) * n], 16).ok().map(|v| (if n == 1 { v * 17 } else { v }) as f64 / 255.0);
        let n = match s.len() { 3 => 1, 6 => 2, _ => return None };
        Some([part(0, n)?, part(1, n)?, part(2, n)?])
    }
}

pub fn link(s: &str) -> bool {
    if s.len() >= 2100 { return false; }
    let s = s.trim().to_lowercase();
    let rest = ["http://", "https://", "ftp://", "mailto:"].iter().find_map(|p| s.strip_prefix(p));
    rest.is_some_and(|r| !r.is_empty() && !r.starts_with('/') && !r.contains(char::is_whitespace))
}

// ---------------------------------------------------------------- Windows' clipboard

/// What was just copied. A picture is still raw: packing it takes a while and is done elsewhere.
pub enum Copied { Words(String), Files(Vec<String>), Raw(Vec<u8>) }

struct Open;
impl Open { fn new(window: HWND) -> Result<Self> { unsafe { OpenClipboard(Some(window))?; } Ok(Self) } }
impl Drop for Open { fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } } }

fn bytes(h: HGLOBAL, most: usize) -> Vec<u8> {
    unsafe {
        let p = GlobalLock(h) as *const u8;
        if p.is_null() { return vec![]; }
        let v = std::slice::from_raw_parts(p, GlobalSize(h).min(most)).to_vec();
        let _ = GlobalUnlock(h);
        v
    }
}

pub fn words_in(h: HGLOBAL, most: usize) -> Vec<u16> { bytes(h, most.saturating_mul(2)).chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|&c| c != 0).collect() }

pub fn files_in(h: HGLOBAL) -> Vec<String> {
    let h = HDROP(h.0);
    unsafe {
        (0..DragQueryFileW(h, u32::MAX, None)).filter_map(|i| {
            let mut b = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
            let n = DragQueryFileW(h, i, Some(&mut b)) as usize;
            (n > 0).then(|| String::from_utf16_lossy(&b[..n]))
        }).collect()
    }
}

/// `Err`: another app holds it now, try again. `None`: nothing to keep.
pub fn look(window: HWND) -> Result<Option<Copied>> {
    unsafe {
        let _open = Open::new(window)?;
        let there = |f: u32| IsClipboardFormatAvailable(f).is_ok();
        // password managers mark what they copy, so that clipboard tools leave it alone
        if there(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))) { return Ok(None); }
        let get = |f: u32| GetClipboardData(f).map(|h| HGLOBAL(h.0));
        if there(CF_HDROP.0 as u32) { let f = files_in(get(CF_HDROP.0 as u32)?); return Ok((!f.is_empty()).then_some(Copied::Files(f))); }
        if there(CF_UNICODETEXT.0 as u32) { let s = String::from_utf16_lossy(&words_in(get(CF_UNICODETEXT.0 as u32)?, usize::MAX)); return Ok((!s.trim().is_empty()).then_some(Copied::Words(s))); }
        if there(CF_DIB.0 as u32) { return Ok(Some(Copied::Raw(bytes(get(CF_DIB.0 as u32)?, usize::MAX)))); }
        Ok(None)
    }
}

/// The words, for pasting.
pub fn read(window: HWND, most: usize) -> Vec<u16> {
    let Ok(_open) = Open::new(window) else { return vec![] };
    unsafe { GetClipboardData(CF_UNICODETEXT.0 as u32) }.map_or(vec![], |h| words_in(HGLOBAL(h.0), most))
}

pub fn write(window: HWND, words: &[u16]) -> bool { put(window, &[(CF_UNICODETEXT.0 as u32, words.iter().chain(&[0]).flat_map(|c| c.to_le_bytes()).collect())]).is_ok() }

/// A code from a message: no list of what you copied keeps it, here or in Windows, and it goes to no other device.
pub fn write_secret(window: HWND, words: &str) -> bool {
    let mut all = vec![(CF_UNICODETEXT.0 as u32, words.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect())];
    for n in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")] { all.push((unsafe { RegisterClipboardFormatW(n) }, vec![0; 4])); }
    put(window, &all).is_ok()
}

/// Copies something from the list again.
pub fn copy(window: HWND, what: &What) -> Result<()> {
    match what {
        What::Words(s) => if !write(window, &s.encode_utf16().collect::<Vec<_>>()) { return Err(windows::core::Error::empty()); },
        What::Files(f) => put(window, &[(CF_HDROP.0 as u32, file_list(f))])?,
        What::Picture(p) => {
            let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
            put(window, &[(CF_DIB.0 as u32, unpack(&p.png)?), (png, p.png.to_vec())])?;
        }
    }
    Ok(())
}

fn file_list(files: &[String]) -> Vec<u8> {
    let head = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let mut b = unsafe { std::slice::from_raw_parts(&head as *const _ as *const u8, size_of::<DROPFILES>()) }.to_vec();
    b.extend(files.iter().flat_map(|f| f.encode_utf16().chain([0])).chain([0]).flat_map(|c| c.to_le_bytes()));
    b
}

fn put(window: HWND, all: &[(u32, Vec<u8>)]) -> Result<()> {
    unsafe {
        let _open = Open::new(window)?;
        EmptyClipboard()?;
        for (format, data) in all {
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() { let _ = GlobalFree(Some(h)); continue; }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(h);
            if SetClipboardData(*format, Some(HANDLE(h.0))).is_err() { let _ = GlobalFree(Some(h)); } // else Windows owns it now
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- pictures

/// A picture as Windows copies it, into a PNG and a small square of `n` pixels. For a thread with COM.
pub fn pack(raw: &[u8], n: u32) -> Option<Picture> {
    // the same bytes with the head of a file before them are a BMP
    let number = |at: usize| raw.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let head = number(0)?;
    let bits = number(12)? >> 16;
    let masks = if head == 40 && number(16)? == BI_BITFIELDS.0 { 12 } else { 0 };
    let used = number(32)?;
    let colours = if bits <= 8 { if used > 0 { used } else { 1 << bits } } else { used };
    let start = head.checked_add(masks)?.checked_add(colours.checked_mul(4)?)?;
    let mut file = b"BM".to_vec();
    file.extend((raw.len() as u32 + 14).to_le_bytes());
    file.extend([0; 4]);
    file.extend((start + 14).to_le_bytes());
    file.extend(raw);
    unsafe {
        let (f, frame) = open(&file).ok()?;
        let mut size = (0, 0);
        frame.GetSize(&mut size.0, &mut size.1).ok()?;
        let out = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
        let write = || -> Result<()> {
            let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            e.Initialize(&out, WICBitmapEncoderNoCache)?;
            let mut one = None;
            e.CreateNewFrame(&mut one, std::ptr::null_mut())?;
            let one = one.ok_or(Error())?;
            one.Initialize(None)?;
            one.WriteSource(&frame, std::ptr::null())?;
            one.Commit()?;
            e.Commit()
        };
        write().ok()?;
        let mut stat = STATSTG::default();
        out.Stat(&mut stat, STATFLAG_NONAME).ok()?;
        let png = bytes(GetHGlobalFromStream(&out).ok()?, stat.cbSize as usize);
        let [small] = draw::decode(&png, [n]).ok()?;
        Some(Picture { png: Arc::new(png), size, small: Arc::new(small), n })
    }
}

#[allow(non_snake_case)]
fn Error() -> windows::core::Error { E_FAIL.into() }

unsafe fn open(file: &[u8]) -> Result<(IWICImagingFactory, IWICBitmapSource)> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = SHCreateMemStream(Some(file)).ok_or(Error())?;
        let frame = f.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        Ok((f, frame.cast()?))
    }
}

/// The other way: a PNG as other apps expect it on the clipboard.
fn unpack(png: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let (f, frame) = open(png)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let plain = f.CreateFormatConverter()?;
        plain.Initialize(&frame, &GUID_WICPixelFormat32bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let row = w as usize * 4;
        let mut px = vec![0; row * h as usize];
        plain.CopyPixels(std::ptr::null(), row as u32, &mut px)?;
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: h as i32, biPlanes: 1, biBitCount: 32, biSizeImage: px.len() as u32, ..Default::default() };
        let mut out = std::slice::from_raw_parts(&head as *const _ as *const u8, size_of::<BITMAPINFOHEADER>()).to_vec();
        for r in px.chunks_exact(row).rev() { out.extend(r); } // the lowest line comes first
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(s: &str) -> What { What::Words(s.into()) }

    #[test]
    fn the_newest_is_first_and_nothing_is_there_twice() {
        let mut c = Clips::default();
        let late = c.turn(); // a picture that is still being packed
        for s in ["a", "b", "a"] { let t = c.turn(); c.add(w(s), t); }
        assert_eq!(c.list.iter().map(|c| c.what.row()).collect::<Vec<_>>(), ["a", "b"]);
        c.add(w("picture"), late);
        assert_eq!(c.list[2].what, w("picture"));
        let t = c.list[2].turn;
        c.raise(t);
        assert_eq!(c.list[0].what, w("picture"));
        for i in 0..50 { let t = c.turn(); c.add(w(&i.to_string()), t); }
        assert_eq!((c.list.len(), c.list[0].what.row()), (MOST, "49".into()));
    }

    #[test]
    fn it_knows_what_you_copied() {
        for (s, sort) in [("https://example.com/a?b=c", Sort::Link), (" mailto:a@example.com ", Sort::Link), ("see https://example.com", Sort::Words), ("https://", Sort::Words), ("https://a b", Sort::Words), ("Notes: x", Sort::Words)] { assert_eq!(w(s).sort(), sort, "{s}"); }
        assert_eq!(w(" #FF9F0A ").colour().map(|c| c.map(|v| (v * 255.0).round() as u8)), Some([255, 159, 10]));
        assert_eq!(w("fa0").colour().map(|c| c.map(|v| (v * 255.0).round() as u8)), Some([255, 170, 0]));
        for s in ["", "#12345", "harbour", "ff ff ff", "éé"] { assert!(w(s).colour().is_none(), "{s}"); }
        assert_eq!(w("one\r\ntwo\n").row(), "one  two");
        assert_eq!(What::Files(vec![r"C:\x\Tides.csv".into()]).row(), "Tides.csv");
        assert_eq!([name(r"C:\"), name(r"C:\a\b\"), name("x")], ["C:", "b", "x"]);
    }

    #[test]
    fn search_finds_words_names_and_pictures() {
        let mut c = Clips::default();
        let p = Picture { png: Default::default(), size: (3, 2), small: Default::default(), n: 0 };
        for x in [w("Harbour gate"), w("https://example.com"), What::Files(vec![r"C:\Harbour\Tides.csv".into()]), What::Picture(p)] { let t = c.turn(); c.add(x, t); }
        assert_eq!([c.found(None, " HARB"), c.found(None, "tides"), c.found(None, "im"), c.found(Some(Sort::Link), ""), c.found(Some(Sort::Files), "gate"), c.found(None, "")], [vec![3], vec![1], vec![0], vec![2], vec![], vec![0, 1, 2, 3]]);
    }

    /// Never through the real clipboard.
    #[test]
    fn a_picture_comes_back_as_it_was() {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let head = |bits: u16, comp: u32| { let mut h = vec![]; for v in [40u32, 5, 3] { h.extend(v.to_le_bytes()); } h.extend(1u16.to_le_bytes()); h.extend(bits.to_le_bytes()); for v in [comp, 0, 0, 0, 0, 0] { h.extend(v.to_le_bytes()); } h };
        let px: Vec<u8> = (0..15u8).flat_map(|i| [i * 10, 200 - i, i, 0]).collect();
        let mut plain = head(32, 0); plain.extend(&px);
        let mut masks = head(32, 3); for m in [0xFF0000u32, 0xFF00, 0xFF] { masks.extend(m.to_le_bytes()); } masks.extend(&px);
        for raw in [plain, masks] {
            let p = pack(&raw, 8).unwrap();
            assert_eq!((p.size, p.small.len(), &p.png[1..4]), ((5, 3), 256, &b"PNG"[..]));
            let back = unpack(&p.png).unwrap();
            let same = back[40..].chunks(4).zip(px.chunks(4)).all(|(a, b)| a[..3] == b[..3]);
            assert!(same && back.len() == 40 + 60);
        }
        for bad in [&[][..], &[1; 30], &[255; 60]] { assert!(pack(bad, 8).is_none()); }
    }

    /// The real way there and back, but on a clipboard of its own: a window station has one, and nobody sees this one.
    /// It moves this whole program there, so it runs alone and only when asked for.
    #[test]
    fn a_clipboard_of_its_own() {
        use windows::Win32::System::StationsAndDesktops::*;
        use windows::Win32::UI::WindowsAndMessaging::*;
        if std::env::var("SKERRY_OWN_CLIPBOARD").is_err() { return; }
        unsafe {
            const ALL: u32 = 0x37F;
            let yours = GetProcessWindowStation().unwrap();
            let own = CreateWindowStationW(None, 0, ALL, None).unwrap();
            SetProcessWindowStation(own).unwrap();
            assert!(GetProcessWindowStation().unwrap() == own && own != yours);
            let name = |s: HWINSTA| { let mut b = [0u16; 100]; GetUserObjectInformationW(HANDLE(s.0), UOI_NAME, Some(b.as_mut_ptr() as _), 200, None).unwrap(); String::from_utf16_lossy(&b) };
            assert!(name(own) != name(yours) && !name(own).starts_with("WinSta0"));
            let desk = CreateDesktopW(w!("Test"), None, None, Default::default(), 0x1FF, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            // what an earlier run of this test left there is marked as a password
            let clear = || { OpenClipboard(None).unwrap(); let _ = EmptyClipboard(); let _ = CloseClipboard(); };
            if IsClipboardFormatAvailable(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))).is_ok() { clear(); }
            assert_eq!(CountClipboardFormats(), 0);
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // makes a window, so only now
            let window = CreateWindowExW(Default::default(), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, None, None, None, None).unwrap();

            for s in ["Harbour gate\r\nمرسى 🚤", " "] {
                copy(window, &w(s)).unwrap();
                assert_eq!(read(window, 1000), s.encode_utf16().collect::<Vec<_>>());
                match look(window).unwrap() { Some(Copied::Words(t)) => assert_eq!(t, s), None => assert_eq!(s, " "), _ => panic!() }
            }
            assert!(write_secret(window, "482913"));
            assert_eq!(read(window, 1000), "482913".encode_utf16().collect::<Vec<_>>());
            for n in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")] { assert!(IsClipboardFormatAvailable(RegisterClipboardFormatW(n)).is_ok()); }
            assert!(look(window).unwrap().is_none(), "the island's own list leaves it out too");
            let files = vec![r"C:\a\Boat plan.txt".to_string(), r"D:\مرسى".to_string()];
            copy(window, &What::Files(files.clone())).unwrap();
            match look(window).unwrap() { Some(Copied::Files(f)) => assert_eq!(f, files), _ => panic!() }

            let mut raw = vec![];
            for v in [40u32, 300, 200, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] { raw.extend(v.to_le_bytes()); }
            for i in 0..60000u32 { raw.extend([(i % 251) as u8, (i % 13) as u8, (i / 300) as u8, 0]); }
            put(window, &[(CF_DIB.0 as u32, raw)]).unwrap();
            let Some(Copied::Raw(first)) = look(window).unwrap() else { panic!() };
            let p = pack(&first, 28).unwrap();
            copy(window, &What::Picture(p.clone())).unwrap();
            assert!(IsClipboardFormatAvailable(RegisterClipboardFormatW(w!("PNG"))).is_ok());
            let Some(Copied::Raw(again)) = look(window).unwrap() else { panic!() };
            assert_eq!(pack(&again, 28).unwrap(), p);

            put(window, &[(CF_UNICODETEXT.0 as u32, vec![65, 0, 0, 0]), (RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")), vec![1])]).unwrap();
            assert!(look(window).unwrap().is_none(), "a password");
            assert_eq!(read(window, 9), [65]);
            clear();
            println!("words, files, pictures and passwords, on a clipboard of its own");
        }
    }

    #[test]
    fn files_come_back_as_they_were() {
        let files = vec![r"C:\a\Boat plan.txt".to_string(), r"D:\مرسى".to_string()];
        let data = file_list(&files);
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len()).unwrap();
            std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(h) as *mut u8, data.len());
            let _ = GlobalUnlock(h);
            assert_eq!(files_in(h), files);
            let _ = GlobalFree(Some(h));
        }
    }
}
