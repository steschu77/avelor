//! A CMap's code space and its codes' text: a font's `ToUnicode` map
//! (`bfchar`, `bfrange` with a start or a list), and a composite font's
//! embedded encoding, whose code space splits its strings into codes. A
//! range is kept as one; where definitions overlap, the last one wins.

use crate::budget::{Budget, Cost};
use crate::lexer::{Lexer, Token};
use crate::object::Object;

/// The most ranges a code space has: as many as one block may hold. Each
/// code shown is looked up in them.
const MAX_SPACE: usize = 100;

// ----------------------------------------------------------------------------
#[derive(Debug)]
enum Text {
    /// One code's text.
    One(String),
    /// UTF-16 units, the last counting up from the range's first code.
    Counted(Vec<u16>),
}

// ----------------------------------------------------------------------------
/// A `bfchar` or `bfrange` entry, its codes by `key`.
#[derive(Debug)]
struct Def {
    first: u64,
    last: u64,
    text: Text,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default)]
pub struct CMap {
    /// The code space: low and high code of a length in bytes.
    pub space: Vec<(u32, u32, usize)>,
    /// In the order written.
    defs: Vec<Def>,
    /// The codes defined, in disjoint runs by `key` (first, last, the last
    /// definition over them), sorted.
    runs: Vec<(u64, u64, usize)>,
}

// ----------------------------------------------------------------------------
fn code_of(bytes: &[u8]) -> (usize, u32) {
    let value = bytes.iter().take(4).fold(0u32, |v, &b| v << 8 | b as u32);
    (bytes.len().min(4), value)
}

// ----------------------------------------------------------------------------
/// A code's length, then its value: the codes of one length sort together.
fn key((len, value): (usize, u32)) -> u64 {
    (len as u64) << 32 | value as u64
}

// ----------------------------------------------------------------------------
/// UTF-16BE units; a single byte is Latin-1, which broken maps write.
fn units_of(bytes: &[u8]) -> Vec<u16> {
    if let [byte] = bytes {
        return vec![*byte as u16];
    }
    bytes
        .chunks(2)
        .map(|u| (u[0] as u16) << 8 | *u.get(1).unwrap_or(&0) as u16)
        .collect()
}

// ----------------------------------------------------------------------------
fn text_of(units: &[u16]) -> String {
    char::decode_utf16(units.iter().copied())
        .map(|c| c.unwrap_or('\u{FFFD}'))
        .collect()
}

