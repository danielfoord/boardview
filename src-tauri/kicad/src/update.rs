//! Parts of a design as their library has them now, and others in their place. Where they are, what they are connected to, and
//! what was changed about them in the design stay. Whether something was changed is known where there is something to compare it
//! with: a sheet has a copy of what its symbols were, and another part comes in the place of one that is in a library too.

use crate::act::{id_of, name as kind_of, on};
use crate::clip::symbol_of;
use crate::compare::{Ends, OF_DESIGN, alike, attributes, distance, nearest, only, pad_differs, same_drawn, same_look, sorted, symbol_differs};
use crate::field::{field_in, fields_in};
use crate::file::{File, Kind};
use crate::footprint::{Mark, ORDER, read_mark};
use crate::item::{Puts, word, wrong};
use crate::layout::{quote, tidy};
use crate::part::{can_use, footprint_to_place, in_order, symbol_in_sheet};
use crate::place::{Changes, On, Step, atoms, place, point, value};
use crate::project::{Project, Refused, Work};
use crate::sexpr::{List, parse};
use crate::sheets::text_of;
use crate::stock::Shelf;
use crate::symbol::{Draft, Item, listed};
use crate::text::Text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

/// A part of a library that is to be in the place of one in the design.
#[derive(Clone, Debug, Default)]
pub struct New {
    /// As the design says it: Device:R.
    pub name: String,
    /// The text of a footprint's file, or a whole symbol.
    pub text: String,
    /// It is another part than the one that was there.
    pub swap: bool,
    /// The same of the one that was there, if a library still has that.
    pub was: Option<String>,
}

/// What the library is to have its way in, also where the design has something else.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Take {
    /// The fields whose values are those of the library.
    pub fields: Vec<String>,
    /// Texts are where the library has them, and look like that.
    pub looks: bool,
}

/// What there is between a part and its library.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Differs {
    /// What is another in the library, in sentences. Nothing if the two are the same.
    pub changes: Vec<String>,
    /// The fields that say something else in the design.
    pub fields: Vec<String>,
    /// Its texts are somewhere else or look different.
    pub looks: bool,
}

fn broken(e: crate::Fault) -> Refused {
    wrong(format!("The part can't be read: {e}."))
}

// ---------------------------------------------------------------------------------------------------------- footprints

/// Something in a footprint: what it is at home, where its library has it, and its text as it is on the board.
struct Bit {
    name: String,
    mark: Mark,
    home: String,
    text: String,
    id: String,
}

fn bits(home: &str, there: &str) -> Result<Vec<Bit>, Refused> {
    let (a, b) = (parse(home.trim()).map_err(broken)?, parse(there.trim()).map_err(broken)?);
    let (home, there) = (home.trim(), there.trim());
    a.lists()
        .zip(b.lists())
        .map(|(a, b)| {
            let (own, text) = (&home[a.at.clone()], &there[b.at.clone()]);
            let known = matches!(a.name(), "property" | "pad" | "zone") || a.name().starts_with("fp_");
            let mark = if known { read_mark(own)? } else { Mark::default() };
            Ok(Bit { name: a.name().into(), mark, home: own.into(), text: text.into(), id: text_of(b, "uuid").unwrap_or_default() })
        })
        .collect()
}

/// Where a footprint is: its place, its angle, and whether it is on the back.
fn spot(list: &List) -> Option<([f64; 2], f64, bool)> {
    let at = list.get("at")?;
    Some(([value(at, 1)?, value(at, 2)?], value(at, 3).unwrap_or(0.0), text_of(list, "layer")? == "B.Cu"))
}

/// Without the layers of copper that the board doesn't have, as KiCad saves it. In a library there can be all of them.
fn within(piece: &Text, copper: usize) -> Result<Text, Refused> {
    let list = parse(piece).map_err(broken)?;
    let lacks = |name: &str| name.strip_prefix("In").and_then(|n| n.strip_suffix(".Cu")).and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| n + 2 > copper);
    let mut new = Changes::default();
    for layers in list.all("zone").filter_map(|z| z.get("layers")).filter(|l| atoms(l).any(|a| !lacks(&a.value()))) {
        atoms(layers).filter(|a| lacks(&a.value())).for_each(|a| new.set(a.range(), ""));
    }
    for layer in list.all("pad").filter_map(|p| p.get("padstack")).flat_map(|s| s.all("layer")).filter(|l| l.atom(1).is_some_and(|a| lacks(&a.value()))) {
        new.set(layer.at.clone(), "");
    }
    Ok(new.done(piece))
}

/// The footprint as it would be in its library: on the front, upright, and in the middle.
fn home(piece: &Text, on: &On) -> Result<Text, Refused> {
    let (at, angle, back) = spot(&parse(piece).map_err(broken)?).ok_or_else(|| wrong("A footprint has no place."))?;
    let mut steps = vec![Step::Turn { about: at, by: -angle }];
    if back {
        // That turns it by 180°.
        steps.extend([Step::Mirror { about: at, down: false }, Step::Turn { about: at, by: 180.0 }]);
    }
    steps.push(Step::Move([-at[0], -at[1]]));
    steps.retain(|s| !matches!(s, Step::Turn { by, .. } if *by == 0.0));
    within(&place(piece, on, &steps).map_err(wrong)?, on.copper)
}
/// The other way around: from its library to where another one is.
fn there(piece: &Text, like: &List, on: &On) -> Result<Text, Refused> {
    let (at, angle, back) = spot(like).ok_or_else(|| wrong("A footprint has no place."))?;
    let middle = [0.0; 2];
    let mut steps = if back { vec![Step::Mirror { about: middle, down: false }, Step::Turn { about: middle, by: 180.0 }] } else { vec![] };
    steps.extend([Step::Turn { about: middle, by: angle }, Step::Move(at)]);
    steps.retain(|s| !matches!(s, Step::Turn { by, .. } if *by == 0.0));
    place(piece, on, &steps).map_err(wrong)
}

/// These belong to the place on the board.
const OF_PLACE: [&str; 9] = ["layer", "uuid", "at", "locked", "placed", "path", "sheetname", "sheetfile", "component_classes"];
/// Without these the library says something too.
const SAID_BY_NONE: [&str; 10] =
    ["descr", "tags", "attr", "duplicate_pad_numbers_are_jumpers", "net_tie_pad_groups", "jumper_pad_groups", "private_layers", "stackup", "embedded_fonts", "embedded_files"];
