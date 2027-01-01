//! A symbol of a library as something to edit: its fields, what is drawn of it, and its pins. Each thing keeps the text that
//! it was read from, and only what was changed is put in there, so that nothing is lost that BoardView doesn't know.
//! Here y goes down, as on a sheet. In the file it goes up.

use crate::layout::{number, quote, tidy};
use crate::pins::natural;
use crate::place::{Changes, value};
use crate::project::Refused;
use crate::sexpr::{List, parse};
use crate::text::Text;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const TEXT: f64 = 1.27;
/// How far the names of pins are from its body, if nothing is said.
const OFFSET: f64 = 0.508;
/// Pins of KiCad's own symbols are all on it.
pub const GRID: f64 = 1.27;

/// What a pin can do, in KiCad's words.
pub const DOES: [&str; 12] =
    ["input", "output", "bidirectional", "tri_state", "passive", "free", "unspecified", "power_in", "power_out", "open_collector", "open_emitter", "no_connect"];
pub const SHAPES: [&str; 9] = ["line", "inverted", "clock", "inverted_clock", "input_low", "clock_low", "output_low", "edge_clock_high", "non_logic"];

/// Another thing that a pin can be used for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Other {
    pub name: String,
    pub does: String,
    pub shape: String,
}

/// A pin, a field, or something drawn. Which of these count depends on its kind, and the others are as good as empty.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Item {
    /// KiCad's word for it: pin, property, rectangle, polyline, circle, arc, bezier, text or text_box. Anything else is kept as it is.
    pub kind: String,
    /// 0 is for all units, and for all ways to draw it.
    pub unit: usize,
    pub style: usize,
    /// The corners, or where it is. A text box has two corners, and an arc its two ends with a point between them.
    pub points: Vec<[f64; 2]>,
    /// In degrees against the clock. A pin points to the body: 0 is to the right.
    pub angle: f64,
    /// Of a circle, or of the corners of a rectangle.
    pub radius: f64,
    /// Of the line. 0 is the usual one.
    pub width: f64,
    pub dash: String,
    /// "none", "outline" for the colour of the line, "background" for the body's.
    pub fill: String,
    /// Of a pin or a field.
    pub name: String,
    pub number: String,
    /// The text, or the value of a field.
    pub said: String,
    pub does: String,
    pub shape: String,
    pub others: Vec<Other>,
    pub length: f64,
    /// How high the text is, or the name of a pin.
    pub size: f64,
    pub number_size: f64,
    pub bold: bool,
    pub italic: bool,
    /// Such as "left bottom". Nothing is the middle.
    pub justify: String,
    pub hidden: bool,
    /// Of a field: its name is shown with its value.
    pub named: bool,
    /// As it was read. Nothing for a new one.
    pub text: String,
}

/// One that is part of every unit, or of one, in one way to draw it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    pub unit: usize,
    pub style: usize,
    /// What the unit is called, if it isn't just A.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Draft {
    pub name: String,
    /// The symbol in the same library that it is drawn as. It has nothing but fields of its own then.
    pub like: Option<String>,
    /// "global" or "local" if it is for a net, such as GND.
    pub power: String,
    /// KiCad's second way to draw a gate.
    pub demorgan: bool,
    /// What its ways to be drawn are called, if it has others.
    pub styles: Vec<String>,
    pub numbers_hidden: bool,
    pub names_hidden: bool,
    /// How far the names of the pins are inside its body. With 0 they are outside.
    pub names_offset: f64,
    /// None if it isn't said, as for one that is drawn as another.
    pub exclude_from_sim: Option<bool>,
    pub in_bom: Option<bool>,
    pub on_board: Option<bool>,
    pub in_pos_files: Option<bool>,
    /// Pins with the same number are connected.
    pub jumpers: Option<bool>,
    pub fields: Vec<Item>,
    pub units: Vec<Unit>,
    pub items: Vec<Item>,
    /// What BoardView doesn't know, before the fields and after the units.
    pub first: Vec<String>,
    pub last: Vec<String>,
    /// As it was read.
    pub text: String,
}

impl Default for Draft {
    fn default() -> Self {
        Draft {
            name: String::new(),
            like: None,
            power: String::new(),
            demorgan: false,
            styles: vec![],
            numbers_hidden: false,
            names_hidden: false,
            names_offset: OFFSET,
            exclude_from_sim: None,
            in_bom: None,
            on_board: None,
            in_pos_files: None,
            jumpers: None,
            fields: vec![],
            units: vec![],
            items: vec![],
            first: vec![],
            last: vec![],
            text: String::new(),
        }
    }
}