impl CMap {
    // ------------------------------------------------------------------------
    /// The map in the stream's text `data`; what can't be read is skipped.
    /// Each definition is spent from `budget`, and reading stops past it.
    pub fn parse(data: &[u8], budget: &Budget) -> CMap {
        let mut cmap = CMap::default();
        let mut lexer = Lexer::new(data, 0);
        while !budget.over() {
            let Some(token) = lexer.next_token() else {
                break;
            };
            let Token::Keyword(word) = token else {
                continue;
            };
            match word {
                b"begincodespacerange" => {
                    while let Some([lo, hi]) = operands(&mut lexer) {
                        if let (Some(lo), Some(hi)) = (lo.as_str(), hi.as_str()) {
                            let ((len, lo), (_, hi)) = (code_of(lo), code_of(hi));
                            if cmap.space.len() < MAX_SPACE {
                                cmap.space.push((lo, hi, len));
                            }
                        }
                    }
                }
                b"beginbfchar" => {
                    while let Some([src, dst]) = operands(&mut lexer) {
                        let Some(src) = src.as_str() else {
                            continue;
                        };
                        let text = match dst {
                            Object::Str(dst) => text_of(&units_of(&dst)),
                            Object::Name(name) => match crate::encoding::glyph_text(&name) {
                                Some(text) => text,
                                None => continue,
                            },
                            _ => continue,
                        };
                        let code = key(code_of(src));
                        if !cmap.define(budget, code, code, Text::One(text)) {
                            break;
                        }
                    }
                }
                b"beginbfrange" => {
                    while let Some([lo, hi, dst]) = operands(&mut lexer) {
                        if !cmap.add_range(budget, &lo, &hi, &dst) {
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        cmap.runs = runs(&cmap.defs);
        cmap
    }

    // ------------------------------------------------------------------------
    /// False once the budget is spent.
    fn define(&mut self, budget: &Budget, first: u64, last: u64, text: Text) -> bool {
        self.defs.push(Def { first, last, text });
        budget.spend(Cost::Codes, 1)
    }

    // ------------------------------------------------------------------------
    /// False once the budget is spent.
    fn add_range(&mut self, budget: &Budget, lo: &Object, hi: &Object, dst: &Object) -> bool {
        let (Some(lo), Some(hi)) = (lo.as_str(), hi.as_str()) else {
            return true;
        };
        let ((len, lo), (_, hi)) = (code_of(lo), code_of(hi));
        let (first, last) = (key((len, lo)), key((len, hi)));
        if last < first {
            return true;
        }
        match dst {
            Object::Str(start) => {
                let units = units_of(start);
                units.is_empty() || self.define(budget, first, last, Text::Counted(units))
            }
            Object::Array(items) => (first..=last).zip(items).all(|(code, item)| {
                let Some(dst) = item.as_str() else {
                    return true;
                };
                self.define(budget, code, code, Text::One(text_of(&units_of(dst))))
            }),
            _ => true,
        }
    }

    // ------------------------------------------------------------------------
    /// The text of the code `code` of `len` bytes.
    pub fn get(&self, len: usize, code: u32) -> Option<String> {
        let code = key((len, code));
        let at = self.runs.partition_point(|&(_, last, _)| last < code);
        let &(first, _, def) = self.runs.get(at)?;
        if code < first {
            return None;
        }
        let def = &self.defs[def];
        Some(match &def.text {
            Text::One(text) => text.clone(),
            Text::Counted(units) => {
                let mut units = units.clone();
                if let Some(unit) = units.last_mut() {
                    *unit = unit.wrapping_add((code - def.first) as u16);
                }
                text_of(&units)
            }
        })
    }

    // ------------------------------------------------------------------------
    /// The length of the code at the start of `bytes`, by the code space;
    /// `None` if it has none or no range matches.
    pub fn code_len(&self, bytes: &[u8]) -> Option<usize> {
        self.space.iter().find_map(|&(lo, hi, len)| {
            let (_, value) = code_of(bytes.get(..len)?);
            (lo..=hi).contains(&value).then_some(len)
        })
    }
}

// ----------------------------------------------------------------------------
/// The next `N` objects before the block's `end…`.
fn operands<const N: usize>(lexer: &mut Lexer) -> Option<[Object; N]> {
    let mut items = Vec::with_capacity(N);
    for _ in 0..N {
        items.push(lexer.object()?);
    }
    items.try_into().ok()
}

// ----------------------------------------------------------------------------
/// `defs` as disjoint runs of codes, each with the last definition over it:
/// the codes are cut where a definition starts or ends, and each piece goes
/// to the newest definition that covers it.
fn runs(defs: &[Def]) -> Vec<(u64, u64, usize)> {
    let mut cuts: Vec<u64> = defs.iter().flat_map(|d| [d.first, d.last + 1]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let pieces = cuts.len().saturating_sub(1);
    let at = |code: u64| cuts.partition_point(|&c| c < code);
    let mut owner: Vec<Option<usize>> = vec![None; pieces];
    // From each piece, the next one no newer definition has taken.
    let mut open: Vec<usize> = (0..=pieces).collect();
    for (d, def) in defs.iter().enumerate().rev() {
        let end = at(def.last + 1);
        let mut i = next_open(&mut open, at(def.first));
        while i < end {
            owner[i] = Some(d);
            open[i] = i + 1;
            i = next_open(&mut open, i + 1);
        }
    }
    let mut runs: Vec<(u64, u64, usize)> = Vec::new();
    for (i, owner) in owner.into_iter().enumerate() {
        let Some(d) = owner else {
            continue;
        };
        let (first, last) = (cuts[i], cuts[i + 1] - 1);
        match runs.last_mut() {
            Some(run) if run.2 == d && run.1 + 1 == first => run.1 = last,
            _ => runs.push((first, last, d)),
        }
    }
    runs
}

// ----------------------------------------------------------------------------
/// The first piece from `i` not taken yet; the way there is shortened.
fn next_open(open: &mut [usize], mut i: usize) -> usize {
    while open[i] != i {
        open[i] = open[open[i]];
        i = open[i];
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn a_to_unicode_map_reads_chars_ranges_and_lists() {
        let text = b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
            1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
            2 beginbfchar <0003> <0020> <0011> <00660069> endbfchar\n\
            2 beginbfrange <0024> <0026> <0041> <0030> <0031> [<00E4> <D83DDE00>] endbfrange\n\
            endcmap CMapName currentdict /CMap defineresource pop end end";
        let cmap = CMap::parse(text, &Budget::default());
        let get = |len, code| cmap.get(len, code);
        assert_eq!(get(2, 0x03).as_deref(), Some(" "));
        assert_eq!(get(2, 0x11).as_deref(), Some("fi"));
        assert_eq!(get(2, 0x26).as_deref(), Some("C"));
        assert_eq!(get(2, 0x30).as_deref(), Some("\u{e4}"));
        assert_eq!(get(2, 0x31).as_deref(), Some("\u{1F600}"));
        assert_eq!(get(1, 0x03), None, "a code of another length");
        assert_eq!(cmap.code_len(&[0x00, 0x24]), Some(2));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn mixed_code_lengths_split_by_their_space() {
        let cmap = CMap::parse(
            b"2 begincodespacerange <00> <80> <8140> <FFFF> endcodespacerange",
            &Budget::default(),
        );
        assert_eq!(cmap.code_len(&[0x41, 0x81]), Some(1));
        assert_eq!(cmap.code_len(&[0x81, 0x40]), Some(2));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn ranges_stay_ranges_and_the_last_definition_wins() {
        let text = b"1 beginbfrange <0000> <FFFF> <0041> endbfrange\n\
            1 beginbfchar <0002> <0078> endbfchar\n\
            1 beginbfrange <0001> <0003> <0061> endbfrange\n\
            1 beginbfchar <0003> <007A> endbfchar";
        let budget = Budget::default();
        let cmap = CMap::parse(text, &budget);
        let get = |code| cmap.get(2, code);
        let texts: Vec<_> = (0..6).map(get).collect();
        assert_eq!(
            texts,
            ["A", "a", "b", "z", "E", "F"].map(|t| Some(t.into()))
        );
        assert_eq!(get(0x1000).as_deref(), Some("\u{1041}"));
        assert_eq!(cmap.defs.len(), 4, "one definition per range");

        let budget = Budget::new([usize::MAX, usize::MAX, 2]);
        let cmap = CMap::parse(text, &budget);
        assert!(budget.over());
        assert_eq!(cmap.defs.len(), 3, "reading stops past the budget");
    }
}