/// What a pad has from the board.
const OF_PAD: [&str; 7] = ["uuid", "net", "pinfunction", "pintype", "teardrops", "zone_layer_connections", "locked"];
/// What can be set for a pad on the board too. The library counts if it says something about it.
const RULES: [&str; 9] = [
    "solder_mask_margin",
    "solder_paste_margin",
    "solder_paste_margin_ratio",
    "clearance",
    "zone_connect",
    "thermal_bridge_width",
    "thermal_bridge_angle",
    "thermal_gap",
    "tenting",
];

/// In the order that KiCad has them.
const ATTRIBUTES: [&str; 8] = ["smd", "through_hole", "board_only", "exclude_from_pos_files", "exclude_from_bom", "allow_missing_courtyard", "dnp", "allow_soldermask_bridges"];

fn is_text(name: &str) -> bool {
    matches!(name, "fp_text" | "fp_text_box")
}
fn is_drawn(name: &str) -> bool {
    name.starts_with("fp_") && !is_text(name)
}

/// Whether the library has other rules for a pad than the board, in what it says something about.
fn other_rules(here: &str, there: &str) -> bool {
    let (Ok(a), Ok(b)) = (parse(here), parse(there)) else { return true };
    // These are in the marks.
    let known = ["at", "size", "drill", "layers", "roundrect_rratio", "chamfer_ratio", "chamfer", "rect_delta", "options", "primitives", "property"];
    let plain = |l: &&List| !OF_PAD.contains(&l.name()) && !known.contains(&l.name()) && word(l, 1) != "no";
    let same = |l: &List, other: &List| other.get(l.name()).is_some_and(|o| alike(l, o, &[]));
    b.lists().filter(plain).any(|l| !same(l, &a)) || a.lists().filter(plain).any(|l| !RULES.contains(&l.name()) && !same(l, &b))
}

fn same_pad(here: &Bit, there: &Bit) -> Vec<&'static str> {
    pad_differs(&here.mark, &there.mark, other_rules(&here.home, &there.home))
}

/// The text of a pad of the library, with what the one on the board has to do with the board.
fn pad_from(new: &str, old: Option<&str>, net: Option<&str>, id: &str) -> Result<String, Refused> {
    let list = parse(new).map_err(broken)?;
    let before = old.map(parse).transpose().map_err(broken)?;
    let (mut changes, mut puts) = (Changes::default(), Puts::new(ORDER));
    for name in ["net", "pinfunction", "pintype", "zone_layer_connections"].iter().chain(&RULES) {
        let mut own = before.as_ref().and_then(|b| b.get(name)).map(|l| &old.expect("it was read")[l.at.clone()]);
        if *name == "net" {
            own = own.or(net);
        }
        let rings = *name == "zone_layer_connections" && list.get(name).is_none();
        if let Some(own) = own.filter(|_| !rings && (!RULES.contains(name) || list.get(name).is_none())) {
            puts.put(&list, name, own);
        }
    }
    puts.give(&mut changes);
    let end = list.at.end - 1;
    let more = before.iter().flat_map(|b| b.lists()).filter(|l| matches!(l.name(), "teardrops")).map(|l| format!(" {}", &old.expect("it was read")[l.at.clone()]));
    let text = format!("{} (uuid {})", more.collect::<String>(), quote(id));
    match list.get("uuid") {
        Some(u) => changes.set(u.at.clone(), text),
        None => changes.set(end..end, text),
    }
    Ok(changes.done(&Text::from(new.to_string())).to_string())
}

fn with_id(text: &str, id: &str) -> Result<String, Refused> {
    let list = parse(text).map_err(broken)?;
    let mut new = Changes::default();
    if let Some(a) = list.get("uuid").and_then(|u| u.atom(1)) {
        new.atom(a, quote(id));
    }
    Ok(new.done(&Text::from(text.to_string())).to_string())
}

/// The text of a field with another value.
fn saying(text: &str, said: &str) -> Result<String, Refused> {
    let list = parse(text).map_err(broken)?;
    let first = if list.name() == "property" && list.atom(1).is_some_and(|a| a.text == "private") { 2 } else { 1 };
    let mut new = Changes::default();
    if let Some(a) = list.atom(first + 1).filter(|a| a.value() != said) {
        new.atom(a, quote(said));
    }
    Ok(new.done(&Text::from(text.to_string())).to_string())
}

struct Merged {
    text: Text,
    differs: Differs,
}