fn wrong(why: impl Into<String>) -> Refused {
    Refused::Missing(why.into())
}
fn word(list: &List, n: usize) -> String {
    list.atom(n).map(|a| a.value().into_owned()).unwrap_or_default()
}
fn says(list: &List, name: &str) -> String {
    list.get(name).map(|l| word(l, 1)).unwrap_or_default()
}
fn yes(list: &List, name: &str) -> bool {
    list.get(name).is_some_and(|l| l.atom(1).is_none_or(|a| a.text == "yes"))
}
fn says_yes(list: &List, name: &str) -> Option<bool> {
    list.get(name).map(|_| yes(list, name))
}
/// A point, with y the other way around.
fn spot(list: &List) -> [f64; 2] {
    [value(list, 1).unwrap_or(0.0), -value(list, 2).unwrap_or(0.0) + 0.0]
}
fn amount(list: &List, name: &str) -> f64 {
    list.get(name).and_then(|l| value(l, 1)).unwrap_or(0.0)
}
fn lists<'l, 'a>(list: &'l List<'a>, path: &[&str]) -> Option<&'l List<'a>> {
    path.iter().try_fold(list, |l, name| l.get(name))
}
fn height(list: &List) -> f64 {
    lists(list, &["effects", "font", "size"]).and_then(|l| value(l, 1)).unwrap_or(TEXT)
}

/// A text in a symbol has its angle in tenths of a degree. Nothing else has.
fn tenths(kind: &str) -> f64 {
    if kind == "text" { 10.0 } else { 1.0 }
}

fn read_item(text: &str, unit: usize, style: usize) -> Result<Item, Refused> {
    let list = parse(text).map_err(|e| wrong(format!("The symbol can't be read: {e}.")))?;
    let mut it = Item { kind: list.name().into(), unit, style, text: text.trim().into(), ..Item::default() };
    let at = |name: &str| list.get(name).map(spot).unwrap_or_default();
    let points = |names: &[&str]| names.iter().map(|n| at(n)).collect::<Vec<_>>();
    it.points = match &*it.kind {
        "rectangle" => points(&["start", "end"]),
        "arc" => points(&["start", "mid", "end"]),
        "circle" => points(&["center"]),
        "polyline" | "bezier" => list.get("pts").map(|p| p.all("xy").map(spot).collect()).unwrap_or_default(),
        "pin" | "property" | "text" => points(&["at"]),
        "text_box" => {
            let ([x, y], [w, h]) = (at("at"), at("size"));
            vec![[x, y], [x + w, y + h]]
        }
        _ => return Ok(it),
    };
    (it.radius, it.length, it.hidden) = (amount(&list, "radius"), amount(&list, "length"), yes(&list, "hide"));
    it.angle = list.get("at").and_then(|l| value(l, 3)).unwrap_or(0.0) / tenths(&it.kind);
    if let Some(stroke) = list.get("stroke") {
        (it.width, it.dash) = (amount(stroke, "width"), says(stroke, "type"));
    }
    it.fill = list.get("fill").map(|f| says(f, "type")).unwrap_or_default();
    match &*it.kind {
        "pin" => {
            (it.does, it.shape) = (word(&list, 1), word(&list, 2));
            let named = |name: &str| list.get(name).map_or_else(|| (String::new(), TEXT), |l| (word(l, 1), height(l)));
            ((it.name, it.size), (it.number, it.number_size)) = (named("name"), named("number"));
            it.others = list.all("alternate").map(|a| Other { name: word(a, 1), does: word(a, 2), shape: word(a, 3) }).collect();
        }
        "property" | "text" | "text_box" => {
            let first = if it.kind == "property" && list.atom(1).is_some_and(|a| a.text == "private") { 2 } else { 1 };
            if it.kind == "property" {
                (it.name, it.said, it.named) = (word(&list, first), word(&list, first + 1), yes(&list, "show_name"));
            } else {
                it.said = word(&list, 1);
            }
            it.size = height(&list);
            if let Some(effects) = list.get("effects") {
                let font = |name| effects.get("font").is_some_and(|f| yes(f, name));
                (it.bold, it.italic) = (font("bold"), font("italic"));
                it.justify = effects.get("justify").map(|j| crate::place::atoms(j).map(|a| a.value().into_owned()).collect::<Vec<_>>().join(" ")).unwrap_or_default();
            }
        }
        _ => {}
    }
    Ok(it)
}

