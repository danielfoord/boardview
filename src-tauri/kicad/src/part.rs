//! A symbol or a footprint out of a library, as text to paste: as KiCad puts it on a sheet or a board.

use crate::act::name as kind_of;
use crate::arrange::arrange;
use crate::file::{File, Kind, LookOnly};
use crate::layout::{quote, tidy};
use crate::place::{Changes, millimetres, point, value};
use crate::project::Refused;
use crate::sexpr::{List, parse};
use crate::text::Text;
use std::collections::{HashMap, HashSet};

/// A symbol can be drawn as another, which is drawn as another.
const DEEPEST: usize = 20;
/// Those that every part has, in KiCad's order.
const ALWAYS: [&str; 5] = ["Reference", "Value", "Footprint", "Datasheet", "Description"];

fn wrong(why: impl Into<String>) -> Refused {
    Refused::Missing(why.into())
}
fn broken(name: &str) -> impl Fn(crate::Fault) -> Refused {
    move |e| wrong(format!("{name} can't be read: {e}."))
}

pub(crate) fn can_use(file: &File) -> Result<(), Refused> {
    match file.look_only() {
        None => Ok(()),
        Some(LookOnly::Older) => Err(wrong("Its library was saved by a KiCad before version 10. Open it in KiCad 10 and save it there to use it here.")),
        Some(_) => Err(wrong("Its library was saved by a newer KiCad than BoardView knows.")),
    }
}

fn called<'l>(list: &'l List, n: usize) -> std::borrow::Cow<'l, str> {
    list.atom(n).map(|a| a.value()).unwrap_or_default()
}

/// The name of a field, and where its value is. A private one has that word before its name.
fn field<'l, 'a>(property: &'l List<'a>) -> Option<(&'l crate::Atom<'a>, &'l crate::Atom<'a>)> {
    let first = if property.atom(1)?.text == "private" { 2 } else { 1 };
    Some((property.atom(first)?, property.atom(first + 1)?))
}

/// The symbol with what it has from the one that it is drawn as.
pub fn on_base(base: &Text, child: &Text) -> Result<Text, Refused> {
    let (old, own) = (parse(base).map_err(broken("A symbol"))?, parse(child).map_err(broken("A symbol"))?);
    let (was, name) = (called(&old, 1), called(&own, 1));
    let mut new = Changes::default();
    if let Some(a) = old.atom(1) {
        new.atom(a, quote(&name));
    }
    for unit in old.all("symbol") {
        if let Some((a, rest)) = unit.atom(1).and_then(|a| Some((a, a.value().strip_prefix(&*was)?.to_string()))) {
            new.atom(a, quote(&format!("{name}{rest}")));
        }
    }
    let fields: Vec<_> = old.all("property").filter_map(|p| Some((p, field(p)?.0.value()))).collect();
    // KiCad's notes for itself come after the fields: the keywords, and then what fits.
    let end = fields.iter().rev().find(|(_, n)| !n.starts_with("ki_")).map(|(p, _)| p.at.end).or(old.atom(1).map(|a| a.range().end)).unwrap_or(old.at.end - 1);
    let (mut more, mut keywords, mut fitting) = (String::new(), String::new(), String::new());
    for property in own.all("property") {
        let Some((name, said)) = field(property) else { continue };
        let (name, text) = (name.value(), &child[property.at.clone()]);
        match fields.iter().find(|(_, n)| *n == name) {
            Some(_) if said.value().is_empty() && (ALWAYS.contains(&&*name) || name.starts_with("ki_")) => {}
            Some((old, _)) => new.set(old.at.clone(), text),
            None => {
                *(if name == "ki_fp_filters" {
                    &mut fitting
                } else if name.starts_with("ki_") {
                    &mut keywords
                } else {
                    &mut more
                }) += &format!("\n{text}\n")
            }
        }
    }
    let last = fields.last().map_or(end, |(p, _)| p.at.end.max(end));
    if last == end {
        keywords += &std::mem::take(&mut fitting);
    }
    new.set(last..last, fitting);
    new.set(end..end, more + &keywords);
    Ok(new.done(base))
}

