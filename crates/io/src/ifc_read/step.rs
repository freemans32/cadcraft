//! The text of a STEP file (ISO 10303-21): its entities found once, the arguments of one read when it is asked for.

use std::cell::Cell;
use std::collections::HashMap;

/// Lists within lists deeper than this are not read.
const MAX_NESTING: usize = 16;
/// How many times over a file may be read through its references: past it, they turn in circles.
const MAX_TIMES: usize = 200;
/// The most bytes read again and again in a large file, whatever its size.
const MAX_AGAIN: usize = 1 << 30;

/// An argument of an entity.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    /// `$` or `*`.
    None,
    Ref(u64),
    Num(f64),
    Text(String),
    /// `.NAME.`
    Enum(String),
    /// Also what a typed value (`IFCLENGTHMEASURE(2.)`) holds.
    List(Vec<Val>),
}

impl Val {
    pub fn id(&self) -> Option<u64> {
        if let Val::Ref(n) = self { Some(*n) } else { None }
    }

    pub fn num(&self) -> Option<f64> {
        match self {
            Val::Num(v) => Some(*v),
            Val::List(l) if l.len() == 1 => l.first().and_then(Val::num),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Val::Text(t) => Some(t.trim()).filter(|t| !t.is_empty()),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Val] {
        if let Val::List(l) = self { l } else { &[] }
    }

    pub fn ids(&self) -> Vec<u64> {
        self.list().iter().filter_map(Val::id).collect()
    }
}

/// The entities of a file: where each one's name and arguments are.
pub struct Step<'a> {
    bytes: &'a [u8],
    at: HashMap<u64, (String, usize)>,
    by_type: HashMap<String, Vec<u64>>,
    /// The bytes [`Step::args`] may still go through.
    left: Cell<usize>,
}

/// The end of the quoted text that starts at `i`.
fn after_text(b: &[u8], mut i: usize) -> usize {
    i += 1;
    while let Some(c) = b.get(i) {
        i += 1;
        if *c == b'\'' {
            if b.get(i) == Some(&b'\'') {
                i += 1;
            } else {
                break;
            }
        }
    }
    i
}

/// Past the blanks and the comments at `i`.
fn after_blank(b: &[u8], mut i: usize) -> usize {
    loop {
        while b.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        if b.get(i) == Some(&b'/') && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i < b.len() && !(b.get(i) == Some(&b'*') && b.get(i + 1) == Some(&b'/')) {
                i += 1;
            }
            i += 2;
        } else {
            return i;
        }
    }
}

fn number_at(b: &[u8], mut i: usize) -> (Option<u64>, usize) {
    let from = i;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    (b.get(from..i).and_then(|d| std::str::from_utf8(d).ok()).and_then(|d| d.parse().ok()), i)
}

impl<'a> Step<'a> {
    /// Whether `bytes` look like a STEP file.
    pub fn is_step(bytes: &[u8]) -> bool {
        bytes.get(..200.min(bytes.len())).is_some_and(|h| h.windows(12).any(|w| w == b"ISO-10303-21"))
    }