/// What a new one of its kind starts from.
fn beginning(it: &Item) -> String {
    let font = "(effects (font (size 1.27 1.27)))";
    let lines = "(stroke (width 0) (type default)) (fill (type none))";
    match &*it.kind {
        "pin" => format!("(pin unspecified line (at 0 0 0) (length 0) (name \"\" {font}) (number \"\" {font}))"),
        "property" => format!("(property {} \"\" (at 0 0 0) (show_name no) (do_not_autoplace no) {font})", quote(&it.name)),
        "text" => format!("(text \"\" (at 0 0 0) {font})"),
        "text_box" => format!("(text_box \"\" (at 0 0 0) (size 0 0) (margins 0.9525 0.9525 0.9525 0.9525) {lines} {font})"),
        "rectangle" => format!("(rectangle (start 0 0) (end 0 0) {lines})"),
        "circle" => format!("(circle (center 0 0) (radius 0) {lines})"),
        "arc" => format!("(arc (start 0 0) (mid 0 0) (end 0 0) {lines})"),
        kind => format!("({kind} (pts (xy 0 0)) {lines})"),
    }
}

/// The lists in some others, in KiCad's order.
const ORDER: [(&str, &[&str]); 10] = [
    ("pin", &["at", "length", "hide", "name", "number", "alternate"]),
    ("property", &["at", "show_name", "do_not_autoplace", "hide", "effects"]),
    ("text", &["at", "effects"]),
    ("text_box", &["at", "size", "margins", "stroke", "fill", "effects"]),
    ("rectangle", &["start", "end", "radius", "stroke", "fill"]),
    ("name", &["effects"]),
    ("number", &["effects"]),
    ("effects", &["font", "justify", "hide", "href"]),
    ("font", &["face", "size", "line_spacing", "thickness", "bold", "italic", "color"]),
    ("stroke", &["width", "type", "color"]),
];

/// Puts a list in the place of the one with its name, or where KiCad has it. Of two in the same place the last one comes first.
fn put(new: &mut Changes, into: &List, name: &str, text: &str) {
    if let Some(old) = into.get(name) {
        return new.set(old.at.clone(), text);
    }
    let order = ORDER.iter().find(|(n, _)| *n == into.name()).map_or(&[][..], |(_, o)| o);
    let before = order.iter().position(|o| *o == name).map_or(order, |n| &order[..n]);
    let words = (0..).map_while(|n| into.atom(n)).last().map_or(into.at.start + 1, |a| a.range().end);
    let at = into.lists().filter(|l| before.contains(&l.name())).map(|l| l.at.end).max().unwrap_or(words.max(into.at.start + 1 + into.name().len()));
    new.set(at..at, format!(" {text}"));
}