/// The footprint on the board as it is once it is up to date, or with another one in its place. Without `take` it is only compared, and has
/// no text.
fn merged(old: &Text, home: &Text, on: &On, new: &New, take: Option<&Take>, new_id: &mut dyn FnMut() -> String) -> Result<Merged, Refused> {
    let (only_look, take) = (take.is_none(), take.cloned().unwrap_or_default());
    let (library, name) = new.name.split_once(':').unwrap_or(("", &new.name));
    let placed = |text: &str| within(&Text::from(footprint_to_place(text, library, name)?.trim().to_string()), on.copper);
    let list = parse(old).map_err(broken)?;
    let here = bits(home, old)?;
    let at_home = placed(&new.text)?;
    let lib = if only_look { bits(&at_home, &at_home)? } else { bits(&at_home, &there(&at_home, &list, on)?)? };
    let was = match &new.was {
        Some(text) => Some(placed(text).and_then(|t| bits(&t, &t))?),
        None => None,
    };
    let was = was.as_deref();
    let of = |all: &[Bit], kind: &dyn Fn(&str) -> bool| all.iter().enumerate().filter(|(_, b)| kind(&b.name)).map(|(n, _)| n).collect::<Vec<_>>();
    let mut differs = Differs::default();
    let mut all: Vec<String> = Vec::new();
    // The ids that groups of the library go by, and those that the same things have here.
    let mut ids: HashMap<String, String> = HashMap::new();
    let head = |name: &str| here.iter().find(|b| b.name == name).map(|b| b.text.clone());
    for name in OF_PLACE {
        all.extend(head(name));
    }

    // What the board says counts where that is for the design to say, or the library is silent.
    let (own, _) = attributes(&list);
    let new_list = parse(at_home.trim()).map_err(broken)?;
    let (lib_own, lib_rules) = attributes(&new_list);
    let old_rules = attributes(&list).1;
    let was_own = new.was.as_deref().and_then(|t| parse(t.trim()).ok()).map(|l| attributes(&l).0);
    let own = if was_own.is_some_and(|w| sorted(w) == sorted(own.clone())) { lib_own } else { own };
    let mut attr: Vec<String> = lib_rules.iter().cloned().chain(OF_DESIGN.iter().filter(|w| own.iter().any(|o| o == *w)).map(|w| w.to_string())).collect();
    attr.sort_by_key(|w| ATTRIBUTES.iter().position(|a| a == w).unwrap_or(ATTRIBUTES.len()));
    if !attr.is_empty() {
        all.push(format!("(attr {})", attr.join(" ")));
    }
    let drawn_things = |name: &str| matches!(name, "property" | "pad" | "zone" | "model" | "group") || name.starts_with("fp_");
    let loose = |b: &&Bit| !drawn_things(&b.name) && !OF_PLACE.contains(&&*b.name) && b.name != "attr";
    let mut rules = sorted(old_rules) != sorted(lib_rules);
    for b in lib.iter().filter(loose) {
        all.push(b.text.clone());
        let same = |o: &Bit| parse(&o.home).ok().zip(parse(&b.home).ok()).is_some_and(|(x, y)| alike(&x, &y, &[]));
        let usual = || parse(&b.home).is_ok_and(|l| word(&l, 1) == "no");
        let counts = !matches!(&*b.name, "descr" | "tags" | "embedded_files" | "embedded_fonts");
        rules |= counts && !here.iter().filter(|o| o.name == b.name).any(same) && !(usual() && here.iter().all(|o| o.name != b.name));
    }
    for b in here.iter().filter(loose).filter(|b| lib.iter().all(|l| l.name != b.name)) {
        if SAID_BY_NONE.contains(&&*b.name) {
            let counts = !matches!(&*b.name, "descr" | "tags" | "embedded_files" | "embedded_fonts");
            rules |= counts && !parse(&b.home).is_ok_and(|l| word(&l, 1) == "no");
        } else if !new.swap {
            all.push(b.text.clone());
        }
    }

    // Fields: each has a value and a look.
    let (fields, new_fields) = (of(&here, &|n| n == "property"), of(&lib, &|n| n == "property"));
    for n in &fields {
        let b = &here[*n];
        let same = |all: &[Bit]| all.iter().position(|f| f.name == "property" && f.mark.name == b.mark.name);
        let (next, before) = (same(&lib).map(|k| &lib[k]), was.and_then(|w| same(w).map(|k| &w[k])));
        let unchanged = before.is_some_and(|w| w.mark.said == b.mark.said) && b.mark.name != "Reference";
        let Some(next) = next else {
            // That was about the part that was there.
            if !(new.swap && unchanged) {
                all.push(b.text.clone());
            }
            continue;
        };
        // A footprint has its value from the schematic.
        if !unchanged && !matches!(&*b.mark.name, "Reference" | "Value") && plain(&next.mark.said) != plain(&b.mark.said) {
            differs.fields.push(b.mark.name.clone());
        }
        let value = if unchanged || (b.mark.name != "Reference" && take.fields.contains(&b.mark.name)) { &next.mark.said } else { &b.mark.said };
        let moved = !same_look(&b.mark, &next.mark);
        differs.looks |= moved && !(b.mark.hidden && next.mark.hidden);
        let follows = take.looks || (new.swap && before.is_none_or(|w| same_look(&b.mark, &w.mark)));
        let text = if follows && moved { with_id(&next.text, &b.id)? } else { b.text.clone() };
        all.push(saying(&text, value)?);
    }
    for k in new_fields.iter().filter(|k| !fields.iter().any(|n| here[*n].mark.name == lib[**k].mark.name)) {
        all.push(with_id(&lib[*k].text, &new_id())?);
    }

    // Texts: those that say the same, and then those in the same place.
    let (texts, mut new_texts) = (of(&here, &is_text), of(&lib, &is_text));
    for n in texts {
        let b = &here[n];
        let alike = |w: &Bit| w.name == b.name && w.mark.said == b.mark.said && w.mark.layers == b.mark.layers;
        let close = |w: &Bit| w.name == b.name && w.mark.layers == b.mark.layers && distance(&w.mark.points, &b.mark.points) < 1e-3;
        let found = new_texts
            .iter()
            .position(|k| alike(&lib[*k]) && same_look(&lib[*k].mark, &b.mark))
            .or_else(|| new_texts.iter().position(|k| alike(&lib[*k])))
            .or_else(|| new_texts.iter().position(|k| close(&lib[*k])));
        let before = was.and_then(|w| w.iter().find(|w| alike(w)));
        match found.map(|at| new_texts.remove(at)) {
            Some(k) => {
                let next = &lib[k];
                let another = !(alike(next) && same_look(&next.mark, &b.mark));
                differs.looks |= another;
                let follows = take.looks || (new.swap && before.is_none_or(|w| same_look(&b.mark, &w.mark)));
                ids.insert(next.id.clone(), b.id.clone());
                all.push(if follows && another { with_id(&next.text, &b.id)? } else { b.text.clone() });
            }
            // One of its own, or one of the part that was there.
            None if take.looks || (new.swap && (was.is_none() || before.is_some())) => differs.looks = true,
            None => {
                differs.looks = true;
                all.push(b.text.clone());
            }
        }
    }
    let more_texts = !new_texts.is_empty();
    for k in new_texts {
        let id = new_id();
        all.push(with_id(&lib[k].text, &id)?);
        ids.insert(lib[k].id.clone(), id);
    }

    // What is drawn is that of the library. What is the same keeps its id, but not what KiCad has rounded when it was turned.
    let (shapes, new_shapes) = (of(&here, &is_drawn), of(&lib, &is_drawn));
    let pick = |all: &[Bit], which: &[usize]| which.iter().map(|n| all[*n].mark.clone()).collect::<Vec<_>>();
    let (marks, new_marks) = (pick(&here, &shapes), pick(&lib, &new_shapes));
    let (gone, added) = only(&marks, &new_marks, same_drawn);
    let mut layers: Vec<String> = gone.iter().map(|n| &marks[*n]).chain(added.iter().map(|k| &new_marks[*k])).flat_map(|m| m.layers.clone()).collect();
    let mut left: Vec<usize> = (0..shapes.len()).collect();
    for (k, mark) in new_marks.iter().enumerate() {
        let b = &lib[new_shapes[k]];
        let same = left.iter().position(|n| same_drawn(&marks[*n], mark));
        match same.map(|at| &here[shapes[left.remove(at)]]) {
            Some(own) => {
                ids.insert(b.id.clone(), own.id.clone());
                all.push(with_id(&b.text, &own.id)?);
            }
            None => {
                let id = new_id();
                all.push(with_id(&b.text, &id)?);
                ids.insert(b.id.clone(), id);
            }
        }
    }

    // Pads by their numbers, and of those with the same one the nearest.
    let (pads, new_pads) = (of(&here, &|n| n == "pad"), of(&lib, &|n| n == "pad"));
    let pairs = nearest(&pads, &new_pads, |n, k| {
        let (a, b) = (&here[*n].mark, &lib[*k].mark);
        (a.number == b.number).then(|| distance(&a.points, &b.points) + if a.layers == b.layers { 0.0 } else { 1e3 })
    });
    let mut nets: HashMap<&str, String> = HashMap::new();
    for n in &pads {
        if let Some(net) = parse(&here[*n].text).ok().and_then(|l| l.get("net").map(|net| here[*n].text[net.at.clone()].to_string())) {
            nets.entry(&here[*n].mark.number).or_insert(net);
        }
    }
    let mut ends = Ends::default();
    for (k, at) in new_pads.iter().enumerate() {
        let b = &lib[*at];
        match pairs.iter().find(|p| p.1 == k).map(|p| &here[pads[p.0]]) {
            Some(own) => {
                let what = same_pad(own, b);
                ids.insert(b.id.clone(), own.id.clone());
                all.push(pad_from(&b.text, Some(&own.text), None, &own.id)?);
                if !what.is_empty() {
                    ends.other.entry(what).or_default().push(b.mark.number.clone());
                }
            }
            None => {
                let id = new_id();
                let net = nets.get(&*b.mark.number).filter(|_| b.mark.is_copper()).map(|n| &**n);
                all.push(pad_from(&b.text, None, net, &id)?);
                ids.insert(b.id.clone(), id);
                ends.new.push(b.mark.number.clone());
            }
        }
    }
    ends.gone = (0..pads.len()).filter(|n| !pairs.iter().any(|p| p.0 == *n)).map(|n| here[pads[n]].mark.number.clone()).collect();
    differs.changes = ends.said("Pad", "Pads");

    // Areas, dimensions and whatever else there is.
    let (areas, new_areas) = (of(&here, &|n| n == "zone"), of(&lib, &|n| n == "zone"));
    let mut left = areas.clone();
    for k in new_areas {
        let b = &lib[k];
        let same = |n: &usize| parse(&here[*n].home).ok().zip(parse(&b.home).ok()).is_some_and(|(x, y)| alike(&x, &y, &["filled_polygon", "net", "net_name", "fill"]));
        match left.iter().position(same) {
            Some(at) => {
                let own = &here[left.remove(at)];
                ids.insert(b.id.clone(), own.id.clone());
                all.push(own.text.clone());
            }
            None => {
                layers.push("areas".into());
                let id = new_id();
                all.push(with_id(&b.text, &id)?);
                ids.insert(b.id.clone(), id);
            }
        }
    }
    if !left.is_empty() {
        layers.push("areas".into());
    }
    let areas = layers.iter().any(|l| l == "areas");
    layers.retain(|l| l != "areas");
    layers.sort();
    layers.dedup();
    if !layers.is_empty() {
        differs.changes.push(format!("The drawing on {} is another one.", listed(&layers)));
    }
    if more_texts {
        differs.changes.push("It has texts that aren't here.".into());
    }
    if areas {
        differs.changes.push("It has other areas for zones or rules.".into());
    }
    // The one that has the most in it of what this one has, each once.
    let members = |list: &List| list.get("members").into_iter().flat_map(atoms).map(|a| a.value().into_owned()).collect::<Vec<_>>();
    let mut groups: Vec<(String, Vec<String>)> = here.iter().filter(|b| b.name == "group").filter_map(|b| Some((b.id.clone(), members(&parse(&b.text).ok()?)))).collect();
    for b in lib.iter().filter(|b| b.name == "group") {
        let list = parse(&b.text).map_err(broken)?;
        let inside: HashSet<String> = members(&list).iter().filter_map(|m| ids.get(m).cloned()).collect();
        let shared = |of: &[String]| of.iter().filter(|m| inside.contains(*m)).count();
        let had = (0..groups.len()).filter(|n| shared(&groups[*n].1) > 0).max_by_key(|n| shared(&groups[*n].1)).map(|n| groups.remove(n).0);
        ids.insert(b.id.clone(), had.unwrap_or_else(&mut *new_id));
    }
    for b in lib.iter().filter(|b| b.name == "group") {
        let list = parse(&b.text).map_err(broken)?;
        let mut new = Changes::default();
        for a in list.get("members").into_iter().flat_map(atoms).chain(list.get("uuid").and_then(|u| u.atom(1))) {
            new.atom(a, ids.get(&*a.value()).map_or(String::new(), |id| quote(id)));
        }
        all.push(new.done(&Text::from(b.text.clone())).to_string());
    }
    // Some of its own if the library has none.
    let models = |all: &[Bit]| all.iter().filter(|b| b.name == "model").map(|b| b.home.clone()).collect::<Vec<_>>();
    let (own, theirs) = (models(&here), models(&lib));
    let same = own.len() == theirs.len() && own.iter().zip(&theirs).all(|(a, b)| parse(a).ok().zip(parse(b).ok()).is_some_and(|(a, b)| alike(&a, &b, &[])));
    if !same && !theirs.is_empty() {
        differs.changes.push("It has another 3D model.".into());
    }
    all.extend(if theirs.is_empty() && !new.swap { own } else { theirs });
    if rules {
        differs.changes.push("It has other rules for how it is mounted or for its pads.".into());
    }

    if only_look {
        return Ok(Merged { text: Text::from(String::new()), differs });
    }
    let text = format!("(footprint {} {})", quote(&new.name), all.iter().filter(|t| !t.is_empty()).map(|t| &**t).collect::<Vec<_>>().join(" "));
    let text = tidy(&in_order(&text).map_err(broken)?, 1).map_err(broken)?;
    let space = &old[..old.len() - old.trim_start().len()];
    Ok(Merged { text: Text::from(format!("{space}{text}")), differs })
}

