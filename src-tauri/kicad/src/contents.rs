//! What is in a library, in a few words for each symbol and footprint: enough to list them and to find one.

use crate::field::fields_in;
use crate::file::File;
use crate::file::Kind;
use crate::sexpr::{Fault, List, parse};
use crate::sheets::text_of;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    pub name: String,
    pub about: String,
    pub keywords: String,
    /// What its references begin with, such as R.
    pub reference: String,
    /// The one that it comes with, if it has one.
    pub footprint: String,
    /// Which others fit, such as `R_*`.
    pub filters: Vec<String>,
    pub datasheet: String,
    /// All others.
    pub fields: Vec<(String, String)>,
    /// Each number once.
    pub pins: usize,
    pub units: usize,
    /// It is for a net, such as GND.
    pub power: bool,
    /// And that is the net of its sheet alone.
    pub local: bool,
    /// The symbol in the same library that it is drawn as.
    pub like: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Footprint {
    pub name: String,
    pub about: String,
    pub tags: String,
    /// Each number once.
    pub pads: usize,
    /// "smd", "through_hole" or nothing.
    pub kind: String,
}

/// KiCad 10 can have several numbers at one pin: `[1,3-5]`.
pub(crate) fn numbers(said: &str) -> Vec<String> {
    let Some(inside) = said.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else { return vec![said.into()] };
    let split = |s: &str| {
        let digits = s.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        Some((s[..digits].to_string(), s[digits..].parse::<u32>().ok()?))
    };
    let mut all = Vec::new();
    for part in inside.split(',').map(str::trim) {
        let ends = part.split_once('-').and_then(|(a, b)| Some((split(a.trim())?, split(b.trim())?)));
        match ends {
            Some(((before, from), (_, to))) if from <= to && to - from < 10_000 => all.extend((from..=to).map(|n| format!("{before}{n}"))),
            _ => all.push(part.into()),
        }
    }
    all
}

fn symbol(list: &List) -> Option<Symbol> {
    let mut it = Symbol {
        name: list.atom(1)?.value().into(),
        like: text_of(list, "extends"),
        power: list.get("power").is_some(),
        local: text_of(list, "power").as_deref() == Some("local"),
        ..Symbol::default()
    };
    for (name, value) in fields_in(list) {
        match &*name {
            "Reference" => it.reference = value,
            "Footprint" => it.footprint = value,
            "Datasheet" => it.datasheet = if value == "~" { String::new() } else { value },
            "Description" | "ki_description" => it.about = value,
            "ki_keywords" => it.keywords = value,
            "ki_fp_filters" => it.filters = value.split_whitespace().map(Into::into).collect(),
            // That is its name, if it isn't for a net.
            "Value" => {}
            _ if value.is_empty() || name.starts_with("ki_") => {}
            _ => it.fields.push((name, value)),
        }
    }
    let (mut units, mut pins) = (HashSet::new(), HashSet::new());
    for unit in list.all("symbol") {
        // `R_1_2` is the second way to draw the first unit, and 0 is for all.
        let name = unit.atom(1).map(|a| a.value()).unwrap_or_default();
        units.extend(name.rsplit('_').nth(1).filter(|u| *u != "0").map(str::to_string));
        pins.extend(unit.all("pin").filter_map(|p| text_of(p, "number")).flat_map(|n| numbers(&n)));
    }
    (it.pins, it.units) = (pins.len(), units.len().max(1));
    Some(it)
}

/// The symbols in the files of a library, in their order. One that is drawn as another has what it doesn't say itself from there.
pub fn symbols<'a>(files: impl IntoIterator<Item = &'a File>) -> Vec<Symbol> {
    let pieces = files.into_iter().flat_map(|f| f.pieces());
    let mut all: Vec<Symbol> = pieces.filter(|p| p.trim_start().starts_with("(symbol")).filter_map(|p| symbol(&parse(p).ok()?)).collect();
    inherit(&mut all);
    all
}

/// For when the files of a library were read one by one.
pub fn inherit(all: &mut [Symbol]) {
    let by_name: HashMap<String, usize> = all.iter().enumerate().map(|(n, s)| (s.name.clone(), n)).collect();
    for n in 0..all.len() {
        // One that is drawn as itself in the end is a fault in the library.
        let (mut of, mut deep) = (n, 0);
        while let Some(next) = all[of].like.as_ref().and_then(|l| by_name.get(l)).filter(|_| deep < 20) {
            (of, deep) = (*next, deep + 1);
        }
        if of != n {
            let from = all[of].clone();
            let it = &mut all[n];
            (it.pins, it.units, it.power, it.local) = (from.pins, from.units, from.power, from.local);
            if it.filters.is_empty() {
                it.filters = from.filters;
            }
            for (own, its) in [
                (&mut it.reference, from.reference),
                (&mut it.about, from.about),
                (&mut it.keywords, from.keywords),
                (&mut it.datasheet, from.datasheet),
                (&mut it.footprint, from.footprint),
            ] {
                if own.is_empty() {
                    *own = its;
                }
            }
        }
    }
}