fn write_item(it: &Item) -> Result<String, Refused> {
    let text = if it.text.is_empty() { beginning(it) } else { it.text.clone() };
    let was = read_item(&text, it.unit, it.style)?;
    if was == (Item { text: was.text.clone(), ..it.clone() }) {
        return Ok(text);
    }
    let bad = |e: crate::Fault| wrong(format!("The symbol can't be read: {e}."));
    let list = parse(&text).map_err(bad)?;
    let mut new = Changes::default();
    let point = |name: &str, [x, y]: [f64; 2]| format!("({name} {} {})", number(x), number(-y));
    let (at, turned) = (|n: usize| it.points.get(n).copied().unwrap_or_default(), it.angle != was.angle);
    if it.points != was.points || turned {
        let angle = number(it.angle * tenths(&it.kind));
        match &*it.kind {
            "rectangle" => ["start", "end"].iter().enumerate().for_each(|(n, name)| put(&mut new, &list, name, &point(name, at(n)))),
            // KiCad has them all go with the clock.
            "arc" => {
                let [[a, b], [c, d], [e, f]] = [at(0), at(1), at(2)];
                let back = (c - a) * (f - b) < (d - b) * (e - a);
                ["start", "mid", "end"].iter().enumerate().for_each(|(n, name)| put(&mut new, &list, name, &point(name, at(if back { 2 - n } else { n }))));
            }
            "circle" => put(&mut new, &list, "center", &point("center", at(0))),
            "text_box" => {
                let ([x, y], [u, v]) = (at(0), at(1));
                put(&mut new, &list, "at", &format!("(at {} {} {angle})", number(x), number(-y)));
                put(&mut new, &list, "size", &point("size", [u - x, v - y]));
            }
            "polyline" | "bezier" => put(&mut new, &list, "pts", &format!("(pts {})", it.points.iter().map(|p| point("xy", *p)).collect::<Vec<_>>().join(" "))),
            _ => put(&mut new, &list, "at", &format!("(at {} {} {angle})", number(at(0)[0]), number(-at(0)[1]))),
        }
    }
    let is = |kinds: &[&str]| kinds.contains(&&*it.kind);
    // A corner can't be rounder than the rectangle is wide.
    let most = if it.kind == "rectangle" { ((at(0)[0] - at(1)[0]).abs()).min((at(0)[1] - at(1)[1]).abs()) / 2.0 } else { f64::MAX };
    let radius = it.radius.min(most);
    if radius != was.radius && is(&["circle", "rectangle"]) {
        put(&mut new, &list, "radius", &if radius == 0.0 { String::new() } else { format!("(radius {})", number(radius)) });
    }
    if let Some(stroke) = list.get("stroke") {
        if it.width != was.width {
            put(&mut new, stroke, "width", &format!("(width {})", number(it.width)));
        }
        if it.dash != was.dash {
            put(&mut new, stroke, "type", &format!("(type {})", plain(&it.dash)?));
        }
    }
    if it.fill != was.fill && !is(&["pin", "property", "text"]) {
        put(&mut new, &list, "fill", &format!("(fill (type {}))", plain(&it.fill)?));
    }
    if it.hidden != was.hidden && is(&["pin", "property"]) {
        put(&mut new, &list, "hide", if it.hidden { "(hide yes)" } else { "" });
    }
    if it.length != was.length && is(&["pin"]) {
        put(&mut new, &list, "length", &format!("(length {})", number(it.length)));
    }
    let mut word = |n: usize, with: String| {
        if let Some(a) = list.atom(n) {
            new.atom(a, with);
        }
    };
    match &*it.kind {
        "pin" => {
            word(1, plain(&it.does)?.into());
            word(2, plain(&it.shape)?.into());
            for (name, said, size, before) in [("name", &it.name, it.size, was.size), ("number", &it.number, it.number_size, was.number_size)] {
                let Some(list) = list.get(name) else { continue };
                if let Some(a) = list.atom(1) {
                    new.atom(a, quote(said));
                }
                if size != before {
                    font(&mut new, list, "size", &format!("(size {0} {0})", number(size)));
                }
            }
            if it.others != was.others {
                let mut all = String::new();
                for o in &it.others {
                    all += &format!(" (alternate {} {} {})", quote(&o.name), plain(&o.does)?, plain(&o.shape)?);
                }
                list.all("alternate").for_each(|a| new.set(a.at.clone(), ""));
                let end = list.at.end - 1;
                new.set(end..end, all);
            }
        }
        "property" | "text" | "text_box" => {
            if it.kind == "property" {
                let first = if list.atom(1).is_some_and(|a| a.text == "private") { 2 } else { 1 };
                word(first, quote(&it.name));
                word(first + 1, quote(&it.said));
                if it.named != was.named {
                    put(&mut new, &list, "show_name", if it.named { "(show_name yes)" } else { "(show_name no)" });
                }
            } else {
                word(1, quote(&it.said));
            }
            // From the last one to the first: of two in the same place the last one comes first.
            if it.italic != was.italic {
                font(&mut new, &list, "italic", if it.italic { "(italic yes)" } else { "" });
            }
            if it.bold != was.bold {
                font(&mut new, &list, "bold", if it.bold { "(bold yes)" } else { "" });
            }
            if it.size != was.size {
                font(&mut new, &list, "size", &format!("(size {0} {0})", number(it.size)));
            }
            if it.justify != was.justify
                && let Some(effects) = list.get("effects")
            {
                let words = it.justify.split_whitespace().map(plain).collect::<Result<Vec<_>, _>>()?.join(" ");
                put(&mut new, effects, "justify", &if words.is_empty() { words } else { format!("(justify {words})") });
            }
        }
        _ => {}
    }
    Ok(new.done(&Text::from(text.clone())).to_string())
}