// ------------------------------------------------------------------------------------------------------------- symbols

/// What the library is called in that a symbol is from, and the symbol.
fn whole_in_sheet(new: &New) -> Result<Text, Refused> {
    symbol_in_sheet(&Text::from(new.text.trim().to_string()), new.name.split_once(':').map_or("", |(library, _)| library))
}

fn says_of(list: &List) -> BTreeMap<String, String> {
    fields_in(list).into_iter().collect()
}
/// KiCad has both for nothing.
fn plain(said: &str) -> &str {
    if said == "~" { "" } else { said }
}

/// Where the pins of a unit are, by their numbers.
fn pins_at(copy: &Draft, unit: usize, style: usize) -> HashMap<String, [f64; 2]> {
    let on = |i: &&Item| i.kind == "pin" && (i.unit == 0 || i.unit == unit) && (i.style == 0 || i.style == style);
    copy.items.iter().filter(on).map(|i| (i.number.clone(), i.points[0])).collect()
}

/// How far another symbol has to go for all pins that both have to be where they were, if they can be.
fn shift(old: &HashMap<String, [f64; 2]>, new: &HashMap<String, [f64; 2]>) -> [f64; 2] {
    let mut all = old.iter().filter_map(|(n, a)| new.get(n).map(|b| [a[0] - b[0], a[1] - b[1]]));
    let Some(first) = all.next() else { return [0.0; 2] };
    if all.all(|d| (d[0] - first[0]).hypot(d[1] - first[1]) < 1e-5) { first } else { [0.0; 2] }
}

