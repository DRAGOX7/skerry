//! A whole JSON value, in the order it was written. For settings files of other programs: what is not ours goes back as it came.

#[derive(Clone, PartialEq, Debug)]
pub enum Tree { /** A number, true, false or null, as it was written. */ Plain(String), Words(String), List(Vec<Tree>), Object(Vec<(String, Tree)>) }
use Tree::*;

const DEEP: usize = 64;

struct Reader<'a> { b: &'a [u8], i: usize, /** Comments, and commas too many. */ loose: bool }

impl Reader<'_> {
    fn blank(&mut self) -> Option<()> {
        loop {
            while self.b.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) { self.i += 1; }
            if !self.loose || self.b.get(self.i) != Some(&b'/') { return Some(()); }
            match self.b.get(self.i + 1)? {
                b'/' => while self.b.get(self.i).is_some_and(|c| *c != b'\n') { self.i += 1; },
                b'*' => { self.i += 2; while self.b.get(self.i..self.i + 2)? != b"*/" { self.i += 1; } self.i += 2; }
                _ => return None,
            }
        }
    }

    fn words(&mut self) -> Option<String> {
        let from = self.i;
        if self.b.get(self.i)? != &b'"' { return None; }
        self.i += 1;
        loop { match self.b.get(self.i)? { b'\\' => self.i += 2, b'"' => break, c if *c < 32 => return None, _ => self.i += 1 } }
        self.i += 1;
        let (raw, mut out) = (std::str::from_utf8(&self.b[from + 1..self.i - 1]).ok()?, Vec::new());
        let mut c = raw.chars();
        while let Some(x) = c.next() {
            if x != '\\' { out.extend(x.encode_utf16(&mut [0; 2]).iter()); continue; }
            out.push(match c.next()? { 'n' => 10, 't' => 9, 'r' => 13, 'b' => 8, 'f' => 12, 'u' => { let mut v = 0u16; for _ in 0..4 { v = v * 16 + c.next()?.to_digit(16)? as u16; } v }, o @ ('"' | '\\' | '/') => o as u16, _ => return None });
        }
        String::from_utf16(&out).ok()
    }

    fn value(&mut self, deep: usize) -> Option<Tree> {
        if deep > DEEP { return None; }
        self.blank()?;
        match *self.b.get(self.i)? {
            b'"' => self.words().map(Words),
            o @ (b'{' | b'[') => {
                let end = if o == b'{' { b'}' } else { b']' };
                let (mut named, mut list, mut more) = (vec![], vec![], true);
                self.i += 1;
                loop {
                    self.blank()?;
                    if self.b.get(self.i)? == &end { if more && !self.loose && !(named.is_empty() && list.is_empty()) { return None; } self.i += 1; break; }
                    if !more { return None; }
                    if o == b'{' {
                        let name = self.words()?;
                        self.blank()?;
                        if self.b.get(self.i)? != &b':' { return None; }
                        self.i += 1;
                        named.push((name, self.value(deep + 1)?));
                    } else { list.push(self.value(deep + 1)?); }
                    self.blank()?;
                    more = self.b.get(self.i)? == &b',';
                    if more { self.i += 1; }
                }
                Some(if o == b'{' { Object(named) } else { List(list) })
            }
            _ => {
                let from = self.i;
                while self.b.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || b"+-.".contains(c)) { self.i += 1; }
                let s = std::str::from_utf8(&self.b[from..self.i]).ok()?;
                (matches!(s, "true" | "false" | "null") || s.starts_with(|c: char| c == '-' || c.is_ascii_digit()) && s.parse::<f64>().is_ok()).then(|| Plain(s.into()))
            }
        }
    }
}

pub fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() { match c { '"' => out += "\\\"", '\\' => out += "\\\\", '\n' => out += "\\n", '\r' => out += "\\r", '\t' => out += "\\t", c if (c as u32) < 32 || c as u32 == 127 => out += &format!("\\u{:04x}", c as u32), c => out.push(c) } }
    out + "\""
}

impl Tree {
    /// Nothing: it is not what it should be, and must not be written again.
    pub fn read(text: &str, loose: bool) -> Option<Self> {
        let mut r = Reader { b: text.trim_start_matches('\u{FEFF}').as_bytes(), i: 0, loose };
        let v = r.value(0)?;
        r.blank()?;
        (r.i == r.b.len()).then_some(v)
    }