/// The symbol by itself, as it would be without another one that it is drawn as. `files` are those of its library.
pub fn whole_symbol(files: &[&File], name: &str) -> Result<Text, Refused> {
    let find = |name: &str| {
        let is = |p: &&Text| kind_of(p) == "symbol" && p.contains(name) && parse(p).is_ok_and(|l| called(&l, 1) == name);
        files.iter().find_map(|f| Some((*f, f.pieces().iter().find(is)?)))
    };
    let mut all = Vec::new();
    let mut next = Some(name.to_string());
    while let Some(name) = next {
        let (file, piece) = find(&name).ok_or_else(|| wrong(format!("There is no symbol {name} in the library.")))?;
        can_use(file)?;
        if all.len() > DEEPEST {
            return Err(wrong(format!("The symbol {name} is drawn as itself.")));
        }
        next = parse(piece).map_err(broken(&name))?.get("extends").map(|l| called(l, 1).into_owned());
        all.push(piece);
    }
    let mut done = all.pop().expect("there is one").clone();
    while let Some(child) = all.pop() {
        done = on_base(&done, child)?;
    }
    Ok(done)
}

/// The symbol as it is in a sheet that uses it: with the name of its library.
pub fn symbol_in_sheet(symbol: &Text, library: &str) -> Result<Text, Refused> {
    let list = parse(symbol).map_err(broken("The symbol"))?;
    let mut new = Changes::default();
    if let Some(a) = list.atom(1) {
        new.atom(a, quote(&format!("{library}:{}", a.value())));
    }
    Ok(new.done(symbol))
}

/// The first reference of its kind: R1, or #PWR01.
fn first_reference(like: &str) -> String {
    let start = like.trim_end_matches(|c: char| c == '?' || c.is_ascii_digit());
    if start.starts_with('#') { format!("{start}01") } else { format!("{}1", if start.is_empty() { "U" } else { start }) }
}

/// A symbol to be placed, with its copy for the sheet. `symbol` is a whole one. What is in `set` is said instead of what the library has.
pub fn symbol_to_place(symbol: &Text, library: &str, unit: usize, set: &HashMap<String, String>) -> Result<String, Refused> {
    placed(&symbol_in_sheet(symbol, library)?, unit, 1, Some(set))
}

/// A symbol as it is in its library, to draw it: its texts are where they are there, and it has no number yet.
pub fn symbol_to_draw(symbol: &Text, unit: usize, style: usize) -> Result<String, Refused> {
    placed(symbol, unit, style, None)
}

/// On a sheet, with its copy.
fn placed(copy: &Text, unit: usize, style: usize, set: Option<&HashMap<String, String>>) -> Result<String, Refused> {
    let flat = |t: &str| tidy(t, 0).map_err(broken("The symbol"));
    Ok(format!("{}\n{}\n", flat(&format!("(lib_symbols {})", &**copy))?, flat(&in_middle(copy, unit, style, set)?)?))
}