/// The symbol that a sheet has with it, and the one that it gets.
struct Copies<'c> {
    old: List<'c>,
    new: List<'c>,
    was: Draft,
    is: Draft,
    text: &'c Text,
}

impl<'c> Copies<'c> {
    fn of(old: &'c str, new: &'c Text) -> Result<Self, Refused> {
        Ok(Copies { old: parse(old).map_err(broken)?, new: parse(new).map_err(broken)?, was: Draft::read(old)?, is: Draft::read(new)?, text: new })
    }

    /// Whether texts that KiCad has put beside it can go on being there.
    fn same_shape(&self) -> bool {
        let (gone, added) = only(&self.was.items, &self.is.items, crate::compare::same_item);
        gone.is_empty() && added.is_empty()
    }
}

/// The new symbol by itself where the old one is, turned and mirrored like it.
fn in_place(copies: &Copies, list: &List, unit: usize, style: usize, set: &HashMap<String, String>) -> Result<Text, Refused> {
    let library = Text::from(format!("(lib_symbols {})", &**copies.text));
    let library = parse(&library).map_err(broken)?;
    let fresh = crate::part::in_middle(copies.text, unit, style, Some(set))?;
    let (wanted, at) = crate::place_sheet::turned_symbol(list).zip(list.get("at").and_then(point)).ok_or_else(|| wrong("A symbol has no place."))?;
    for (mirrored, quarters) in [false, true].into_iter().flat_map(|m| (0..4).map(move |q| (m, q))) {
        let about = [0.0; 2];
        let steps = mirrored.then_some(Step::Mirror { about, down: false }).into_iter().chain((quarters > 0).then(|| Step::Turn { about, by: f64::from(quarters) * 90.0 }));
        let mut piece = fresh.clone();
        for step in steps {
            piece = crate::place_sheet::place(&piece, step, Some(&library)).map_err(wrong)?;
        }
        if crate::place_sheet::turned_symbol(&parse(&piece).map_err(broken)?) == Some(wanted) {
            return crate::place_sheet::place(&piece, Step::Move(at.map(|v| v as f64 / 1e6)), Some(&library)).map_err(wrong);
        }
    }
    Err(wrong("A symbol is turned in a way that BoardView doesn't know."))
}

fn symbol_merged(piece: &Text, copies: &Copies, new: &New, take: &Take, new_id: &mut dyn FnMut() -> String) -> Result<(Text, Differs), Refused> {
    let list = parse(piece).map_err(broken)?;
    let number = |name: &str| text_of(&list, name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
    let (unit, mut style) = (number("unit"), number("body_style"));
    let called = |name: &str| says_of(&list).get(name).cloned().unwrap_or_default();
    let units = crate::stock::units_of(&copies.new);
    if unit > units {
        return Err(wrong(format!("{} is unit {unit}, and {} has {}.", called("Reference"), new.name, if units == 1 { "only one".into() } else { format!("only {units}") })));
    }
    let (before, after) = (says_of(&copies.old), says_of(&copies.new));
    let (mut changes, mut differs, mut set) = (Changes::default(), Differs { changes: symbol_differs(&copies.was, &copies.is), ..Differs::default() }, HashMap::new());
    if style > 1 && !copies.is.demorgan && copies.is.styles.len() < style {
        style = 1;
        if let Some(a) = list.get("body_style").and_then(|l| l.atom(1)) {
            changes.atom(a, "1");
        }
    }

    // What each field says. None if it goes with the part that was there.
    let mut values: Vec<(&List, String, Option<String>)> = Vec::new();
    for property in list.all("property") {
        let Some((name, said)) = field_in(property) else { continue };
        let (was, is) = (before.get(&name), after.get(&name));
        let unchanged = was.is_some_and(|w| plain(w) == plain(&said));
        let fits = || {
            copies.is.fields.iter().find(|f| f.name == "ki_fp_filters").is_none_or(|f| {
                let filters: Vec<String> = f.said.split_whitespace().map(Into::into).collect();
                let (library, footprint) = said.split_once(':').unwrap_or(("", &said));
                filters.is_empty() || crate::part::fits(&filters, library, footprint)
            })
        };
        let value = match is {
            _ if name == "Reference" => Some(said.clone()),
            None if new.swap && unchanged => None,
            None => Some(said.clone()),
            // Most symbols have none. The part is on the board with the one that it has.
            Some(is) if new.swap && name == "Footprint" && plain(is).is_empty() && !take.fields.contains(&name) => Some(said.clone()),
            Some(is) if unchanged || take.fields.contains(&name) || (new.swap && name == "Footprint" && !fits()) => {
                Some(if plain(is) == plain(&said) { said.clone() } else { is.clone() })
            }
            Some(is) => {
                if plain(is) != plain(&said) {
                    differs.fields.push(name.clone());
                }
                Some(said.clone())
            }
        };
        if let Some(value) = &value {
            set.insert(name.clone(), value.clone());
        }
        values.push((property, name, value));
    }
    let fresh = in_place(copies, &list, unit, style, &set)?;
    let fresh_list = parse(&fresh).map_err(broken)?;
    let fresh_field = |name: &str| fresh_list.all("property").find(|p| field_in(p).is_some_and(|(n, _)| n == name));
    let by_kicad = text_of(&list, "fields_autoplaced").as_deref() == Some("yes");
    let shown = |p: &List| text_of(p, "hide").as_deref() != Some("yes");
    for (property, name, value) in &values {
        let Some(value) = value else {
            changes.set(property.at.clone(), "");
            continue;
        };
        let look = fresh_field(name).filter(|f| {
            let lists = |l: &List, text: &str| ["at", "effects", "hide", "show_name"].map(|n| l.get(n).map(|l| text[l.at.clone()].split_whitespace().collect::<String>()));
            (shown(f) || shown(property)) && lists(f, &fresh) != lists(property, piece)
        });
        differs.looks |= look.is_some() && !by_kicad;
        match look.filter(|_| take.looks) {
            Some(look) => changes.set(property.at.clone(), saying(&fresh[look.at.clone()], value)?),
            None => {
                let first = if property.atom(1).is_some_and(|a| a.text == "private") { 3 } else { 2 };
                if let Some(a) = property.atom(first).filter(|a| a.value() != *value) {
                    changes.atom(a, quote(value));
                }
            }
        }
    }
    let end = values.last().map_or(list.at.end - 1, |(p, ..)| p.at.end);
    let more: String = fresh_list
        .all("property")
        .filter(|p| field_in(p).is_some_and(|(n, _)| !values.iter().any(|(_, name, _)| *name == n)))
        .map(|p| format!(" {}", &fresh[p.at.clone()]))
        .collect();
    if !more.is_empty() {
        changes.set(end..end, more);
    }
    // Whether it is in the parts list and so on, unless that was changed here.
    for (flag, usual) in [("exclude_from_sim", "no"), ("in_bom", "yes"), ("on_board", "yes"), ("in_pos_files", "yes")] {
        let of = |l: &List| text_of(l, flag).unwrap_or_else(|| usual.into());
        if let Some(a) = list.get(flag).and_then(|l| l.atom(1)).filter(|a| a.text == of(&copies.old) && a.text != of(&copies.new)) {
            changes.atom(a, of(&copies.new));
        }
    }
    let mut done = changes.done(piece);
    if new.swap {
        let by = shift(&pins_at(&copies.was, unit, style), &pins_at(&copies.is, unit, style));
        if let Some([[a, b], [c, d]]) = crate::place_sheet::turned_symbol(&list).filter(|_| by != [0.0; 2]) {
            let [x, y] = by.map(|v| (v * 1e6).round() as i64);
            done = crate::place_sheet::place(&done, Step::Move([x * a + y * c, x * b + y * d].map(|v| v as f64 / 1e6)), None).map_err(wrong)?;
        }
    }
    done = crate::stock::with_pins(&done, &crate::stock::pins_of(&copies.new), new_id)?;
    if by_kicad && !copies.same_shape() {
        // KiCad goes by the name of the copy.
        let library = Text::from(format!("(lib_symbols {})", &**copies.text));
        let to = crate::stock::drawn_by(&done, &new.name, &new.name)?;
        let arranged = crate::arrange::arrange(to, Some(&parse(&library).map_err(broken)?));
        done = arranged;
    }
    Ok((done, differs))
}

// ---------------------------------------------------------------------------------------------------------------- both

/// What a symbol or a footprint says that it is, such as Device:R.
fn name_of(piece: &str) -> Option<String> {
    let list = parse(piece).ok()?;
    match list.name() {
        "footprint" => Some(word(&list, 1)),
        "symbol" => text_of(&list, "lib_id"),
        _ => None,
    }
}

fn parts<'f>(file: &'f File, ids: Option<&'f HashSet<String>>) -> impl Iterator<Item = (usize, String, &'f Text)> {
    let wanted = move |p: &str| ids.is_none_or(|ids| p.split('"').any(|w| ids.contains(w)));
    let all = file.pieces().iter().enumerate().filter(move |(_, p)| matches!(kind_of(p), "symbol" | "footprint") && wanted(p));
    all.filter_map(move |(n, p)| Some((n, id_of(p).filter(|id| ids.is_none_or(|ids| ids.contains(id)))?, p)))
}