/// A word of KiCad's, which goes into the file without quotes.
fn plain(word: &str) -> Result<&str, Refused> {
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c == '_') { Ok(word) } else { Err(wrong(format!("KiCad has no {word}."))) }
}

fn font(new: &mut Changes, list: &List, name: &str, text: &str) {
    if let Some(font) = lists(list, &["effects", "font"]) {
        put(new, font, name, text);
    }
}

/// KiCad has what is drawn by where it is, then texts, and then the pins by their numbers.
fn in_order(a: &Item, b: &Item) -> std::cmp::Ordering {
    let rank = |i: &Item| match &*i.kind {
        "pin" => 3,
        "text_box" => 2,
        "text" => 1,
        _ => 0,
    };
    let place = |i: &Item| {
        let [x, y] = if i.kind == "arc" { centre(&i.points) } else { i.points.first().copied().unwrap_or_default() };
        ((x * 1e4).round() as i64, (y * 1e4).round() as i64)
    };
    rank(a).cmp(&rank(b)).then_with(|| if a.kind == "pin" && b.kind == "pin" { natural(&a.number, &b.number) } else { place(a).cmp(&place(b)) }).then_with(|| {
        let corners = |i: &Item| i.points.iter().map(|[x, y]| ((x * 1e4).round() as i64, (y * 1e4).round() as i64)).collect::<Vec<_>>();
        let all = |i: &Item| (i.points.len(), corners(i), (i.width * 1e4).round() as i64);
        if rank(a) == 0 && a.kind == b.kind { all(a).cmp(&all(b)) } else { std::cmp::Ordering::Equal }
    })
}

/// Of the circle through three points.
fn centre(points: &[[f64; 2]]) -> [f64; 2] {
    let [[a, b], [c, d], [e, f]] = points else { return points.first().copied().unwrap_or_default() };
    let (twice, [p, q, r]) = (2.0 * (a * (d - f) + c * (f - b) + e * (b - d)), [a * a + b * b, c * c + d * d, e * e + f * f]);
    if twice == 0.0 { [*c, *d] } else { [(p * (d - f) + q * (f - b) + r * (b - d)) / twice, (p * (e - c) + q * (a - e) + r * (c - a)) / twice] }
}

/// `R_1_2` is the first unit, drawn in the second way.
fn unit_of(name: &str) -> (usize, usize) {
    let mut from_end = name.rsplit('_').map(|n| n.parse().unwrap_or(0));
    let style = from_end.next().unwrap_or(0);
    (from_end.next().unwrap_or(0), style)
}

/// Why it can't be the name of a symbol or a footprint.
pub fn wrong_part_name(name: &str) -> Option<&'static str> {
    match name {
        "" => Some("It has to have a name."),
        _ if name.trim() != name => Some("A name can't begin or end with a space."),
        _ if name.contains(|c: char| c.is_control() || ":/\\\"<>|*?".contains(c)) => Some("A name can't have one of : / \\ \" < > | * ? in it."),
        _ => None,
    }
}

impl Draft {
    /// One with nothing in it yet but the fields that every symbol has.
    pub fn new(name: &str) -> Self {
        let field = |name: &str, said: &str, y: f64, hidden| Item {
            kind: "property".into(),
            name: name.into(),
            said: said.into(),
            points: vec![[0.0, y]],
            size: TEXT,
            hidden,
            ..Item::default()
        };
        let yes = Some(true);
        Draft {
            name: name.into(),
            exclude_from_sim: Some(false),
            in_bom: yes,
            on_board: yes,
            in_pos_files: yes,
            jumpers: Some(false),
            fields: vec![
                field("Reference", "U", -1.27, false),
                field("Value", name, 1.27, false),
                field("Footprint", "", 0.0, true),
                field("Datasheet", "", 0.0, true),
                field("Description", "", 0.0, true),
            ],
            last: vec!["(embedded_fonts no)".into()],
            ..Draft::default()
        }
    }