/// Where a sheet has its first corner. With `set` it is a part, and its texts go where KiCad puts them.
pub(crate) fn in_middle(copy: &Text, unit: usize, style: usize, set: Option<&HashMap<String, String>>) -> Result<Text, Refused> {
    let list = parse(copy).map_err(broken("The symbol"))?;
    let mut text = format!("(symbol (lib_id {}) (at 0 0 0) (unit {unit}) (body_style {style})", quote(&called(&list, 1)));
    for (flag, usual) in [("exclude_from_sim", "no"), ("in_bom", "yes"), ("on_board", "yes"), ("in_pos_files", "yes")] {
        text += &format!(" ({flag} {})", list.get(flag).and_then(|l| l.atom(1)).map_or(usual, |a| a.text));
    }
    // New ones are given when it is pasted.
    // In older ones that is a field, which KiCad takes out.
    let sim = |p: &&(&List, _)| match field(p.0) {
        Some((n, v)) if n.value() == "Sim.Enable" => v.value() == "0",
        Some((n, _)) => n.value() == "Spice_Netlist_Enabled",
        None => false,
    };
    let left_out = |p: &&(&List, _)| sim(p) && field(p.0).is_some_and(|(_, v)| v.value().starts_with(['0', 'N', 'n', 'F', 'f']));
    let all: Vec<_> = list.all("property").filter_map(|p| Some((p, field(p)?))).filter(|(_, (name, _))| !name.value().starts_with("ki_")).collect();
    if all.iter().any(|p| left_out(&p)) {
        text = text.replace("(exclude_from_sim no)", "(exclude_from_sim yes)");
    }
    text += if set.is_some() { " (dnp no) (fields_autoplaced yes) (uuid \"symbol\")" } else { " (dnp no) (uuid \"symbol\")" };
    let order = |name: &str| ALWAYS.iter().position(|a| *a == name).unwrap_or(ALWAYS.len());
    let mut sorted: Vec<_> = all.iter().filter(|p| !sim(p)).collect();
    sorted.sort_by_key(|(_, (name, _))| order(&name.value()));
    for (property, (name, said)) in sorted {
        let (name, said) = (name.value(), said.value());
        let said = match set.and_then(|s| s.get(&*name)) {
            Some(own) => own.clone(),
            None if name == "Reference" && set.is_some() => first_reference(&said),
            None if name == "Reference" => format!("{said}?"),
            None => said.into_owned(),
        };
        let at = property.get("at");
        // Up is positive in a library.
        let [x, y] = at.and_then(point).unwrap_or_default();
        let angle = at.and_then(|a| value(a, 3)).unwrap_or(0.0);
        let says = |flag: &str| property.get(flag).and_then(|l| l.atom(1)).is_some_and(|a| a.text == "yes");
        let hidden = if says("hide") { " (hide yes)" } else { "" };
        let yes_no = |flag| if says(flag) { "yes" } else { "no" };
        let private = if property.atom(1).is_some_and(|a| a.text == "private") { "private " } else { "" };
        let effects = property.get("effects").map_or("(effects (font (size 1.27 1.27)))", |e| &copy[e.at.clone()]);
        text += &format!(
            "(property {private}{} {} (at {} {} {angle}){hidden} (show_name {}) (do_not_autoplace {}) {effects})",
            quote(&name),
            quote(&said),
            millimetres(x),
            millimetres(-y),
            yes_no("show_name"),
            yes_no("do_not_autoplace")
        );
    }
    for (n, number) in crate::stock::pins_of(&list).iter().enumerate() {
        text += &format!("(pin {} (uuid \"pin {n}\"))", quote(number));
    }
    let sheet = format!("(lib_symbols {})", &**copy);
    Ok(arrange(Text::from(text + ")"), Some(&parse(&sheet).map_err(broken("The symbol"))?)))
}