/// Which symbols and footprints of libraries a design has.
pub fn names_used(project: &Project, ids: Option<&HashSet<String>>) -> Vec<(Kind, String)> {
    let mut all: Vec<(Kind, String)> = project.files().flat_map(|(_, f)| parts(f, ids).filter_map(|(.., p)| Some((f.kind(), name_of(p)?)))).collect();
    all.sort_by(|a, b| ((a.0 == Kind::Board), &a.1).cmp(&((b.0 == Kind::Board), &b.1)));
    all.dedup();
    all
}

/// Parts of a design that are the same, and what there is between them and their library.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Compared {
    /// It is a symbol on a sheet, and not a footprint on a board.
    pub symbol: bool,
    pub name: String,
    pub ids: Vec<String>,
    #[serde(flatten)]
    pub differs: Differs,
    /// Why it can't be compared.
    pub problem: Option<String>,
}

/// The copy of a sheet with this name.
fn copy_in<'l, 'a>(library: &'l List<'a>, key: &str) -> Option<&'l List<'a>> {
    library.all("symbol").find(|s| s.atom(1).is_some_and(|a| a.value() == key))
}
fn library_in(file: &File) -> Option<(usize, &Text)> {
    file.pieces().iter().enumerate().find(|(_, p)| kind_of(p) == "lib_symbols")
}

/// Compares parts with their libraries. `from` gives what one is there: the text of a footprint's file, or a whole symbol.
pub fn compare(project: &Project, from: &dyn Fn(Kind, &str) -> Result<String, String>, ids: Option<&HashSet<String>>) -> Vec<Compared> {
    // Those with the same difference are one.
    let mut all: BTreeMap<(bool, String, Vec<String>), Compared> = BTreeMap::new();
    let mut none = String::new;
    for (_, file) in project.files().filter(|(_, f)| matches!(f.kind(), Kind::Sheet | Kind::Board)) {
        let (place_on, board) = (on(file), file.kind() == Kind::Board);
        let library = library_in(file).and_then(|(_, p)| Some((p, parse(p).ok()?)));
        for (_, id, piece) in parts(file, ids) {
            let Some(name) = name_of(piece) else { continue };
            let mut look = || -> Result<(Differs, Option<String>), String> {
                let new = New { name: name.clone(), text: from(file.kind(), &name)?, ..New::default() };
                let said = |e: Refused| e.to_string();
                if board {
                    let at_home = home(piece, &place_on).map_err(said)?;
                    return Ok((merged(piece, &at_home, &place_on, &new, None, &mut none).map_err(said)?.differs, None));
                }
                let (text, list) = library.as_ref().ok_or("The sheet has no symbols of its own.")?;
                let key = parse(piece).ok().and_then(|l| symbol_of(&l)).unwrap_or_default();
                let old = copy_in(list, &key).ok_or_else(|| format!("The sheet doesn't have {key}."))?;
                let new_text = whole_in_sheet(&new).map_err(said)?;
                let copies = Copies::of(&text[old.at.clone()], &new_text).map_err(said)?;
                // All units of a part are in the same row, also if only one of them is in the way.
                Ok(match symbol_merged(piece, &copies, &new, &Take::default(), &mut none) {
                    Ok((_, differs)) => (differs, None),
                    Err(why) => (Differs { changes: symbol_differs(&copies.was, &copies.is), ..Differs::default() }, Some(said(why))),
                })
            };
            let (differs, problem) = look().unwrap_or_else(|why| (Differs::default(), Some(why)));
            let it = all.entry((board, name.clone(), differs.changes.clone())).or_insert_with(|| Compared {
                symbol: !board,
                name,
                ids: vec![],
                differs: Differs { changes: differs.changes, ..Differs::default() },
                problem: None,
            });
            it.ids.push(id);
            it.problem = it.problem.take().or(problem);
            it.differs.looks |= differs.looks;
            for field in differs.fields {
                if !it.differs.fields.contains(&field) {
                    it.differs.fields.push(field);
                }
            }
        }
    }
    all.into_values().collect()
}

