//! Encrypts what goes between this PC and your phone: ChaCha20-Poly1305, as Windows itself carries it out (from Windows 11 on).

use windows::Win32::Security::Cryptography::*;

pub const TAG: usize = 16;

pub struct Key(BCRYPT_KEY_HANDLE);
impl Drop for Key { fn drop(&mut self) { unsafe { let _ = BCryptDestroyKey(self.0); } } }

impl Key {
    /// Nothing: this Windows cannot do it.
    pub fn new(secret: &[u8; 32]) -> Option<Self> {
        let mut k = BCRYPT_KEY_HANDLE::default();
        unsafe { BCryptGenerateSymmetricKey(BCRYPT_CHACHA20_POLY1305_ALG_HANDLE, &mut k, None, secret, 0) }.is_ok().then_some(Self(k))
    }

    fn about(nonce: &[u8; 12], also: &[u8], tag: &mut [u8; TAG]) -> BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
        BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32, dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_ptr() as _, cbNonce: 12, pbAuthData: also.as_ptr() as _, cbAuthData: also.len() as u32, pbTag: tag.as_mut_ptr(), cbTag: TAG as u32, ..Default::default()
        }
    }

    /// The same words, unreadable, and a mark at the end that shows any change. `also` is not in it, but has to be the same again.
    pub fn close(&self, nonce: &[u8; 12], also: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
        let (mut out, mut tag, mut n) = (vec![0; plain.len() + TAG], [0; TAG], 0);
        let about = Self::about(nonce, also, &mut tag);
        unsafe { BCryptEncrypt(self.0, Some(plain), Some(&about as *const _ as _), None, Some(&mut out[..plain.len()]), &mut n, BCRYPT_FLAGS(0)) }.ok().ok()?;
        out[plain.len()..].copy_from_slice(&tag);
        Some(out)
    }

    /// Nothing: it was closed with another key, or changed on the way.
    pub fn open(&self, nonce: &[u8; 12], also: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let long = sealed.len().checked_sub(TAG)?;
        let (mut out, mut tag, mut n) = (vec![0; long], [0; TAG], 0);
        tag.copy_from_slice(&sealed[long..]);
        let about = Self::about(nonce, also, &mut tag);
        unsafe { BCryptDecrypt(self.0, Some(&sealed[..long]), Some(&about as *const _ as _), None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)) }.is_ok().then_some(out)
    }
}

pub fn supported() -> bool { Key::new(&[0; 32]).is_some_and(|k| k.close(&[0; 12], &[], &[0]).is_some()) }

/// So many bytes that nobody can guess.
pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    // without these there is no secret at all, so there is no going on
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().expect("no random numbers");
    b
}

/// Bytes as they can stand in an address.
pub fn letters(b: &[u8]) -> String {
    const ALL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    b.chunks(3).flat_map(|c| { let v = (0..3).fold(0u32, |v, i| v << 8 | c.get(i).copied().unwrap_or(0) as u32); (0..c.len() + 1).map(move |i| ALL[(v >> (18 - 6 * i) & 63) as usize] as char) }).collect()
}

/// Takes the same time whether they differ at the start or at the end, so that nobody can feel their way to it.
pub fn same(a: &[u8], b: &[u8]) -> bool { a.len() == b.len() && std::hint::black_box(a.iter().zip(b).fold(0, |v, (x, y)| v | x ^ y)) == 0 }

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> { s.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect() }

    /// The example in RFC 8439, 2.8.2.
    #[test]
    fn as_the_standard_says() {
        let key: [u8; 32] = std::array::from_fn(|i| 0x80 + i as u8);
        let nonce: [u8; 12] = hex("070000004041424344454647").try_into().unwrap();
        let also = hex("50515253c0c1c2c3c4c5c6c7");
        let words = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let k = Key::new(&key).unwrap();
        let mut s = k.close(&nonce, &also, words).unwrap();
        assert_eq!((&s[..16], &s[words.len()..]), (&hex("d31a8d34648e60db7b86afbc53ef7ec2")[..], &hex("1ae10b594f09e26a7e902ecbd0600691")[..]));
        assert_eq!(k.open(&nonce, &also, &s).unwrap(), words);
        assert_eq!(k.open(&nonce, &also[1..], &s), None);
        s[5] ^= 1;
        assert_eq!((k.open(&nonce, &also, &s), k.open(&nonce, &also, &[1; 15])), (None, None));
        let empty = k.close(&nonce, &[1], &[]).unwrap();
        assert_eq!((empty.len(), k.open(&nonce, &[1], &empty)), (16, Some(vec![])));
    }

    #[test]
    fn small_things() {
        assert_eq!([letters(b""), letters(b"f"), letters(b"fo"), letters(b"foo"), letters(&[251, 255, 254])], ["", "Zg", "Zm8", "Zm9v", "-__-"]);
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab") && random::<16>() != random::<16>() && supported());
    }
}
