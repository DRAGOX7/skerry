//! A box to type in, one line or many. Only what it holds and where the caret is; Fonts and the page draw it.

#[derive(Default, Clone)]
pub struct Field {
    pub text: Vec<u16>,
    pub caret: usize,
    /// The other end of what is selected.
    pub mark: usize,
    pub typing: bool,
    /// The caret blinks.
    pub lit: bool,
    /// How many letters fit; 0: the usual number.
    pub most: usize,
    /// Enter begins a new line.
    pub lines: bool,
    /// What was there before, and what was taken back.
    past: Vec<(Vec<u16>, usize)>,
    back: Vec<(Vec<u16>, usize)>,
    /// Where the caret would be if you go on typing: one word is taken back at once.
    goes_on: usize,
}

const MOST: usize = 80;
/// How many steps can be taken back.
const STEPS: usize = 40;
const RUBS: usize = usize::MAX;
fn tail(c: u16) -> bool { (0xDC00..0xE000).contains(&c) } // the second half of a character outside the first 65536
fn space(c: u16) -> bool { c == 32 || c == 0xA0 || c == 10 }

impl Field {
    pub fn sized(most: usize, lines: bool) -> Self { Self { most, lines, ..Default::default() } }

    pub fn string(&self) -> String { String::from_utf16_lossy(&self.text) }
    pub fn clear(&mut self) { self.text.clear(); (self.caret, self.mark) = (0, 0); self.forget(); }
    pub fn selected(&self) -> std::ops::Range<usize> { self.caret.min(self.mark)..self.caret.max(self.mark) }
    pub fn all(&mut self) { (self.mark, self.caret) = (0, self.text.len()); }

    pub fn put(&mut self, new: &[u16]) {
        let at = self.selected();
        let most = if self.most == 0 { MOST } else { self.most };
        let room = most + at.len() - self.text.len().min(most + at.len());
        let mut new: Vec<u16> = new.iter().copied().filter(|&c| c >= 32 && c != 127 || c == 10 && self.lines).take(room).collect();
        if new.is_empty() && at.is_empty() { return; }
        // letters of one word are taken back together
        let word = new.len() == 1 && !space(new[0]) && at.is_empty() && self.goes_on == at.start + 1;
        let rubs = new.is_empty() && at.len() == 1; // and so are letters erased one by one
        if !word && !(rubs && self.goes_on == RUBS) { self.keep(); }
        self.goes_on = if rubs { RUBS } else if new.len() == 1 { at.start + 2 } else { 0 };
        self.back.clear();
        if new.last().is_some_and(|c| (0xD800..0xDC00).contains(c)) && new.len() > 1 { new.pop(); }
        self.caret = at.start + new.len();
        self.mark = self.caret;
        self.text.splice(at, new);
    }

    fn keep(&mut self) {
        if self.past.len() >= STEPS { self.past.remove(0); }
        self.past.push((self.text.clone(), self.caret));
    }

    /// Takes the last change back, or does it again.
    pub fn undo(&mut self, again: bool) {
        let from = if again { &mut self.back } else { &mut self.past };
        let Some((text, caret)) = from.pop() else { return };
        let old = (std::mem::replace(&mut self.text, text), self.caret);
        if again { self.past.push(old) } else { self.back.push(old) }
        (self.caret, self.mark, self.goes_on) = (caret, caret, 0);
    }

    /// Other words, which cannot be taken back.
    pub fn fill(&mut self, text: &str) {
        let text: Vec<u16> = text.encode_utf16().filter(|c| *c != 13).collect();
        self.clear();
        self.put(&text);
        self.forget();
    }

    fn forget(&mut self) { (self.past, self.back, self.goes_on) = (vec![], vec![], 0); }

    /// One place on, or one word.
    pub fn step(&self, on: bool, word: bool) -> usize {
        let (t, mut i) = (&self.text, self.caret);
        if on {
            if i < t.len() { i += 1; }
            while i < t.len() && (tail(t[i]) || word && (!space(t[i - 1]) || space(t[i]))) { i += 1; }
        } else {
            i = i.saturating_sub(1);
            while i > 0 && (tail(t[i]) || word && (space(t[i]) || !space(t[i - 1]))) { i -= 1; }
        }
        i
    }

    pub fn go(&mut self, to: usize, select: bool) { self.caret = to.min(self.text.len()); if !select { self.mark = self.caret; } }

    pub fn erase(&mut self, on: bool, word: bool) {
        if self.selected().is_empty() { self.mark = self.step(on, word); }
        self.put(&[]);
    }
}

/// Written from right to left: decided by its first letter.
pub fn leftwards(s: &[u16]) -> bool {
    for c in char::decode_utf16(s.iter().copied()).flatten() {
        if matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFC) { return true; }
        if c.is_alphabetic() { return false; }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(s: &str) -> Vec<u16> { s.encode_utf16().collect() }

    #[test]
    fn typing_and_erasing() {
        let mut f = Field::default();
        f.put(&w("Tea 5 min"));
        f.erase(false, false);
        assert_eq!((f.string().as_str(), f.caret), ("Tea 5 mi", 8));
        f.erase(false, true);
        assert_eq!(f.string(), "Tea 5 ");
        f.go(0, false);
        assert_eq!((f.step(true, true), f.step(false, true)), (4, 0));
        f.erase(true, true);
        assert_eq!(f.string(), "5 ");
        f.all();
        f.put(&w("x\t\r😀"));
        assert_eq!((f.string().as_str(), f.caret), ("x😀", 3));
        f.erase(false, false);
        assert_eq!(f.string(), "x");
    }

    #[test]
    fn changes_can_be_taken_back() {
        let mut f = Field { lines: true, most: 100, ..Default::default() };
        for c in w("one two") { f.put(&[c]); }
        f.put(&[10]);
        f.put(&w("a\r\nb"));
        assert_eq!(f.string(), "one two\na\nb");
        f.undo(false);
        f.undo(false);
        assert_eq!(f.string(), "one two");
        f.undo(false);
        assert_eq!(f.string(), "one");
        f.undo(true);
        assert_eq!((f.string().as_str(), f.caret), ("one two", 7));
        f.all();
        f.put(&w("x"));
        f.undo(true); // nothing to do again after a change
        assert_eq!(f.string(), "x");
        f.undo(false);
        assert_eq!(f.string(), "one two");
        for _ in 0..9 { f.undo(false); }
        assert_eq!(f.string(), "");
    }

    #[test]
    fn no_more_than_fits() {
        let mut f = Field::default();
        f.put(&w(&"a".repeat(100)));
        f.put(&w("b"));
        assert_eq!(f.text.len(), 80);
        f.all();
        f.put(&w(&"c".repeat(100)));
        assert_eq!(f.string(), "c".repeat(80));
    }

    #[test]
    fn which_way_it_runs() { assert_eq!([leftwards(&w("5 شاي")), leftwards(&w("Tea شاي")), leftwards(&w("5"))], [true, false, false]); }
}