/// Brings parts up to date, or puts others in their place. `from` says what goes where one of that name is. Gives how many have changed.
pub fn update(work: &mut Work, ids: &[String], from: &dyn Fn(Kind, &str) -> Result<New, String>, take: &Take, new_id: &mut dyn FnMut() -> String) -> Result<usize, Refused> {
    let ids: HashSet<String> = ids.iter().cloned().collect();
    let files: Vec<(PathBuf, File)> = work.files().filter(|(_, f)| matches!(f.kind(), Kind::Sheet | Kind::Board)).map(|(p, f)| (p.to_path_buf(), f.clone())).collect();
    let (mut found, mut count) = (0, 0);
    for (path, file) in files {
        let all: Vec<(usize, Text)> = parts(&file, Some(&ids)).map(|(n, _, p)| (n, p.clone())).collect();
        if all.is_empty() {
            continue;
        }
        can_use(&file)?;
        found += all.len();
        let wanted = |piece: &Text| from(file.kind(), &name_of(piece).unwrap_or_default()).map_err(wrong);
        let mut put = |work: &mut Work, n: usize, piece: Text| {
            count += usize::from(piece != file.pieces()[n]);
            work.replace(&path, n..n + 1, vec![piece])
        };
        if file.kind() == Kind::Board {
            let place_on = on(&file);
            for (n, piece) in all {
                let new = wanted(&piece)?;
                let name = || fields_in(&parse(&piece).expect("it was read")).into_iter().find(|(n, _)| n == "Reference").map(|(_, v)| v).unwrap_or_default();
                let done = home(&piece, &place_on).and_then(|h| merged(&piece, &h, &place_on, &new, Some(take), new_id)).map_err(|e| wrong(format!("{}: {e}", name())))?;
                let same = done.differs.changes.is_empty() && !new.swap && !(take.looks && done.differs.looks);
                if !same {
                    put(work, n, done.text)?;
                }
            }
            continue;
        }
        let (at, library) = library_in(&file).ok_or_else(|| wrong("The sheet has no symbols of its own."))?;
        // By the copy that they have and the one that they get.
        let mut groups: BTreeMap<(String, String), Vec<(usize, Text)>> = BTreeMap::new();
        for (n, piece) in all {
            let list = parse(&piece).map_err(broken)?;
            groups.entry((symbol_of(&list).unwrap_or_default(), text_of(&list, "lib_id").unwrap_or_default())).or_default().push((n, piece.clone()));
        }
        let changing: HashSet<usize> = groups.values().flatten().map(|(n, _)| *n).collect();
        let others: HashSet<String> = parts(&file, None).filter(|(n, ..)| !changing.contains(n)).filter_map(|(.., p)| symbol_of(&parse(p).ok()?)).collect();
        let free: Vec<String> = groups.keys().map(|(key, _)| key.clone()).filter(|key| !others.contains(key)).collect();
        let before = parse(library).map_err(broken)?;
        // Those that nobody is drawn as any more go first, so that their names are free.
        let mut shelf = Shelf::read(library, &free)?;
        for ((key, name), all) in &groups {
            let new = from(Kind::Sheet, name).map_err(wrong)?;
            let old = copy_in(&before, key).ok_or_else(|| wrong(format!("The sheet doesn't have {key}.")))?;
            let text = whole_in_sheet(&new)?;
            let copies = Copies::of(&library[old.at.clone()], &text)?;
            let to = shelf.put(text.trim(), &new.name)?;
            for (n, piece) in all {
                let (done, _) = symbol_merged(piece, &copies, &new, take, new_id)?;
                put(work, *n, crate::stock::drawn_by(&done, &new.name, &to)?)?;
            }
        }
        work.replace(&path, at..at + 1, vec![shelf.text()?])?;
    }
    if found == 0 {
        return Err(wrong("What was to be changed is no longer there."));
    }
    Ok(count)
}

/// A part as it is in the design and in its library, one over the other: for the page to draw.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Overlay {
    /// What is the same, what only the design has, and what only the library has.
    pub same: String,
    pub here: String,
    pub there: String,
    /// The unit of the symbol, all that there are, and those with a difference.
    pub unit: usize,
    pub units: usize,
    pub others: Vec<usize>,
}