    /// From the text of a symbol, in a library or among those of a sheet.
    pub fn read(text: &str) -> Result<Self, Refused> {
        let list = parse(text).map_err(|e| wrong(format!("The symbol can't be read: {e}.")))?;
        let mut it = Draft { name: word(&list, 1), text: text.trim().into(), ..Draft::default() };
        for l in list.lists() {
            let own = &text[l.at.clone()];
            match l.name() {
                "extends" => it.like = Some(word(l, 1)),
                "power" => it.power = l.atom(1).map_or("global".into(), |a| a.value().into_owned()),
                "body_styles" => {
                    it.demorgan = l.atom(1).is_some_and(|a| a.text == "demorgan");
                    if !it.demorgan {
                        it.styles = crate::place::atoms(l).map(|a| a.value().into_owned()).collect();
                    }
                }
                "pin_numbers" => it.numbers_hidden = yes(l, "hide"),
                "pin_names" => (it.names_hidden, it.names_offset) = (yes(l, "hide"), l.get("offset").and_then(|o| value(o, 1)).unwrap_or(OFFSET)),
                "exclude_from_sim" => it.exclude_from_sim = says_yes(&list, l.name()),
                "in_bom" => it.in_bom = says_yes(&list, l.name()),
                "on_board" => it.on_board = says_yes(&list, l.name()),
                "in_pos_files" => it.in_pos_files = says_yes(&list, l.name()),
                "duplicate_pin_numbers_are_jumpers" => it.jumpers = says_yes(&list, l.name()),
                "property" => it.fields.push(read_item(own, 0, 0)?),
                "symbol" => {
                    let (unit, style) = unit_of(&word(l, 1));
                    it.units.push(Unit { unit, style, name: says(l, "unit_name") });
                    for l in l.lists().filter(|l| l.name() != "unit_name") {
                        it.items.push(read_item(&text[l.at.clone()], unit, style)?);
                    }
                }
                _ if it.units.is_empty() && it.fields.is_empty() => it.first.push(own.into()),
                _ => it.last.push(own.into()),
            }
        }
        Ok(it)
    }

    /// As KiCad would write it, or as it was if nothing has changed.
    pub fn text(&self) -> Result<Text, Refused> {
        if !self.text.is_empty() && Draft::read(&self.text)? == *self {
            return Ok(Text::from(format!("\n\t{}", self.text)));
        }
        self.made()
    }

    fn made(&self) -> Result<Text, Refused> {
        let mut all = format!("(symbol {}", quote(&self.name));
        if let Some(like) = &self.like {
            all += &format!(" (extends {})", quote(like));
        }
        if !self.power.is_empty() {
            all += &format!(" (power {})", plain(&self.power)?);
        }
        if self.demorgan {
            all += " (body_styles demorgan)";
        } else if !self.styles.is_empty() {
            all += &format!(" (body_styles {})", self.styles.iter().map(|s| quote(s)).collect::<Vec<_>>().join(" "));
        }
        if self.numbers_hidden {
            all += " (pin_numbers (hide yes))";
        }
        let far = self.names_offset != OFFSET;
        if far || self.names_hidden {
            let offset = if far { format!("(offset {})", number(self.names_offset)) } else { String::new() };
            all += &format!(" (pin_names {offset} {})", if self.names_hidden { "(hide yes)" } else { "" });
        }
        let flags = [
            ("exclude_from_sim", self.exclude_from_sim),
            ("in_bom", self.in_bom),
            ("on_board", self.on_board),
            ("in_pos_files", self.in_pos_files),
            ("duplicate_pin_numbers_are_jumpers", self.jumpers),
        ];
        for (name, yes) in flags.into_iter().filter_map(|(n, y)| Some((n, y?))) {
            all += &format!(" ({name} {})", if yes { "yes" } else { "no" });
        }
        for text in &self.first {
            all += text;
        }
        for field in &self.fields {
            all += &write_item(field)?;
        }
        // KiCad has them by unit and then by the way to draw it.
        let mut units: BTreeMap<(usize, usize), &str> = self.units.iter().map(|u| ((u.unit, u.style), &*u.name)).collect();
        if self.like.is_none() {
            self.items.iter().for_each(|i| _ = units.entry((i.unit, i.style)).or_default());
        }
        let short = self.name.rsplit(':').next().unwrap_or_default();
        for ((unit, style), name) in units {
            all += &format!(" (symbol {}", quote(&format!("{short}_{unit}_{style}")));
            if !name.is_empty() {
                all += &format!(" (unit_name {})", quote(name));
            }
            let mut inside: Vec<&Item> = self.items.iter().filter(|i| (i.unit, i.style) == (unit, style)).collect();
            inside.sort_by(|a, b| in_order(a, b));
            for item in inside {
                all += &write_item(item)?;
            }
            all.push(')');
        }
        for text in &self.last {
            all += text;
        }
        let text = tidy(&(all + ")"), 1).map_err(|e| wrong(format!("The symbol can't be written: {e}.")))?;
        Ok(Text::from(format!("\n\t{text}")))
    }

