//! Finds patterns in words: the small part of regular expressions that `reader` needs, so that no library has to be added.
//! The first way that fits wins, as in .NET, whose patterns these are.

enum Node { One(char), Set(bool, Vec<(char, char)>, Vec<char>), Start, End, Group(Option<usize>, Vec<Vec<Node>>), Times(Box<Node>, usize, usize), Look(bool, bool, Vec<Vec<Node>>, usize) }
use Node::*;

pub struct Pattern { all: Vec<Vec<Node>>, names: Vec<String> }
/// How long the longest thing is that this can fit.
fn longest(ways: &[Vec<Node>]) -> usize { ways.iter().map(|w| w.iter().fold(0, |all: usize, n| all.saturating_add(long(n)))).max().unwrap_or(0) }
fn long(n: &Node) -> usize { match n { One(_) | Set(..) => 1, Group(_, ways) => longest(ways), Times(n, _, most) => long(n).saturating_mul(*most), _ => 0 } }

type Caught = Vec<(usize, usize, usize)>;

/// Where it was found, and its named parts.
pub struct Found { pub from: usize, pub to: usize, parts: Vec<(String, String)> }

impl Found {
    pub fn has(&self, name: &str) -> bool { self.parts.iter().any(|p| p.0 == name) }
    pub fn get(&self, name: &str) -> &str { self.parts.iter().rev().find(|p| p.0 == name).map_or("", |p| &p.1) }
}

fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' }
fn class(kind: char, c: char) -> bool { match kind { 'w' => word(c), 'd' => c.is_ascii_digit(), _ => c.is_whitespace() } }

fn fits(n: &Node, c: char) -> bool {
    match n {
        One(o) => *o == c,
        Set(not, spans, kinds) => *not != (spans.iter().any(|s| s.0 <= c && c <= s.1) || kinds.iter().any(|k| class(*k, c))),
        _ => false,
    }
}

type Then<'a> = &'a mut dyn FnMut(usize, &mut Caught) -> bool;