/// What there is to see of the difference between a part and its library. Without a unit it is the first one with a difference.
pub fn overlay(project: &Project, id: &str, from: &dyn Fn(Kind, &str) -> Result<String, String>, unit: Option<usize>) -> Result<Overlay, Refused> {
    let ids = HashSet::from([id.to_string()]);
    let (file, piece) = project.files().find_map(|(_, f)| parts(f, Some(&ids)).next().map(|(.., p)| (f, p))).ok_or_else(|| wrong("The part is no longer there."))?;
    let name = name_of(piece).unwrap_or_default();
    let new = New { text: from(file.kind(), &name).map_err(wrong)?, name, ..New::default() };
    if file.kind() == Kind::Board {
        let of = |text: &str| Ok::<_, Refused>(bits(text, text)?.into_iter().filter(|b| b.name == "pad" || is_drawn(&b.name)).collect::<Vec<_>>());
        let (library, name) = new.name.split_once(':').unwrap_or(("", &new.name));
        let (here, there) = (of(&home(piece, &on(file))?)?, of(&footprint_to_place(&new.text, library, name)?)?);
        let same = |a: &Bit, b: &Bit| {
            if a.name == "pad" {
                a.mark.number == b.mark.number && b.name == "pad" && same_pad(a, b).iter().all(|d| *d == "rules")
            } else {
                b.name != "pad" && same_drawn(&a.mark, &b.mark)
            }
        };
        let (gone, added) = only(&here, &there, same);
        let drawn = |all: &[Bit], which: &dyn Fn(usize) -> bool| {
            let inside: String = all.iter().enumerate().filter(|(n, _)| which(*n)).map(|(_, b)| format!(" {}", b.home)).collect();
            format!("(footprint {} (layer \"F.Cu\"){inside})\n", quote(name))
        };
        return Ok(Overlay {
            same: drawn(&here, &|n| !gone.contains(&n)),
            here: drawn(&here, &|n| gone.contains(&n)),
            there: drawn(&there, &|n| added.contains(&n)),
            ..Overlay::default()
        });
    }
    let list = parse(piece).map_err(broken)?;
    let (_, library) = library_in(file).ok_or_else(|| wrong("The sheet has no symbols of its own."))?;
    let (key, library_list) = (symbol_of(&list).unwrap_or_default(), parse(library).map_err(broken)?);
    let old = copy_in(&library_list, &key).ok_or_else(|| wrong(format!("The sheet doesn't have {key}.")))?;
    let (mut was, mut is) = (Draft::read(&library[old.at.clone()])?, Draft::read(&whole_in_sheet(&new)?)?);
    let same_field = |a: &Item, b: &Item| a.name == b.name && a.said == b.said && a.hidden == b.hidden;
    let fields = only(&was.fields, &is.fields, same_field);
    let items = only(&was.items, &is.items, crate::compare::same_item);
    let units = was.units.iter().chain(&is.units).map(|u| u.unit).max().unwrap_or(1).max(1);
    let mut others: Vec<usize> =
        items.0.iter().map(|n| was.items[*n].unit).chain(items.1.iter().map(|n| is.items[*n].unit)).flat_map(|u| if u == 0 { (1..=units).collect() } else { vec![u] }).collect();
    others.sort();
    others.dedup();
    let own = text_of(&list, "unit").and_then(|u| u.parse().ok()).unwrap_or(1);
    let unit = unit.unwrap_or_else(|| if others.contains(&own) { own } else { others.first().copied().unwrap_or(own) });
    // The name of the library and its part has nothing to do with how it is drawn.
    (was.name, is.name) = ("X".into(), "X".into());
    let drawn = |of: &Draft, fields: &dyn Fn(usize) -> bool, items: &dyn Fn(usize) -> bool| {
        let pick = |all: &[Item], which: &dyn Fn(usize) -> bool| all.iter().enumerate().filter(|(n, _)| which(*n)).map(|(_, i)| i.clone()).collect::<Vec<_>>();
        let some = Draft { fields: pick(&of.fields, fields), items: pick(&of.items, items), ..of.clone() };
        crate::part::symbol_to_draw(&some.text()?, unit, 1)
    };
    Ok(Overlay {
        same: drawn(&was, &|n| !fields.0.contains(&n), &|n| !items.0.contains(&n))?,
        here: drawn(&was, &|n| fields.0.contains(&n), &|n| items.0.contains(&n))?,
        there: drawn(&is, &|n| fields.1.contains(&n), &|n| items.1.contains(&n))?,
        unit,
        units,
        others,
    })
}

/// The ids of the symbols on sheets or of the footprints on boards that are the one with this name.
pub fn those_called<'f>(files: impl Iterator<Item = (&'f std::path::Path, &'f File)>, kind: Kind, name: &str) -> Vec<String> {
    let all = files.filter(|(_, f)| f.kind() == kind).flat_map(|(_, f)| parts(f, None));
    all.filter(|(.., p)| name_of(p).as_deref() == Some(name)).map(|(_, id, _)| id).collect()
}

/// What wouldn't be connected any more with another part in the place of some. Nothing if all of it would be.
pub fn loses(project: &Project, ids: &[String], new: &New) -> Result<Vec<String>, Refused> {
    let ids: HashSet<String> = ids.iter().cloned().collect();
    let short = new.name.split_once(':').map_or(&*new.name, |(_, n)| n);
    let (mut gone, mut off): (BTreeMap<String, String>, Vec<String>) = Default::default();
    let mut pins = false;
    for (_, file) in project.files() {
        for (_, _, piece) in parts(file, Some(&ids)) {
            let list = parse(piece).map_err(broken)?;
            if file.kind() == Kind::Board {
                let other = parse(new.text.trim()).map_err(broken)?;
                let there: HashSet<String> = other.all("pad").map(|p| word(p, 1)).collect();
                let on_net = |p: &&List| p.get("net").map(|n| word(n, 1)).filter(|n| !n.is_empty() && !n.starts_with("unconnected-"));
                gone.extend(list.all("pad").filter_map(|p| Some((word(p, 1), on_net(&p)?))).filter(|(number, _)| !there.contains(number)));
                continue;
            }
            pins = true;
            let (_, library) = library_in(file).ok_or_else(|| wrong("The sheet has no symbols of its own."))?;
            let library_list = parse(library).map_err(broken)?;
            let old = symbol_of(&list).and_then(|key| copy_in(&library_list, &key)).ok_or_else(|| wrong("The sheet doesn't have the symbol."))?;
            let (was, is) = (Draft::read(&library[old.at.clone()])?, Draft::read(&whole_in_sheet(new)?)?);
            let number = |name: &str| text_of(&list, name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
            let (here, there) = (pins_at(&was, number("unit"), number("body_style")), pins_at(&is, number("unit"), number("body_style")));
            let by = shift(&here, &there);
            for (number, a) in here {
                match there.get(&number) {
                    None => _ = gone.insert(number, String::new()),
                    Some(b) if (b[0] + by[0] - a[0]).hypot(b[1] + by[1] - a[1]) > 1e-5 => off.push(number),
                    Some(_) => {}
                }
            }
        }
    }
    let what = |n: usize| format!("{}{}", if pins { "pin" } else { "pad" }, if n == 1 { "" } else { "s" });
    let mut numbers: Vec<String> = gone.keys().cloned().collect();
    numbers.sort_by(|a, b| crate::pins::natural(a, b));
    off.sort_by(|a, b| crate::pins::natural(a, b));
    off.dedup();
    let mut said = Vec::new();
    if !numbers.is_empty() {
        let mut nets: Vec<String> = Vec::new();
        for net in numbers.iter().map(|n| &gone[n]).filter(|n| !n.is_empty()) {
            if !nets.contains(net) {
                nets.push(net.clone());
            }
        }
        let on = if nets.is_empty() { String::new() } else { format!(", which {} on {}", if numbers.len() == 1 { "is" } else { "are" }, listed(&nets)) };
        said.push(format!("{short} has no {} {}{on}.", what(numbers.len()), listed(&numbers)));
    }
    if !off.is_empty() {
        let name = what(off.len()).replacen('p', "P", 1);
        said.push(if off.len() == 1 {
            format!("{name} {} is somewhere else, where its wire doesn't end.", off[0])
        } else {
            format!("{name} {} are somewhere else, where their wires don't end.", listed(&off))
        });
    }
    Ok(said)
}