/// A footprint to be placed, from the text of its file.
pub fn footprint_to_place(text: &str, library: &str, name: &str) -> Result<String, Refused> {
    let file = File::read(Kind::Footprint, text.into()).map_err(broken(name))?;
    can_use(&file)?;
    let text = file.to_string();
    let list = parse(&text).map_err(broken(name))?;
    let mut new = Changes::default();
    let (mut count, mut seen) = (0, HashSet::new());
    let mut id = || {
        count += 1;
        format!(" (uuid \"{count}\")")
    };
    if let Some(a) = list.atom(1) {
        new.atom(a, quote(&format!("{library}:{name}")));
    }
    for l in list.lists() {
        // A library can be made by another program, and KiCad takes these in its own way.
        match l.name() {
            "descr" | "tags" if l.atom(1).is_none_or(|a| a.value().is_empty()) => new.set(l.at.clone(), ""),
            "zone" => {
                let none = |n: &&List| matches!(n.name(), "net" | "net_name" | "filled_areas_thickness") || (n.name() == "name" && called(n, 1).is_empty());
                l.lists().filter(none).for_each(|n| new.set(n.at.clone(), ""));
                if let Some(fill) = l.get("fill").filter(|f| f.get("island_removal_mode").is_none()) {
                    new.set(fill.at.end - 1..fill.at.end - 1, " (island_removal_mode 0)");
                }
            }
            "solder_paste_ratio" => new.set(l.at.clone(), format!("(solder_paste_margin_ratio {})", called(l, 1))),
            "pad" => {
                // On a board it also has the layers where a zone keeps its ring.
                if l.get("remove_unused_layers").is_some_and(|r| called(r, 1) == "yes") && l.get("zone_layer_connections").is_none() {
                    let after = l.get("keep_end_layers").or(l.get("remove_unused_layers")).map_or(l.at.end - 1, |k| k.at.end);
                    new.set(after..after, " (zone_layer_connections)");
                }
                let open = |n: &&List| matches!(n.name(), "gr_circle" | "gr_rect" | "gr_poly") && n.get("fill").is_none();
                l.get("primitives").into_iter().flat_map(|p| p.lists()).filter(open).for_each(|n| new.set(n.at.end - 1..n.at.end - 1, " (fill no)"));
            }
            "fp_rect" | "fp_circle" | "fp_poly" if l.get("fill").is_none() => {
                let end = l.get("stroke").map_or(l.at.end - 1, |s| s.at.end);
                new.set(end..end, " (fill no)");
            }
            _ => {}
        }
        // Some have the same id twice. A group goes by the first.
        if let Some(again) = l.get("uuid").filter(|u| !seen.insert(called(u, 1).into_owned())) {
            new.set(again.at.clone(), id());
        }
        match l.name() {
            "version" | "generator" | "generator_version" | "uuid" | "at" | "path" | "sheetname" | "sheetfile" => new.set(l.at.clone(), ""),
            "layer" => new.set(l.at.end..l.at.end, format!("{} (at 0 0)", id())),
            "pad" | "zone" | "group" | "property" | "point" | "dimension" | "table" | "image" | "barcode" if l.get("uuid").is_none() => new.set(id_goes(l)..id_goes(l), id()),
            kind if kind.starts_with("fp_") && l.get("uuid").is_none() => new.set(id_goes(l)..id_goes(l), id()),
            _ => {}
        }
    }
    let fields: Vec<_> = list.all("property").filter_map(|p| Some((field(p)?.0.value(), p))).collect();
    // One of KiCad's own says its reference twice. The last one counts.
    for (n, (name, twice)) in fields.iter().enumerate() {
        if fields[n + 1..].iter().any(|(other, _)| other == name) {
            new.set(twice.at.clone(), "");
        }
    }
    // KiCad has these on every footprint.
    let after = ["Value", "Reference"].iter().find_map(|n| fields.iter().rfind(|(name, _)| name == n)).map(|(_, p)| p.at.end);
    if let Some(after) = after {
        let more = ["Datasheet", "Description"].iter().filter(|n| !fields.iter().any(|(name, _)| name == *n));
        let text: String = more.map(|n| format!(" (property \"{n}\" \"\" (at 0 0 0) (layer \"F.Fab\") (hide yes){} (effects (font (size 1.27 1.27))))", id())).collect();
        new.set(after..after, text);
    }
    let done = new.done(&Text::from(text.trim().to_string()));
    Ok(tidy(&in_order(&done).map_err(broken(name))?, 0).map_err(broken(name))? + "\n")
}

/// What a footprint has, in the order in which KiCad writes it. What is drawn comes where nothing else is said.
const ORDER: [&str; 23] = [
    "version",
    "generator",
    "generator_version",
    "layer",
    "uuid",
    "at",
    "descr",
    "tags",
    "property",
    "solder_mask_margin",
    "solder_paste_margin",
    "solder_paste_margin_ratio",
    "clearance",
    "zone_connect",
    "attr",
    "stackup",
    "private_layers",
    "net_tie_pad_groups",
    "duplicate_pad_numbers_are_jumpers",
    "jumper_pad_groups",
    "",
    "fp_text",
    "fp_text_box",
];
const LAST: [&str; 7] = ["point", "pad", "zone", "group", "embedded_fonts", "embedded_files", "model"];