    pub fn new(bytes: &'a [u8]) -> Step<'a> {
        let (mut at, mut by_type) = (HashMap::new(), HashMap::<String, Vec<u64>>::new());
        let mut i = 0;
        while i < bytes.len() {
            i = after_blank(bytes, i);
            if bytes.get(i) == Some(&b'#')
                && let (Some(id), j) = number_at(bytes, i + 1)
                && let j = after_blank(bytes, j)
                && bytes.get(j) == Some(&b'=')
            {
                let from = after_blank(bytes, j + 1);
                let mut to = from;
                while bytes.get(to).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                    to += 1;
                }
                let name = bytes.get(from..to).map(|n| String::from_utf8_lossy(n).to_ascii_uppercase()).unwrap_or_default();
                by_type.entry(name.clone()).or_default().push(id);
                at.insert(id, (name, after_blank(bytes, to)));
                i = to;
            }
            // To the end of the statement.
            while let Some(c) = bytes.get(i) {
                match c {
                    b'\'' => i = after_text(bytes, i),
                    b';' => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
        }
        Step {
            bytes,
            at,
            by_type,
            left: Cell::new(bytes.len().saturating_mul(MAX_TIMES).min(bytes.len().saturating_mul(4).saturating_add(MAX_AGAIN))),
        }
    }

    pub fn kind(&self, id: u64) -> &str {
        self.at.get(&id).map_or("", |a| a.0.as_str())
    }

    /// The entities of a type, in the order of the file.
    pub fn all(&self, kind: &str) -> &[u64] {
        self.by_type.get(kind).map_or(&[], Vec::as_slice)
    }

    /// Each type with its entities.
    pub fn kinds(&self) -> impl Iterator<Item = (&str, &[u64])> {
        self.by_type.iter().map(|(k, ids)| (k.as_str(), ids.as_slice()))
    }

    pub fn args(&self, id: u64) -> Vec<Val> {
        match self.at.get(&id).filter(|a| self.bytes.get(a.1) == Some(&b'(')) {
            Some((_, from)) if self.left.get() > 0 => {
                let (values, to) = self.values(from + 1, 0);
                self.left.set(self.left.get().saturating_sub(to - from));
                values
            }
            _ => Vec::new(),
        }
    }

    /// Whether the file was read through as many times as is allowed, so not to its end.
    pub fn exhausted(&self) -> bool {
        self.left.get() == 0
    }

    /// The values from `i` to the bracket that closes them, and what follows it.
    fn values(&self, mut i: usize, depth: usize) -> (Vec<Val>, usize) {
        let b = self.bytes;
        let mut out = Vec::new();
        loop {
            i = after_blank(b, i);
            let Some(c) = b.get(i).copied() else { return (out, i) };
            match c {
                b')' => return (out, i + 1),
                b';' => return (out, i),
                b',' => i += 1,
                b'(' => {
                    if depth >= MAX_NESTING {
                        return (out, b.len());
                    }
                    let (l, next) = self.values(i + 1, depth + 1);
                    out.push(Val::List(l));
                    i = next;
                }
                b'#' => {
                    let (id, next) = number_at(b, i + 1);
                    out.push(id.map_or(Val::None, Val::Ref));
                    i = next;
                }
                b'\'' => {
                    let next = after_text(b, i);
                    out.push(Val::Text(b.get(i + 1..next.saturating_sub(1)).map(decoded).unwrap_or_default()));
                    i = next;
                }
                b'.' if b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) => {
                    let from = i + 1;
                    i = from;
                    while b.get(i).is_some_and(|c| *c != b'.' && *c != b')' && *c != b',') {
                        i += 1;
                    }
                    out.push(Val::Enum(b.get(from..i).map(|t| String::from_utf8_lossy(t).to_ascii_uppercase()).unwrap_or_default()));
                    i += usize::from(b.get(i) == Some(&b'.'));
                }
                _ => {
                    let from = i;
                    while b.get(i).is_some_and(|c| !matches!(c, b',' | b')' | b'(' | b';' | b'\'') && !c.is_ascii_whitespace()) {
                        i += 1;
                    }
                    let word = b.get(from..i).and_then(|t| std::str::from_utf8(t).ok()).unwrap_or_default();
                    // The name of a typed value: its brackets follow, read as a list.
                    if b.get(i) != Some(&b'(') {
                        out.push(word.parse::<f64>().ok().filter(|v| v.is_finite()).map_or(Val::None, Val::Num));
                    }
                    i = i.max(from + 1);
                }
            }
        }
    }
}

/// The text of a string: `''`, `\X2\…\X0\` (UTF-16), `\X\hh` and `\S\c` (Latin 1) as the characters they stand for.
fn decoded(raw: &[u8]) -> String {
    let t = String::from_utf8_lossy(raw).replace("''", "'");
    let mut out = String::with_capacity(t.len());
    let mut rest = t.as_str();
    while let Some(k) = rest.find('\\') {
        out.push_str(rest.get(..k).unwrap_or_default());
        rest = rest.get(k..).unwrap_or_default();
        if let Some((hex, after)) = rest.strip_prefix("\\X2\\").and_then(|r| r.split_once("\\X0\\")) {
            let units: Vec<u16> = hex.as_bytes().chunks(4).filter_map(|c| u16::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
            out.push_str(&String::from_utf16_lossy(&units));
            rest = after;
        } else if let Some(c) = rest.strip_prefix("\\X\\").and_then(|r| r.get(..2)).and_then(|h| u8::from_str_radix(h, 16).ok()) {
            out.push(char::from(c));
            rest = rest.get(5..).unwrap_or_default();
        } else if let Some(c) = rest.strip_prefix("\\S\\").and_then(|r| r.chars().next()).filter(char::is_ascii) {
            out.push(char::from(c as u8 | 0x80));
            rest = rest.get(4..).unwrap_or_default();
        } else {
            rest = rest.strip_prefix("\\\\").inspect(|_| out.push('\\')).or_else(|| rest.get(1..)).unwrap_or_default();
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_whatever_its_layout_and_its_texts() {
        let file = b"ISO-10303-21;\nHEADER;\nFILE_NAME('a;#9=X(1);');ENDSEC;\nDATA;\n#1 = IFCA('it''s; \\X2\\00E9\\X0\\t\\X\\E9',$,*,.T.,(#2,#3),\n  IFCLENGTHMEASURE(2.5),-1.E-3);/* #7=IFCC(); */#2=IFCB();#2x;\n#4=IFCA((((";
        let s = Step::new(file);
        assert!(Step::is_step(file) && s.all("IFCA") == [1, 4] && s.all("IFCC").is_empty() && s.kind(9).is_empty());
        let a = s.args(1);
        assert_eq!(a[0].text(), Some("it's; été"));
        assert_eq!((a[1].clone(), a[3].clone(), a[4].ids()), (Val::None, Val::Enum("T".into()), vec![2, 3]));
        assert_eq!((a[5].num(), a[6].num(), a.len()), (Some(2.5), Some(-0.001), 7));
        assert!(s.args(2).is_empty() && s.args(77).is_empty());
        let _ = s.args(4);
    }
}
