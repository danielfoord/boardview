//! Finds symbols and footprints by what somebody types.

use crate::index::{Contents, Library};
use crate::libraries::Listed;
use kicad::fits;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// One part as it is searched: everything in small letters.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    name: String,
    keywords: String,
    about: String,
    /// Its fields, the footprint and what fits.
    rest: String,
    /// Or pads.
    pins: usize,
    /// It is for a net.
    power: bool,
}

impl Words {
    pub fn of(contents: &Contents) -> Vec<Words> {
        match contents {
            Contents::Symbols(all) => {
                let rest = |s: &kicad::Symbol| [s.fields.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(" "), s.footprint.clone(), s.filters.join(" ")].join(" ");
                all.iter()
                    .map(|s| Words {
                        name: s.name.to_lowercase(),
                        keywords: s.keywords.to_lowercase(),
                        about: s.about.to_lowercase(),
                        rest: rest(s).to_lowercase(),
                        pins: s.pins,
                        power: s.power,
                    })
                    .collect()
            }
            Contents::Footprints(all) => all
                .iter()
                .map(|f| Words { name: f.name.to_lowercase(), keywords: f.tags.to_lowercase(), about: f.about.to_lowercase(), rest: f.kind.clone(), pins: f.pads, power: false })
                .collect(),
        }
    }
}

/// What was typed: words, and how many pins if it says so, as in `8 pins`, `8-pin` or `pins:8`.
#[derive(Debug, Default, PartialEq)]
struct Query {
    words: Vec<String>,
    pins: Option<usize>,
}

fn query(typed: &str) -> Query {
    let typed = typed.to_lowercase();
    let mut all = Query::default();
    let is_pins = |w: &str| matches!(w, "pin" | "pins" | "pad" | "pads");
    for word in typed.split_whitespace() {
        let digits = word.len() - word.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (number, unit) = word.split_at(digits);
        let asked = word.split_once(':').filter(|(w, _)| is_pins(w)).and_then(|(_, n)| n.parse().ok());
        if let Some(n) = asked.or_else(|| number.parse().ok().filter(|_| is_pins(unit.trim_start_matches('-')))) {
            all.pins = Some(n);
        } else if is_pins(word) && all.words.last().is_some_and(|w| w.parse::<usize>().is_ok()) {
            all.pins = all.words.pop().and_then(|w| w.parse().ok());
        } else {
            all.words.push(word.into());
        }
    }
    all
}

/// How well a word goes with a text: all of a word in it, the beginning of one, or a part. 0 if it isn't there.
fn within(text: &str, word: &str, [whole, begins, part]: [i32; 3]) -> i32 {
    let mut best = 0;
    for (at, _) in text.match_indices(word) {
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        let (before, after) = (edge(text[..at].chars().next_back()), edge(text[at + word.len()..].chars().next()));
        best = best.max(if before && after {
            whole
        } else if before {
            begins
        } else {
            part
        });
        if best == whole {
            break;
        }
    }
    best
}

/// How well it goes with what was typed, or none if one of the words isn't there at all.
fn score(it: &Words, library: &str, all: &Query) -> Option<i32> {
    if all.pins.is_some_and(|n| n != it.pins) {
        return None;
    }
    let mut sum = 0;
    for word in &all.words {
        let name = if it.name == *word {
            120
        } else if let Some((lib, name)) = word.split_once(':') {
            if library == lib && it.name == name {
                200
            } else if library == lib && it.name.starts_with(name) {
                100
            } else {
                0
            }
        } else if let Some(rest) = it.name.strip_prefix(word.as_str()) {
            // `R_Small` is an R, and `RFID` isn't.
            if rest.starts_with(char::is_alphanumeric) { 70 } else { 90 }
        } else {
            within(&it.name, word, [60, 45, 25])
        };
        let best = [name, within(&it.keywords, word, [42, 28, 12]), within(&it.about, word, [34, 22, 9]), within(&it.rest, word, [14, 10, 5]), within(library, word, [16, 12, 4])]
            .into_iter()
            .max();
        sum += best.filter(|s| *s > 0)?;
    }
    Some(sum)
}

/// What fits a symbol, or only the symbols that are for a net.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub filters: Vec<String>,
    pub pins: usize,
    pub power: bool,
}