    pub fn pins(&self) -> impl Iterator<Item = (usize, &Item)> {
        self.items.iter().enumerate().filter(|(_, i)| i.kind == "pin")
    }
}

/// Something that is probably wrong with a part.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Complaint {
    pub what: String,
    /// Which ones it is about.
    pub items: Vec<usize>,
}

/// "3, 4 and 5", and not more than a few.
fn listed(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [some @ .., last] if all.len() <= 6 => format!("{} and {last}", some.join(", ")),
        _ => format!("{} and {} more", all[..5].join(", "), all.len() - 5),
    }
}

/// What is probably wrong with it.
pub fn complaints(it: &Draft) -> Vec<Complaint> {
    let mut all = Vec::new();
    let meet = |a: usize, b: usize| a == b || a == 0 || b == 0;
    let pins: Vec<_> = it.pins().collect();
    if it.jumpers != Some(true) {
        let mut by_number: BTreeMap<String, Vec<(usize, &Item)>> = BTreeMap::new();
        for (n, p) in &pins {
            crate::contents::numbers(&p.number).into_iter().filter(|n| !n.is_empty()).for_each(|number| by_number.entry(number).or_default().push((*n, p)));
        }
        for (number, same) in by_number {
            let of: Vec<_> = same.iter().filter(|(n, p)| same.iter().any(|(m, q)| n != m && meet(p.style, q.style))).copied().collect();
            if of.len() > 1 {
                all.push(Complaint {
                    what: format!("{} pins have the number {number}.", ["Two", "Three", "Four"].get(of.len() - 2).map_or_else(|| of.len().to_string(), |s| s.to_string())),
                    items: of.iter().map(|(n, _)| *n).collect(),
                });
            }
        }
    }
    let mut about = |pins: Vec<(usize, &Item)>, one: &str, more: &str| {
        if !pins.is_empty() {
            let names: Vec<_> = pins.iter().map(|(_, p)| if p.number.is_empty() { format!("“{}”", p.name) } else { p.number.clone() }).collect();
            let what = if pins.len() == 1 { format!("Pin {} {one}", names[0]) } else { format!("Pins {} {more}", listed(&names)) };
            all.push(Complaint { what, items: pins.iter().map(|(n, _)| *n).collect() });
        }
    };
    about(pins.iter().filter(|(_, p)| p.number.is_empty()).copied().collect(), "has no number.", "have no number.");
    about(pins.iter().filter(|(_, p)| p.does == "unspecified" || p.does.is_empty()).copied().collect(), "has no type.", "have no type.");
    let off = |v: f64| ((v / GRID).round() * GRID - v).abs() > 1e-6;
    about(
        pins.iter().filter(|(_, p)| p.points.first().is_some_and(|[x, y]| off(*x) || off(*y))).copied().collect(),
        "is off the grid of 1.27 mm, and wires won't meet it.",
        "are off the grid of 1.27 mm, and wires won't meet them.",
    );
    // Hidden ones are often under another one on purpose.
    let mut places = BTreeMap::<_, Vec<(usize, &Item)>>::new();
    for (n, p) in pins.iter().filter(|(_, p)| !p.hidden) {
        let [x, y] = p.points.first().copied().unwrap_or_default();
        places.entry((p.unit, (x * 1e4).round() as i64, (y * 1e4).round() as i64)).or_default().push((*n, p));
    }
    for here in places.into_values() {
        let of: Vec<_> = here.iter().filter(|(n, p)| here.iter().any(|(m, q)| n != m && meet(p.style, q.style))).copied().collect();
        about(of, "", "are in the same place.");
    }
    let said = |name: &str| it.fields.iter().find(|f| f.name == name).map_or("", |f| f.said.trim());
    if it.like.is_none() && said("Reference").is_empty() {
        all.push(Complaint { what: "It has no reference to begin with, such as U.".into(), items: vec![] });
    }
    all
}