pub(crate) fn in_order(footprint: &str) -> Result<String, crate::Fault> {
    let list = parse(footprint)?;
    let drawn = ORDER.iter().position(|n| n.is_empty()).expect("it is there");
    let rank = |l: &&List| ORDER.iter().position(|n| *n == l.name()).or(LAST.iter().position(|n| *n == l.name()).map(|n| ORDER.len() + n)).unwrap_or(drawn);
    let mut all: Vec<&List> = list.lists().collect();
    all.sort_by_key(rank);
    let words: String = (1..).map_while(|n| list.atom(n)).map(|a| format!(" {}", a.text)).collect();
    Ok(format!("(footprint{words} {})", all.iter().map(|l| &footprint[l.at.clone()]).collect::<Vec<_>>().join(" ")))
}

/// The text of a footprint's file, with an id for everything that has none.
pub(crate) fn with_ids(text: &str, new_id: &mut impl FnMut() -> String) -> Result<String, crate::Fault> {
    let list = parse(text.trim())?;
    let mut new = Changes::default();
    for l in list.lists().filter(|l| l.get("uuid").is_none()) {
        if matches!(l.name(), "property" | "pad" | "zone" | "group" | "point" | "dimension" | "table" | "image" | "barcode") || l.name().starts_with("fp_") {
            new.set(id_goes(l)..id_goes(l), format!(" (uuid {})", quote(&new_id())));
        }
    }
    let done = new.done(&Text::from(text.trim().to_string()));
    Ok(tidy(&done, 0)? + "\n")
}

/// Where KiCad has the id of something in a footprint.
fn id_goes(l: &List) -> usize {
    let after = |names: &[&str]| names.iter().filter_map(|n| l.get(n)).map(|l| l.at.end).max();
    let end = l.at.end - 1;
    match l.name() {
        "pad" => end,
        // That is with its name.
        "group" => l.atom(1).map_or(end, |a| a.range().end),
        "zone" => after(&["layer", "layers"]).unwrap_or(end),
        _ => after(&["layer", "hide"]).unwrap_or(end),
    }
}