/// A part in the list.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    pub library: String,
    pub name: String,
    pub about: String,
    /// Or pads.
    pub pins: usize,
    /// "smd" or "through_hole" for a footprint. "global" or "local" for a symbol that is for a net.
    pub kind: String,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Result {
    pub parts: Vec<Found>,
    /// Of all that there are.
    pub total: usize,
}

pub fn found(library: &str, contents: &Contents, n: usize) -> Found {
    let (name, about, pins, kind) = match contents {
        Contents::Symbols(all) => {
            let kind = if all[n].local {
                "local"
            } else if all[n].power {
                "global"
            } else {
                ""
            };
            (&all[n].name, &all[n].about, all[n].pins, kind.into())
        }
        Contents::Footprints(all) => (&all[n].name, &all[n].about, all[n].pads, all[n].kind.clone()),
    };
    Found { library: library.into(), name: name.clone(), about: about.clone(), pins, kind }
}

/// The best ones first, at most `most`.
pub fn find(libraries: &[(Listed, Arc<Library>)], typed: &str, wanted: Option<&Wanted>, most: usize) -> Result {
    let all = query(typed);
    let mut hits: Vec<(i32, usize, usize, usize)> = Vec::new();
    for (l, (listed, library)) in libraries.iter().enumerate() {
        let lower = listed.name.to_lowercase();
        // What is common is in KiCad's own two, and the user's own count before KiCad's.
        let own = match (&*listed.group, &*listed.name) {
            ("project", _) => 20,
            ("user", _) => 10,
            (_, "Device" | "power") => 8,
            _ => 0,
        };
        for (n, it) in library.words().iter().enumerate() {
            if let Some(w) = wanted {
                let name = || found(&listed.name, &library.contents, n).name;
                if (w.power && !it.power) || (w.pins > 0 && it.pins != w.pins) || (!w.filters.is_empty() && !fits(&w.filters, &listed.name, &name())) {
                    continue;
                }
            }
            if let Some(s) = score(it, &lower, &all) {
                hits.push((s + own, it.name.len(), l, n));
            }
        }
    }
    let total = hits.len();
    let name = |h: &(i32, usize, usize, usize)| &libraries[h.2].1.words()[h.3].name;
    // Of those that are as good, the short names are the plain parts. Without words it is the order of the libraries.
    let order = |a: &(i32, usize, usize, usize), b: &(i32, usize, usize, usize)| {
        let plain = if all.words.is_empty() { a.2.cmp(&b.2) } else { b.0.cmp(&a.0).then(a.1.cmp(&b.1)) };
        plain.then_with(|| name(a).cmp(name(b))).then(a.2.cmp(&b.2))
    };
    if hits.len() > most {
        hits.select_nth_unstable_by(most, order);
        hits.truncate(most);
    }
    hits.sort_unstable_by(order);
    Result { parts: hits.into_iter().map(|(_, _, l, n)| found(&libraries[l].0.name, &libraries[l].1.contents, n)).collect(), total }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::What;
    use kicad::{Footprint, Symbol};

    fn symbol(name: &str, about: &str, keywords: &str, pins: usize) -> Symbol {
        Symbol { name: name.into(), about: about.into(), keywords: keywords.into(), pins, ..Symbol::default() }
    }

    fn library(name: &str, group: &str, contents: Contents) -> (Listed, Arc<Library>) {
        (Listed::of(name, group, if matches!(contents, Contents::Symbols(_)) { What::Symbols } else { What::Footprints }), Arc::new(Library::of(contents)))
    }

    fn all() -> Vec<(Listed, Arc<Library>)> {
        vec![
            library("lamp", "project", Contents::Symbols(vec![symbol("BUF2", "Two buffers", "driver logic", 6)])),
            library(
                "Amplifier_Operational",
                "KiCad",
                Contents::Symbols(vec![
                    symbol("LM358", "Low-Power, Dual Operational Amplifiers, DIP-8/SOIC-8", "dual opamp", 8),
                    symbol("LM358_DFN", "Dual Operational Amplifiers, DFN-8", "dual opamp", 9),
                    Symbol { fields: vec![("MPN".into(), "TLV-9061".into())], ..symbol("TL071", "Single op amp", "single opamp", 8) },
                ]),
            ),
            library(
                "Device",
                "KiCad",
                Contents::Symbols(vec![
                    symbol("R_Small", "Resistor, small symbol", "R resistor", 2),
                    symbol("R", "Resistor", "R res resistor", 2),
                    symbol("C", "Unpolarized capacitor", "cap capacitor", 2),
                    symbol("RFID", "Reader", "", 2),
                ]),
            ),
        ]
    }

    fn names(typed: &str) -> Vec<String> {
        find(&all(), typed, None, 10).parts.into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn the_best_is_first_and_every_word_has_to_be_there() {
        assert_eq!(names("r")[..3], ["R", "R_Small", "RFID"]);
        assert_eq!(names("resistor"), ["R", "R_Small"]);
        assert_eq!(names("cap"), ["C"]);
        assert_eq!(names("lm358"), ["LM358", "LM358_DFN"]);
        assert_eq!(names("dual op"), ["LM358", "LM358_DFN"]);
        assert_eq!(names("small resis"), ["R_Small"]);
        assert_eq!(names("tlv-9061"), ["TL071"], "in a field");
        assert_eq!(names("device:r")[0], "R");
        assert_eq!(names("resistor dual"), Vec::<String>::new());
    }

    #[test]
    fn the_number_of_pins_can_be_typed_too() {
        for typed in ["opamp 8 pins", "8-pin opamp", "opamp pins:8", "8pin opamp"] {
            assert_eq!(names(typed), ["LM358", "TL071"], "{typed}");
        }
        assert_eq!(query("10 uF"), Query { words: vec!["10".into(), "uf".into()], pins: None });
    }

    #[test]
    fn only_so_many_are_given_and_all_are_counted() {
        let found = find(&all(), "", None, 2);
        assert_eq!((found.total, found.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>()), (8, vec!["BUF2", "LM358"]));
    }

    #[test]
    fn only_symbols_for_a_net_are_found_when_those_are_wanted() {
        let net = |name: &str, local| Symbol { power: true, local, ..symbol(name, "Power symbol", "", 1) };
        let mut all = all();
        all.push(library("power", "KiCad", Contents::Symbols(vec![net("GND", false), net("GND_Sheet", true), net("+3V3", false)])));
        let wanted = Wanted { power: true, ..Wanted::default() };
        let found = |typed: &str| {
            let found = find(&all, typed, Some(&wanted), 9);
            (found.total, found.parts.into_iter().map(|p| (p.name, p.kind)).collect::<Vec<_>>())
        };
        let (global, local) = (|n: &str| (n.to_string(), "global".to_string()), |n: &str| (n.to_string(), "local".to_string()));
        assert_eq!(found(""), (3, vec![global("+3V3"), global("GND"), local("GND_Sheet")]));
        assert_eq!(found("gnd"), (2, vec![global("GND"), local("GND_Sheet")]));
        assert_eq!(found("resistor"), (0, vec![]));
        // All are found without it, and an ordinary one isn't for a net.
        assert_eq!(find(&all, "gnd", None, 9).total, 2);
        assert_eq!(find(&all, "device:r", None, 1).parts[0].kind, "");
    }

    #[test]
    fn footprints_are_those_that_a_symbol_asks_for() {
        let print = |name: &str, pads| Footprint { name: name.into(), pads, ..Footprint::default() };
        let all = [library("Resistor_SMD", "KiCad", Contents::Footprints(vec![print("R_0805", 2), print("R_Array", 8), print("C_0805", 2)]))];
        let names = |filters: &[&str], pins| {
            let wanted = Wanted { filters: filters.iter().map(|f| f.to_string()).collect(), pins, power: false };
            find(&all, "", Some(&wanted), 9).parts.into_iter().map(|p| p.name).collect::<Vec<_>>()
        };
        assert_eq!(names(&["R_*"], 2), ["R_0805"]);
        assert_eq!(names(&["r_*"], 0), ["R_0805", "R_Array"]);
        assert_eq!(names(&["Resistor*:*0805"], 2), ["C_0805", "R_0805"]);
        assert_eq!(names(&[], 2), ["C_0805", "R_0805"]);
    }
}