    fn put(&self, out: &mut String, deep: Option<usize>, line: &str) {
        let step = |out: &mut String, d: usize| if deep.is_some() { *out += line; *out += &"  ".repeat(d); };
        let d = deep.unwrap_or(0);
        let (n, ends) = match self { Plain(s) => return *out += s, Words(s) => return *out += &quoted(s), List(l) => (l.len(), ['[', ']']), Object(o) => (o.len(), ['{', '}']) };
        out.push(ends[0]);
        for i in 0..n {
            if i > 0 { out.push(','); }
            step(out, d + 1);
            let v = match self { Object(o) => { *out += &quoted(&o[i].0); *out += if deep.is_some() { ": " } else { ":" }; &o[i].1 } List(l) => &l[i], _ => return };
            v.put(out, deep.map(|d| d + 1), line);
        }
        if n > 0 { step(out, d); }
        out.push(ends[1]);
    }
    pub fn short(&self) -> String { let mut s = String::new(); self.put(&mut s, None, ""); s }
    /// Each thing on a line of its own. `line`: how a line ends.
    pub fn pretty(&self, line: &str) -> String { let mut s = String::new(); self.put(&mut s, Some(0), line); s }

    pub fn words(s: &str) -> Self { Words(s.into()) }
    pub fn object<const N: usize>(all: [(&str, Tree); N]) -> Self { Object(all.into_iter().map(|(n, v)| (n.into(), v)).collect()) }
    pub fn get(&self, name: &str) -> Option<&Tree> { if let Object(o) = self { o.iter().find(|e| e.0 == name).map(|e| &e.1) } else { None } }
    pub fn text(&self, name: &str) -> Option<&str> { if let Some(Words(s)) = self.get(name) { Some(s) } else { None } }
    pub fn list(&self, name: &str) -> &[Tree] { if let Some(List(l)) = self.get(name) { l } else { &[] } }
    /// Puts a value under this name, in its old place if it had one.
    pub fn set(&mut self, name: &str, v: Tree) { if let Object(o) = self { if let Some(e) = o.iter_mut().find(|e| e.0 == name) { e.1 = v; } else { o.push((name.into(), v)); } } }
    /// What is under this name, or this if there is nothing.
    pub fn entry(&mut self, name: &str, or: Tree) -> Option<&mut Tree> { let Object(o) = self else { return None }; let i = o.iter().position(|e| e.0 == name).unwrap_or_else(|| { o.push((name.into(), or)); o.len() - 1 }); Some(&mut o[i].1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_read_is_written_again() {
        let t = r#"{"a":1.50,"b":[true,null,"x\"\\\n\u00e9\ud83d\ude00/"],"c":{},"d":[],"e":{"f":-2e5}}"#;
        let v = Tree::read(t, false).unwrap();
        assert_eq!(v.short(), "{\"a\":1.50,\"b\":[true,null,\"x\\\"\\\\\\n\u{e9}\u{1F600}/\"],\"c\":{},\"d\":[],\"e\":{\"f\":-2e5}}");
        assert_eq!(Tree::read(&v.pretty("\r\n"), false), Some(v.clone()));
        assert_eq!(Tree::object([("a", List(vec![Plain("1".into())])), ("b", Object(vec![]))]).pretty("\n"), "{\n  \"a\": [\n    1\n  ],\n  \"b\": {}\n}");
    }

    #[test]
    fn comments_only_where_they_may_be() {
        let t = "\u{FEFF}{ // one\n \"a\": [1, 2,], /* two */ \"b\": \"//no\", }";
        assert_eq!(Tree::read(t, true).unwrap().short(), r#"{"a":[1,2],"b":"//no"}"#);
        assert_eq!(Tree::read(t, false), None);
    }

    #[test]
    fn what_is_broken_is_refused() {
        for t in ["", "{", "{\"a\":1} x", "{\"a\" 1}", "[1 2]", "[,]", "{\"a\":nul}", "[01x]", "\"\\ud800\"", "\"\\q\"", "[1,]", "{\"a\":1,}", "\"a\nb\"", "NaN", "/* x"] { assert_eq!(Tree::read(t, false), None, "{t}"); }
        assert_eq!(Tree::read(&"[".repeat(9999), false), None);
        let whole = r#"{"a":{"b":[1,"x\\",{"c":true}]},"d":2}"#;
        for n in 0..whole.len() { assert_eq!(Tree::read(&whole[..n], true), None); }
    }
}