fn go(nodes: &[Node], s: &[char], i: usize, caught: &mut Caught, then: Then) -> bool {
    let Some((first, rest)) = nodes.split_first() else { return then(i, caught) };
    match first {
        One(_) | Set(..) => i < s.len() && fits(first, s[i]) && go(rest, s, i + 1, caught, then),
        Start => i == 0 && go(rest, s, i, caught, then),
        End => i == s.len() && go(rest, s, i, caught, then),
        Group(name, ways) => ways.iter().any(|way| {
            let had = caught.len();
            let ok = go(way, s, i, caught, &mut |j, c| {
                let had = c.len();
                if let Some(n) = name { c.push((*n, i, j)); }
                go(rest, s, j, c, then) || { c.truncate(had); false }
            });
            if !ok { caught.truncate(had); }
            ok
        }),
        Times(what, least, most) => again(what, *least, *most, rest, s, i, caught, then),
        Look(on, not, ways, reach) => {
            let had = caught.len();
            let there = ways.iter().any(|w| if *on { go(w, s, i, caught, &mut |_, _| true) } else { (i.saturating_sub(*reach)..=i).any(|j| go(w, s, j, caught, &mut |e, _| e == i)) });
            caught.truncate(had);
            there != *not && go(rest, s, i, caught, then)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn again(what: &Node, least: usize, most: usize, rest: &[Node], s: &[char], i: usize, caught: &mut Caught, then: Then) -> bool {
    if most > 0 && go(std::slice::from_ref(what), s, i, caught, &mut |j, c| j > i && again(what, least.saturating_sub(1), most - 1, rest, s, j, c, then)) { return true; }
    least == 0 && go(rest, s, i, caught, then)
}

impl Pattern {
    pub fn new(p: &str) -> Self {
        let p: Vec<char> = p.chars().collect();
        let (mut i, mut names) = (0, vec![]);
        let all = Self::ways(&p, &mut i, &mut names);
        debug_assert_eq!(i, p.len());
        Self { all, names }
    }

    fn ways(p: &[char], i: &mut usize, names: &mut Vec<String>) -> Vec<Vec<Node>> {
        let mut all = vec![vec![]];
        while *i < p.len() && p[*i] != ')' {
            let c = p[*i];
            *i += 1;
            let node = match c {
                '|' => { all.push(vec![]); continue; }
                '^' => Start,
                '$' => End,
                '\\' => { *i += 1; Self::kind(p[*i - 1]) }
                '[' => Self::set(p, i),
                '(' => {
                    let starts = |w: &str| p[*i..].iter().copied().take(w.len()).eq(w.chars());
                    let look = [("?=", true, false), ("?!", true, true), ("?<=", false, false), ("?<!", false, true)].into_iter().find(|l| starts(l.0));
                    let node = if let Some((w, on, not)) = look { *i += w.len(); let ways = Self::ways(p, i, names); let reach = longest(&ways); Look(on, not, ways, reach) }
                    else if starts("?:") { *i += 2; Group(None, Self::ways(p, i, names)) }
                    else {
                        let name: String = p[*i + 2..].iter().take_while(|c| **c != '>').collect(); // (?<name>
                        *i += name.chars().count() + 3;
                        let n = names.iter().position(|o| *o == name).unwrap_or_else(|| { names.push(name); names.len() - 1 });
                        Group(Some(n), Self::ways(p, i, names))
                    };
                    *i += 1; // the closing one
                    node
                }
                c => One(c),
            };
            let (least, most) = match p.get(*i) {
                Some('?') => (0, 1),
                Some('+') => (1, usize::MAX),
                Some('*') => (0, usize::MAX),
                Some('{') => { // {1,2}
                    let span: String = p[*i + 1..].iter().take_while(|c| **c != '}').collect();
                    *i += span.len() + 1;
                    let (a, b) = span.split_once(',').unwrap();
                    (a.parse().unwrap(), b.parse().unwrap())
                }
                _ => { all.last_mut().unwrap().push(node); continue; }
            };
            *i += 1;
            all.last_mut().unwrap().push(Times(Box::new(node), least, most));
        }
        all
    }

    fn kind(c: char) -> Node { if "wds".contains(c) { Set(false, vec![], vec![c]) } else { One(c) } }

    fn set(p: &[char], i: &mut usize) -> Node {
        let (mut spans, mut kinds) = (vec![], vec![]);
        while p[*i] != ']' {
            let c = p[*i];
            if c == '\\' { kinds.push(p[*i + 1]); *i += 2; } else if p[*i + 1] == '-' { spans.push((c, p[*i + 2])); *i += 3; } else { spans.push((c, c)); *i += 1; }
        }
        *i += 1;
        Set(false, spans, kinds)
    }

    /// The first place from `from` on.
    pub fn find(&self, s: &[char], from: usize) -> Option<Found> {
        (from..=s.len()).find_map(|i| self.all.iter().find_map(|way| {
            let (mut caught, mut out) = (vec![], None);
            go(way, s, i, &mut caught, &mut |to, c| { out = Some((to, c.clone())); true });
            out.map(|(to, c)| Found { from: i, to, parts: c.into_iter().map(|(n, a, b)| (self.names[n].clone(), s[a..b].iter().collect())).collect() })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn find(p: &str, s: &str) -> Option<(usize, usize)> { Pattern::new(p).find(&s.chars().collect::<Vec<_>>(), 0).map(|f| (f.from, f.to)) }

    #[test]
    fn finds_as_it_should() {
        assert_eq!(find(r"(?<!\w)in\s+\d+(?!\w)", "begin 5 in 12 x"), Some((8, 13)));
        assert_eq!(find(r"a|ab", "ab"), Some((0, 1)));
        assert_eq!(find(r"(?:a|ab)(?=$)", "ab"), Some((0, 2)));
        assert_eq!(find(r"\d{1,2}(?::(?<m>[0-5]\d))?", "at 17:30"), Some((3, 8)));
        assert_eq!(find(r"(?<=(?:day|every)\s+)x", "every  x"), Some((7, 8)));
        assert_eq!(find(r"[\w']$", "don't"), Some((4, 5)));
        assert_eq!(find(r"a+ab", "aaab"), Some((0, 4)));
        assert_eq!(find(r"q", "none"), None);
    }

    #[test]
    fn a_part_that_was_given_up_is_not_named() {
        let f = Pattern::new(r"(?:(?<a>x)y|(?<b>x)z)").find(&['x', 'z'], 0).unwrap();
        assert!(!f.has("a") && f.has("b") && f.get("b") == "x");
    }
}