/// Whether the name of a footprint is one of those that a symbol asks for, such as `R_*`. Capitals don't count.
pub fn fits(filters: &[String], library: &str, name: &str) -> bool {
    fn like(pattern: &[u8], text: &[u8]) -> bool {
        // Where to go on from if what came after the last star doesn't fit.
        let (mut p, mut t, mut star) = (0, 0, None);
        while t < text.len() {
            match pattern.get(p) {
                Some(b'*') => {
                    star = Some((p + 1, t));
                    p += 1;
                }
                Some(c) if *c == b'?' || c.eq_ignore_ascii_case(&text[t]) => (p, t) = (p + 1, t + 1),
                _ => match star {
                    Some((after, from)) => {
                        (p, t) = (after, from + 1);
                        star = Some((after, from + 1));
                    }
                    None => return false,
                },
            }
        }
        pattern[p..].iter().all(|c| *c == b'*')
    }
    let whole = format!("{library}:{name}");
    filters.iter().any(|f| like(f.as_bytes(), if f.contains(':') { whole.as_bytes() } else { name.as_bytes() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY: &str = r##"(kicad_symbol_lib (version 20251024)
	(symbol "TL072" (in_bom yes) (on_board no) (property "Reference" "U" (at 0 5.08 0) (effects (font (size 1.27 1.27)))) (property "Value" "TL072" (at 0 -5.08 0)) (property "Footprint" "SO" (at 0 0 0) (hide yes))
		(property "Maker" "TI" (at 0 0 0) (hide yes)) (property "ki_keywords" "dual opamp" (at 0 0 0) (hide yes))
		(symbol "TL072_1_1" (rectangle (start -5.08 2.54) (end 5.08 -2.54)) (pin output line (at 7.62 0 180) (length 2.54) (number "1")))
		(symbol "TL072_1_2" (pin output line (at 7.62 0 180) (length 2.54) (number "1")))
		(symbol "TL072_2_1" (pin output line (number "7"))))
	(symbol "NE5532" (extends "TL072") (property "Reference" "U" (at 0 5.08 0)) (property "Value" "NE5532" (at 0 -5.08 0)) (property "Footprint" "" (at 0 0 0)) (property "MPN" "NE5532DR" (at 0 0 0) (hide yes)) (property "ki_keywords" "quiet" (at 0 0 0)))
	(symbol "NE5532A" (extends "NE5532") (property "Value" "NE5532A" (at 0 -5.08 0)))
	(symbol "GND" (power) (property "Reference" "#PWR" (at 0 0 0)))
)"##;

    #[test]
    fn a_symbol_that_is_drawn_as_another_has_everything_of_its_own_in_the_end() {
        let file = File::read(Kind::Symbols, LIBRARY.into()).unwrap();
        let it = whole_symbol(&[&file], "NE5532A").unwrap();
        let fields: Vec<_> = crate::field::fields(&it).into_iter().map(|(n, v)| format!("{n}={v}")).collect();
        assert_eq!(fields, ["Reference=U", "Value=NE5532A", "Footprint=SO", "Maker=TI", "MPN=NE5532DR", "ki_keywords=quiet"]);
        let list = parse(&it).unwrap();
        assert_eq!(list.all("symbol").map(|u| called(u, 1).into_owned()).collect::<Vec<_>>(), ["NE5532A_1_1", "NE5532A_1_2", "NE5532A_2_1"]);
        assert!(list.get("extends").is_none());
        assert_eq!(whole_symbol(&[&file], "TL07").unwrap_err().to_string(), "There is no symbol TL07 in the library.");
        let old = File::read(Kind::Symbols, LIBRARY.replace("20251024", "20231120")).unwrap();
        assert!(whole_symbol(&[&old], "GND").unwrap_err().to_string().contains("before version 10"));
    }

    #[test]
    fn the_notes_of_kicad_keep_their_order() {
        let order = |base: &str, child: &str| {
            let all = |names: &str| names.split_whitespace().map(|n| format!("(property \"{n}\" \"x\")")).collect::<String>();
            let file =
                File::read(Kind::Symbols, format!("(kicad_symbol_lib (version 20251024) (symbol \"A\" {}) (symbol \"B\" (extends \"A\") {}))", all(base), all(child))).unwrap();
            crate::field::fields(&whole_symbol(&[&file], "B").unwrap()).into_iter().map(|(n, _)| n).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(order("Value ki_fp_filters", "Value MPN ki_keywords"), "Value MPN ki_keywords ki_fp_filters");
        assert_eq!(order("Value ki_keywords", "Value MPN ki_fp_filters"), "Value MPN ki_keywords ki_fp_filters");
        assert_eq!(order("Value", "ki_keywords ki_fp_filters MPN"), "Value MPN ki_keywords ki_fp_filters");
    }

    #[test]
    fn a_symbol_is_placed_with_its_copy_all_its_pins_and_the_first_reference() {
        let file = File::read(Kind::Symbols, LIBRARY.into()).unwrap();
        let place = |name: &str, set: &[(&str, &str)]| {
            let set = set.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
            symbol_to_place(&whole_symbol(&[&file], name).unwrap(), "amp", 2, &set).unwrap()
        };
        let text = place("TL072", &[("Footprint", "SO:SO-8")]);
        let all = File::read(Kind::Sheet, format!("(kicad_sch {text})")).unwrap();
        assert!(all.pieces()[0].contains("(symbol \"amp:TL072\"") && all.pieces()[0].contains("(symbol \"TL072_2_1\""));
        let list = parse(&all.pieces()[1]).unwrap();
        assert_eq!(["lib_id", "unit", "on_board", "in_pos_files"].map(|n| called(list.get(n).unwrap(), 1).into_owned()), ["amp:TL072", "2", "no", "yes"]);
        assert_eq!(list.all("pin").map(|p| called(p, 1).into_owned()).collect::<Vec<_>>(), ["1", "7"]);
        let fields: Vec<_> = crate::field::fields(&all.pieces()[1]).into_iter().map(|(n, v)| format!("{n}={v}")).collect();
        assert_eq!(fields, ["Reference=U1", "Value=TL072", "Footprint=SO:SO-8", "Maker=TI"]);
        assert!(place("GND", &[]).contains("\"#PWR01\""));
    }

    #[test]
    fn a_footprint_is_placed_with_an_id_for_everything_and_the_fields_that_kicad_wants() {
        let text = "(footprint \"R\" (version 20260206) (generator \"x\") (layer \"F.Cu\") (descr \"A resistor\") (property \"Reference\" \"REF**\" (at 0 0 0) (layer \"F.SilkS\") (effects)) (property \"Value\" \"R\" (at 0 0 0) (layer \"F.Fab\") (hide yes)) (fp_line (start 0 0) (end 1 1) (layer \"F.Fab\")) (pad \"1\" smd rect (at 0 0) (layers \"F.Cu\")) (zone (layers \"F.Cu\") (hatch edge 0.5)) (group \"g\" (members \"a\")))";
        let flat = footprint_to_place(text, "Resistor_SMD", "R_0805").unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
        for part in [
            "(footprint \"Resistor_SMD:R_0805\" (layer \"F.Cu\") (uuid \"1\") (at 0 0) (descr",
            "(layer \"F.SilkS\") (uuid \"2\") (effects",
            "(layer \"F.Fab\") (hide yes) (uuid \"3\") ) (property \"Datasheet\" \"\" (at 0 0 0) (layer \"F.Fab\") (hide yes) (uuid",
            "(property \"Description\" \"\"",
            "(end 1 1) (layer \"F.Fab\") (uuid \"4\") )",
            "(layers \"F.Cu\") (uuid \"5\") )",
            "(zone (layers \"F.Cu\") (uuid \"6\") (hatch",
            "(group \"g\" (uuid \"7\") (members",
        ] {
            assert!(flat.contains(part), "{part}\n{flat}");
        }
    }

    #[test]
    fn a_footprint_of_another_program_is_placed_as_kicad_has_it() {
        let text = "(footprint \"R\" (version 20260206) (model \"m\") (pad \"1\" thru_hole circle (at 0 0) (layers \"*.Cu\") (remove_unused_layers yes) (keep_end_layers yes) (uuid \"a\")) (fp_rect (start 0 0) (end 1 1) (stroke (width 0.1)) (layer \"F.Fab\")) (solder_paste_ratio 0.5) (tags \"\") (layer \"F.Cu\") (property \"Reference\" \"old\") (property \"Value\" \"R\") (property \"Reference\" \"REF**\") (fp_line (uuid \"a\")) (zone (net 0) (net_name \"\") (layers \"F.Cu\") (fill (thermal_gap 1))))";
        let flat = footprint_to_place(text, "Own", "R").unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
        let at = |part: &str| flat.find(part).unwrap_or_else(|| panic!("{part}\n{flat}"));
        let order = [
            "(layer \"F.Cu\")",
            "(property \"Value\"",
            "(property \"Reference\" \"REF**\"",
            "(solder_paste_margin_ratio 0.5)",
            "(stroke (width 0.1) ) (fill no)",
            "(pad \"1\"",
            "(zone (layers",
            "(model",
        ]
        .map(at);
        assert!(order.is_sorted(), "{order:?}\n{flat}");
        at("(keep_end_layers yes) (zone_layer_connections) (uuid \"a\")");
        at("(thermal_gap 1) (island_removal_mode 0)");
        assert!(!flat.contains("\"old\"") && !flat.contains("(tags") && flat.matches("(uuid \"a\")").count() == 1, "{flat}");
    }

    #[test]
    fn filters_have_stars_and_question_marks() {
        let does = |filter: &str, name: &str| fits(&[filter.into()], "Package_SO", name);
        assert!(does("SOIC*3.9x4.9mm*P1.27mm*", "SOIC-8_3.9x4.9mm_P1.27mm") && does("so?c-8*", "SOIC-8_x") && does("Package_SO:SOIC*", "SOIC-8") && does("*", ""));
        assert!(!does("SOIC", "SOIC-8") && !does("R_*", "SOIC-8") && !does("Package_DIP:SOIC*", "SOIC-8") && !does("SOIC?", "SOIC"));
    }
}
