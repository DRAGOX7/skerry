//! Reads a name and a length from "Tea 5 min", "1h 20m laundry", "Eggs 4:30" or "الشاي 5 دقائق" (LengthReader in the C# island).

pub const LONGEST: f64 = 86400.0;

/// The same letters in as many places: small, digits 0-9, one spelling per Arabic letter.
fn plain(c: char) -> char {
    match c {
        '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
        'أ' | 'إ' | 'آ' => 'ا',
        'ى' => 'ي',
        'ة' => 'ه',
        '’' => '\'',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' }

struct Found { from: usize, to: usize, seconds: f64 }

struct Text { s: Vec<char> }

impl Text {
    fn at(&self, i: usize) -> Option<char> { self.s.get(i).copied() }
    fn before(&self, i: usize) -> Option<char> { i.checked_sub(1).and_then(|i| self.at(i)) }
    fn spaces(&self, mut i: usize) -> usize { while self.at(i).is_some_and(char::is_whitespace) { i += 1; } i }

    fn digits(&self, i: usize) -> usize { self.s[i.min(self.s.len())..].iter().take_while(|c| c.is_ascii_digit()).count() }
    fn number(&self, i: usize, n: usize) -> f64 { self.s[i..i + n].iter().collect::<String>().parse().unwrap_or(0.0) }

    /// These words from here on, a space in them standing for any run of spaces. Where they end.
    fn says(&self, mut i: usize, words: &str) -> Option<usize> {
        for c in words.chars() {
            if c == ' ' { let to = self.spaces(i); if to == i { return None; } i = to; } else { if self.at(i) != Some(c) { return None; } i += 1; }
        }
        Some(i)
    }

    fn ends_word(&self, i: usize) -> bool { !self.at(i).is_some_and(word) }

    /// "for " or "in " in front belongs to the length.
    fn lead(&self, i: usize) -> usize { ["for ", "in ", "لمده ", "بعد "].iter().find_map(|w| self.says(i, w)).unwrap_or(i) }

    fn half(&self, i: usize) -> Option<usize> {
        self.says(i, " and a half").or_else(|| [" ونصف", " ونص"].iter().find_map(|w| self.says(i, w).filter(|&e| self.ends_word(e))))
    }

    /// "5 min": where it ends, the number, and the seconds in one of its unit.
    fn unit(&self, i: usize) -> Option<(usize, f64, f64)> {
        let n = self.digits(i);
        if !(1..=6).contains(&n) { return None; }
        let (mut value, mut end) = (self.number(i, n), i + n);
        if matches!(self.at(end), Some('.' | ',')) {
            let d = self.digits(end + 1);
            if !(1..=3).contains(&d) { return None; }
            value += self.number(end + 1, d) / 10f64.powi(d as i32);
            end += 1 + d;
        }
        let from = self.spaces(end);
        let to = from + self.s[from..].iter().take_while(|c| c.is_alphabetic()).count();
        let one = match self.s[from..to].iter().collect::<String>().as_str() {
            "hour" | "hours" | "hr" | "hrs" | "h" | "ساعات" | "ساعه" => 3600.0,
            "minute" | "minutes" | "min" | "mins" | "m" | "دقائق" | "دقايق" | "دقيقه" => 60.0,
            "second" | "seconds" | "sec" | "secs" | "s" | "ثواني" | "ثانيه" => 1.0,
            _ => return None,
        };
        Some((to, value, one))
    }

    fn units(&self, i: usize) -> Option<Found> {
        if self.before(i).is_some_and(|c| word(c) || ".,:".contains(c)) { return None; }
        let (mut to, n, mut one) = self.unit(self.lead(i)).or_else(|| self.unit(i))?;
        let mut seconds = n * one;
        loop {
            let next = self.spaces(to);
            let joined = if self.at(next) == Some(',') || self.at(next) == Some('و') { Some(self.spaces(next + 1)) } else { self.says(next, "and ") };
            let Some((end, n, u)) = joined.and_then(|j| self.unit(j)).or_else(|| self.unit(next)) else { break };
            (to, one) = (end, u);
            seconds += n * u;
        }
        if let Some(end) = self.half(to) { to = end; seconds += one / 2.0; }
        Some(Found { from: i, to, seconds })
    }

    /// 4:30 or 1:02:03
    fn clock(&self, i: usize) -> Option<Found> {
        if self.before(i).is_some_and(|c| word(c) || ":./".contains(c)) { return None; }
        let mut at = self.lead(i);
        let mut parts = Vec::new();
        loop {
            let n = self.digits(at);
            if n == 0 || parts.len() == 3 { return None; }
            parts.push((n, self.number(at, n)));
            at += n;
            if self.at(at) != Some(':') { break; }
            at += 1;
        }
        if !self.ends_word(at) { return None; }
        let (last, secs) = *parts.last()?;
        if last != 2 || secs > 59.0 { return None; }
        let before = match parts[..parts.len() - 1] {
            [(1..=3, m)] => m * 60.0,
            [(1..=2, h), (1..=2, m)] if m < 60.0 => h * 3600.0 + m * 60.0,
            _ => return None,
        };
        Some(Found { from: i, to: at, seconds: before + secs })
    }

    fn words(&self, i: usize) -> Option<Found> {
        if self.before(i).is_some_and(word) { return None; }
        let all = [("half an hour", 30.0), ("نصف ساعه", 30.0), ("نص ساعه", 30.0), ("a quarter of an hour", 15.0), ("quarter of an hour", 15.0), ("ربع ساعه", 15.0),
            ("ساعتين", 120.0), ("دقيقتين", 2.0), ("an hour", 60.0), ("ساعه", 60.0), ("a minute", 1.0), ("دقيقه", 1.0)];
        let try_at = |at| all.iter().find_map(|(w, m)| self.says(at, w).filter(|&e| self.ends_word(e)).map(|e| (e, *m)));
        let (mut to, minutes) = try_at(self.lead(i)).or_else(|| try_at(i))?;
        let mut seconds = minutes * 60.0;
        if let Some(end) = self.half(to) { to = end; seconds += if minutes >= 60.0 { 1800.0 } else { 30.0 }; }
        Some(Found { from: i, to, seconds })
    }

    /// The last one counts: "7 min workout 20 min" is a twenty minute timer.
    fn last(&self, find: impl Fn(usize) -> Option<Found>, edge: bool) -> Option<Found> {
        let blank = |s: &[char]| s.iter().all(|c| c.is_whitespace());
        let (mut i, mut best) = (0, None);
        while i < self.s.len() {
            match find(i) {
                Some(f) => { i = f.to; if !edge || blank(&self.s[..f.from]) || blank(&self.s[f.to..]) { best = Some(f); } }
                None => i += 1,
            }
        }
        best
    }
}

/// The name (none when there is none) and the length in seconds (none when no length was found).
pub fn read(text: &str) -> (Option<String>, Option<f64>) {
    let own: Vec<char> = text.chars().collect();
    let t = Text { s: own.iter().map(|&c| plain(c)).collect() };
    let positive = |s: f64| (s >= 1.0).then(|| s.round_ties_even());
    let bare: String = t.s.iter().collect();
    let bare = bare.trim();
    if bare.is_empty() { return (None, None); }
    if bare.len() <= 3 && bare.bytes().all(|b| b.is_ascii_digit()) { return (None, positive(bare.parse::<f64>().unwrap_or(0.0) * 60.0)); }
    let found = t.last(|i| t.units(i), false).or_else(|| t.last(|i| t.clock(i), true)).or_else(|| t.last(|i| t.words(i), true));
    match found {
        Some(f) => {
            let (a, b): (String, String) = (own[..f.from].iter().collect(), own[f.to..].iter().collect());
            (tidy(&format!("{} {}", a.trim_end(), b.trim_start())), positive(f.seconds))
        }
        None => (tidy(text), None),
    }
}

/// Without "set a timer for", and without what stood between the name and the length.
fn tidy(name: &str) -> Option<String> {
    let own: Vec<char> = name.trim().chars().collect();
    let t = Text { s: own.iter().map(|&c| plain(c)).collect() };
    let mut i = ["set ", "start "].iter().find_map(|w| t.says(0, w)).unwrap_or(0);
    i = ["a ", "an "].iter().find_map(|w| t.says(i, w)).unwrap_or(i);
    let mut from = 0;
    if let Some(e) = t.says(i, "timer").filter(|&e| t.ends_word(e)) { from = t.says(e, " for").filter(|&e| t.ends_word(e)).unwrap_or(e); }
    let mut to = own.len();
    if to >= from + 5 && t.says(to - 5, "timer").is_some() && !t.before(to - 5).is_some_and(word) { to -= 5; }
    let s: String = own[from..to].iter().collect();
    let s = s.trim_matches([' ', ',', '،', ':', '-', '.']);
    (!s.is_empty()).then(|| s.to_string())
}

/// "5 min", "1 h 20 min", "30 sec".
pub fn text(seconds: f64) -> String {
    let s = seconds as u64;
    [(s / 3600, "h"), (s / 60 % 60, "min"), (s % 60, "sec")].iter().filter(|p| p.0 > 0).map(|p| format!("{} {}", p.0, p.1)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the C# island makes of the same words: the text, the name or -, the seconds or -.
    #[test]
    fn reads_like_the_other_island() {
        let mut wrong = Vec::new();
        for line in include_str!("length_cases.txt").lines() {
            let [said, name, secs] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let (n, s) = read(said);
            let got = (n.unwrap_or("-".into()), s.map_or("-".into(), |s| s.to_string()));
            if (got.0.as_str(), got.1.as_str()) != (name, secs) { wrong.push(format!("{said:?}: {got:?}, not {name:?} {secs}")); }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn lengths_in_words() { assert_eq!([text(300.0), text(4800.0), text(30.0), text(3661.0)], ["5 min", "1 h 20 min", "30 sec", "1 h 1 min 1 sec"]); }
}