/// `name` is that of its file, which is the one that counts.
pub fn footprint(name: &str, text: &str) -> Result<Footprint, Fault> {
    let list = parse(text.trim_start_matches('\u{feff}'))?;
    if !Kind::Footprint.names().contains(&list.name()) {
        return Err(Fault::new(text, 0, "it isn't the kind of file that its name says"));
    }
    let numbers: HashSet<_> = list.all("pad").filter_map(|p| Some(p.atom(1)?.value())).filter(|n| !n.is_empty()).collect();
    let kind = list.get("attr").and_then(|a| a.atom(1)).map(|a| a.text).filter(|k| matches!(*k, "smd" | "through_hole")).unwrap_or_default();
    let text = |name| text_of(&list, name).unwrap_or_default();
    Ok(Footprint { name: name.into(), about: text("descr"), tags: text("tags"), pads: numbers.len(), kind: kind.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY: &str = r#"(kicad_symbol_lib (version 20251024)
	(symbol "TL072" (property "Reference" "U") (property "Value" "TL072") (property "Footprint" "") (property "Datasheet" "~")
		(property "Description" "Two op amps") (property "ki_keywords" "dual opamp") (property "ki_fp_filters" "SOIC*3.9x4.9mm* DIP*") (property "MPN" "TL072CDR")
		(symbol "TL072_1_1" (pin output line (number "1")) (pin input line (number "2")) (pin input line (number "3")))
		(symbol "TL072_2_1" (pin output line (number "7")))
		(symbol "TL072_3_1" (pin power_in line (number "[4,8-10]"))))
	(symbol "NE5532" (extends "TL072") (property "Reference" "U") (property "Value" "NE5532") (property "Description" "Two quiet op amps") (property "Datasheet" "http://x"))
	(symbol "GND" (power) (property "Reference" "\#PWR") (symbol "GND_1_1" (pin power_in line (number "1"))))
	(symbol "HERE" (power local) (property "Reference" "\#PWR") (symbol "HERE_1_1" (pin power_in line (number "1"))))
)"#;

    #[test]
    fn says_what_is_in_a_library_of_symbols() {
        let file = File::read(Kind::Symbols, LIBRARY.into()).unwrap();
        let all = symbols([&file]);
        let about = |s: &Symbol| (s.name.clone(), s.pins, s.units, s.about.clone());
        assert_eq!(
            all.iter().map(about).collect::<Vec<_>>(),
            [
                ("TL072".into(), 8, 3, "Two op amps".into()),
                ("NE5532".into(), 8, 3, "Two quiet op amps".into()),
                ("GND".into(), 1, 1, String::new()),
                ("HERE".into(), 1, 1, String::new())
            ]
        );
        assert_eq!(all[0].fields, [("MPN".to_string(), "TL072CDR".to_string())]);
        // It is drawn as the other, and says the rest itself as far as it does.
        assert_eq!((all[1].filters.as_slice(), &*all[1].keywords, &*all[1].datasheet, all[1].fields.len()), (all[0].filters.as_slice(), "dual opamp", "http://x", 0));
        assert_eq!(all[0].datasheet, "");
        assert_eq!(all.iter().map(|s| (s.power, s.local)).collect::<Vec<_>>(), [(false, false), (false, false), (true, false), (true, true)]);
    }

    #[test]
    fn says_what_a_footprint_is() {
        let text = r#"(footprint "R" (version 20260206) (descr "A resistor") (tags "r 0805") (attr smd exclude_from_bom) (pad "1" smd) (pad "1" smd) (pad "2" smd) (pad "" np_thru_hole))"#;
        assert_eq!(footprint("R_0805", text).unwrap(), Footprint { name: "R_0805".into(), about: "A resistor".into(), tags: "r 0805".into(), pads: 2, kind: "smd".into() });
        assert_eq!(footprint("R", "(footprint \"R\"\n(pad").unwrap_err().to_string(), "line 2: it ends in the middle");
        assert!(footprint("R", "(kicad_pcb)").is_err());
    }

    #[test]
    fn a_pin_can_stand_for_several() {
        assert_eq!(numbers("12"), ["12"]);
        assert_eq!(numbers("[1, 3-5,A7-A8]"), ["1", "3", "4", "5", "A7", "A8"]);
    }
}
