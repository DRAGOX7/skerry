//! Finds single values in JSON without taking the rest apart: a line of a log can be megabytes long.

/// Where the value that begins at `i` ends.
fn end(b: &[u8], mut i: usize) -> Option<usize> {
    let mut deep = 0usize;
    loop {
        match b.get(i)? {
            b'"' => { i += 1; loop { match b.get(i)? { b'\\' => i += 2, b'"' => break, _ => i += 1 } } i += 1; }
            b'{' | b'[' => { deep += 1; i += 1; }
            b'}' | b']' => { deep = deep.checked_sub(1)?; i += 1; }
            c if c.is_ascii_whitespace() || matches!(c, b',' | b':') => { if deep == 0 { return None; } i += 1; continue; }
            _ => { while b.get(i).is_some_and(|c| !matches!(c, b',' | b':' | b'}' | b']' | b'{' | b'[' | b'"') && !c.is_ascii_whitespace()) { i += 1; } }
        }
        if deep == 0 { return Some(i); }
    }
}

fn blank(b: &[u8], mut i: usize) -> usize { while b.get(i).is_some_and(|c| c.is_ascii_whitespace()) { i += 1; } i }

/// Goes through what is in an object or a list, until `each` has seen enough.
fn walk<'a>(b: &'a [u8], mut each: impl FnMut(&'a [u8], &'a [u8]) -> bool) -> Option<()> {
    let mut i = blank(b, 0);
    let named = match b.get(i)? { b'{' => true, b'[' => false, _ => return None };
    i = blank(b, i + 1);
    if matches!(b.get(i)?, b'}' | b']') { return Some(()); }
    loop {
        let mut key: &[u8] = &[];
        if named { let e = end(b, i)?; key = &b[i..e]; i = blank(b, e); if b.get(i) != Some(&b':') { return None; } i = blank(b, i + 1); }
        let e = end(b, i)?;
        if !each(key, &b[i..e]) { return Some(()); }
        i = blank(b, e);
        match b.get(i)? { b',' => i = blank(b, i + 1), _ => return Some(()) }
    }
}

/// The value under these names, one inside the other.
pub fn at<'a>(mut b: &'a [u8], path: &[&str]) -> Option<&'a [u8]> {
    for name in path {
        let mut found = None;
        walk(b, |k, v| { if k.len() == name.len() + 2 && &k[1..k.len() - 1] == name.as_bytes() { found = Some(v); } found.is_none() })?;
        b = found?;
    }
    Some(b)
}

pub fn items(b: &[u8]) -> Vec<&[u8]> { let mut all = vec![]; if b.first() == Some(&b'[') { walk(b, |_, v| { all.push(v); true }); } all }
/// Each name in an object, and its value.
pub fn pairs(b: &[u8]) -> Vec<(String, &[u8])> { let mut all = vec![]; if b.first() == Some(&b'{') { walk(b, |k, v| { if let Some(k) = text(k) { all.push((k, v)); } true }); } all }
pub fn number(b: &[u8]) -> Option<f64> { std::str::from_utf8(b).ok()?.parse().ok() }

pub fn text(b: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(b.strip_prefix(b"\"")?.strip_suffix(b"\"")?).ok()?;
    if !s.contains('\\') { return Some(s.into()); }
    let (mut out, mut c) = (Vec::new(), s.chars());
    while let Some(x) = c.next() {
        if x != '\\' { out.extend(x.encode_utf16(&mut [0; 2]).iter()); continue; }
        out.push(match c.next()? { 'n' => 10, 't' => 9, 'r' => 13, 'b' => 8, 'f' => 12, 'u' => { let mut v = 0; for _ in 0..4 { v = v * 16 + c.next()?.to_digit(16)? as u16; } v }, o => o as u16 });
    }
    Some(String::from_utf16_lossy(&out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_is_asked_for() {
        let b = br#" {"a":"x\"}y","m" : { "u":{"n":12,"z":null}, "id":"q\u0041\ud83d\ude00\n" },"l":[1, -2.5e1,[3],{}],"e":[] }"#;
        assert_eq!(at(b, &["m", "u", "n"]).and_then(number), Some(12.0));
        assert_eq!(at(b, &["m", "id"]).and_then(text).as_deref(), Some("qA😀\n"));
        assert_eq!(at(b, &["a"]).and_then(text).as_deref(), Some("x\"}y"));
        let l = items(at(b, &["l"]).unwrap());
        assert_eq!((l.len(), number(l[1]), l[2]), (4, Some(-25.0), &b"[3]"[..]));
        assert!(items(at(b, &["e"]).unwrap()).is_empty() && at(b, &["n"]).is_none() && at(b, &["a", "b"]).is_none());
    }

    #[test]
    fn what_is_broken_does_no_harm() {
        let whole = br#"{"a":{"b":[1,"x\\",{"c":true}]},"d":2}"#;
        for n in 0..whole.len() { let b = &whole[..n]; let _ = at(b, &["d"]); let _ = at(b, &["a", "b"]).map(items); }
        for b in [&b"]"[..], b"{]", b"{\"a\" 1}", b"{:}", b"[,]", b"{\"a\":}"] { assert_eq!(at(b, &["d"]), None); }
    }
}
