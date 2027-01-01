//! A footprint of a library as something to edit: its pads, what is drawn of it, its fields and its 3D models. As with symbols,
//! each thing keeps the text that it was read from, and only what was changed is put in there.

use crate::item::{self, Order, Puts, amount, plain, said_amount, says, within, word, words, wrong, yes};
use crate::layout::{number, quote, tidy};
use crate::pins::natural;
use crate::place::{Changes, value};
use crate::project::Refused;
use crate::sexpr::{List, parse};
use crate::text::Text;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const PAD_TYPES: [&str; 4] = ["smd", "thru_hole", "np_thru_hole", "connect"];
pub const PAD_SHAPES: [&str; 6] = ["circle", "rect", "roundrect", "oval", "trapezoid", "custom"];

/// A pad, a field, or something drawn. Which of these count depends on its kind, and the others are as good as empty.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Mark {
    /// pad, line, rectangle, circle, arc, polygon, bezier, text, text_box, property, zone or point. Anything else is kept as it is.
    pub kind: String,
    /// The corners, or where it is. An arc has its two ends with a point between them.
    pub points: Vec<[f64; 2]>,
    /// In degrees against the clock.
    pub angle: f64,
    /// Of a circle.
    pub radius: f64,
    /// Of the line.
    pub width: f64,
    pub dash: String,
    /// "yes", "no", or a way to hatch it.
    pub fill: String,
    /// Such as F.SilkS. A pad has several, and "*.Cu" is the copper of both sides.
    pub layers: Vec<String>,
    /// Of a pad, or the name of a field.
    pub number: String,
    pub name: String,
    pub said: String,
    /// The height and the width of its letters, and how thick they are.
    pub size: f64,
    pub wide: f64,
    pub thick: f64,
    pub bold: bool,
    pub italic: bool,
    /// Such as "left bottom mirror". Nothing is the middle.
    pub justify: String,
    pub hidden: bool,

    /// One of `PAD_TYPES`, and one of `PAD_SHAPES`.
    pub does: String,
    pub shape: String,
    /// How wide and how high a pad is, before it is turned.
    pub sizes: [f64; 2],
    /// Its hole, which is a slot if the two aren't the same. Without one it is 0.
    pub hole: [f64; 2],
    /// How far the middle of the pad is from that of its hole.
    pub beside: [f64; 2],
    /// The radius of its corners, as a part of its shorter side, and the same for what is cut off some of them.
    pub round: f64,
    pub chamfer: f64,
    pub cut: Vec<String>,
    /// How much longer one side is than the one across.
    pub slant: [f64; 2],
    /// What a custom pad is made of, around its middle, and the shape of the spot in there where tracks end.
    pub parts: Vec<Mark>,
    pub anchor: String,
    /// What it is for, in KiCad's words, such as pad_prop_heatsink.
    pub property: String,
    pub mask: Option<f64>,
    pub paste: Option<f64>,
    pub paste_ratio: Option<f64>,
    pub clearance: Option<f64>,
    /// How it is connected to a zone: 0 not at all, 1 with thermal spokes, 2 all of it, 3 with spokes only if it has a hole.
    pub zone: Option<u8>,
    pub spoke: Option<f64>,
    /// As it was read. Nothing for a new one.
    pub text: String,
}

/// A 3D model, and where it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Model {
    pub path: String,
    pub hidden: bool,
    pub offset: [f64; 3],
    pub scale: [f64; 3],
    pub rotate: [f64; 3],
    pub text: String,
}

impl Default for Model {
    fn default() -> Self {
        Model { path: String::new(), hidden: false, offset: [0.0; 3], scale: [1.0; 3], rotate: [0.0; 3], text: String::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Pattern {
    pub name: String,
    pub about: String,
    pub tags: String,
    /// "smd", "through_hole", or nothing for anything else.
    pub mount: String,
    /// What else KiCad says about it, such as exclude_from_bom.
    pub flags: Vec<String>,
    /// Pads with the same number are connected.
    pub jumpers: Option<bool>,
    /// Pads that are connected by copper on purpose: "1, 2".
    pub ties: Vec<String>,
    pub mask: Option<f64>,
    pub paste: Option<f64>,
    pub paste_ratio: Option<f64>,
    pub clearance: Option<f64>,
    pub zone: Option<u8>,
    pub fields: Vec<Mark>,
    pub items: Vec<Mark>,
    pub models: Vec<Model>,
    /// What BoardView doesn't know.
    pub rest: Vec<String>,
    /// As it was read.
    pub text: String,
}

/// The lists in some others, in KiCad's order.
pub(crate) const ORDER: &Order = &[
    (
        "pad",
        &[
            "at",
            "size",
            "rect_delta",
            "drill",
            "property",
            "layers",
            "remove_unused_layers",
            "keep_end_layers",
            "zone_layer_connections",
            "roundrect_rratio",
            "chamfer_ratio",
            "chamfer",
            "net",
            "pinfunction",
            "pintype",
            "die_length",
            "die_delay",
            "solder_mask_margin",
            "solder_paste_margin",
            "solder_paste_margin_ratio",
            "clearance",
            "zone_connect",
            "thermal_bridge_width",
            "thermal_bridge_angle",
            "thermal_gap",
            "options",
            "primitives",
        ],
    ),
    ("property", &["at", "unlocked", "layer", "hide", "uuid", "effects"]),
    ("fp_text", &["at", "unlocked", "layer", "hide", "uuid", "effects"]),
    ("fp_text_box", &["start", "end", "pts", "margins", "angle", "layer", "uuid", "effects", "border", "stroke", "knockout"]),
    ("fp_line", &["start", "end", "stroke", "layer", "uuid"]),
    ("fp_rect", &["start", "end", "stroke", "fill", "layer", "uuid"]),
    ("fp_circle", &["center", "end", "stroke", "fill", "layer", "uuid"]),
    ("fp_arc", &["start", "mid", "end", "stroke", "layer", "uuid"]),
    ("fp_poly", &["pts", "stroke", "fill", "layer", "uuid"]),
    ("fp_curve", &["pts", "stroke", "layer", "uuid"]),
    ("gr_line", &["start", "end", "width"]),
    ("gr_arc", &["start", "mid", "end", "width"]),
    ("gr_curve", &["pts", "width"]),
    ("gr_rect", &["start", "end", "width", "fill"]),
    ("gr_circle", &["center", "end", "width", "fill"]),
    ("gr_poly", &["pts", "width", "fill"]),
    ("effects", &["font", "justify", "hide", "href"]),
    ("font", &["face", "size", "line_spacing", "thickness", "bold", "italic", "color"]),
    ("stroke", &["width", "type", "color"]),
    ("options", &["clearance", "anchor"]),
    ("model", &["hide", "opacity", "offset", "scale", "rotate"]),
];

const DRAWN: [(&str, &str); 7] =
    [("line", "line"), ("rectangle", "rect"), ("circle", "circle"), ("arc", "arc"), ("polygon", "poly"), ("bezier", "curve"), ("text_box", "text_box")];

/// KiCad calls a line fp_line, and gr_line in a pad.
fn kind_of(name: &str) -> String {
    let own = name.strip_prefix("fp_").or_else(|| name.strip_prefix("gr_"));
    let drawn = own.and_then(|own| DRAWN.iter().find(|(_, k)| *k == own).map(|(kind, _)| *kind));
    drawn.or(if name == "fp_text" { Some("text") } else { None }).unwrap_or(name).into()
}

fn spot(list: &List) -> [f64; 2] {
    [value(list, 1).unwrap_or(0.0), value(list, 2).unwrap_or(0.0)]
}
fn spots(list: &List) -> Vec<[f64; 2]> {
    // One with arcs in it stays as it is.
    match list.get("pts") {
        Some(p) if p.lists().all(|l| l.name() == "xy") => p.all("xy").map(spot).collect(),
        _ => vec![],
    }
}
/// What a name has to do with a list of names, each if it is there.
fn share(list: &List) -> [Option<f64>; 4] {
    ["solder_mask_margin", "solder_paste_margin", "solder_paste_margin_ratio", "clearance"].map(|n| said_amount(list, n))
}
fn zone(list: &List) -> Option<u8> {
    said_amount(list, "zone_connect").map(|v| v as u8)
}

pub(crate) fn read_mark(text: &str) -> Result<Mark, Refused> {
    let list = parse(text).map_err(|e| wrong(format!("The footprint can't be read: {e}.")))?;
    let mut it = Mark { kind: kind_of(list.name()), text: text.trim().into(), ..Mark::default() };
    let at = |name: &str| list.get(name).map(spot).unwrap_or_default();
    let points = |names: &[&str]| names.iter().map(|n| at(n)).collect::<Vec<_>>();
    it.layers = list.get("layers").or(list.get("layer")).map(words).unwrap_or_default();
    if it.kind != "pad" {
        // The word after it says that it is cut out of a box.
        it.layers.retain(|l| l != "knockout");
    }
    it.points = match &*it.kind {
        "line" | "rectangle" => points(&["start", "end"]),
        "arc" => points(&["start", "mid", "end"]),
        "circle" => points(&["center"]),
        "polygon" | "bezier" => spots(&list),
        "text_box" if list.get("start").is_some() => points(&["start", "end"]),
        "zone" => list.get("polygon").map(spots).unwrap_or_default(),
        "pad" | "text" | "property" | "point" => points(&["at"]),
        _ => return Ok(it),
    };
    it.angle = list.get("at").and_then(|l| value(l, 3)).unwrap_or(0.0);
    if let Some(stroke) = list.get("stroke") {
        (it.width, it.dash) = (amount(stroke, "width"), says(stroke, "type"));
    } else {
        it.width = amount(&list, "width");
    }
    it.fill = list.get("fill").map(|f| word(f, 1)).unwrap_or_default();
    if it.kind == "circle" {
        let ([x, y], [u, v]) = (at("center"), at("end"));
        it.radius = (((u - x).hypot(v - y)) * 1e6).round() / 1e6;
    }
    match &*it.kind {
        "pad" => {
            (it.number, it.does, it.shape) = (word(&list, 1), word(&list, 2), word(&list, 3));
            it.sizes = at("size");
            if let Some(drill) = list.get("drill") {
                let numbers: Vec<f64> = (1..).map_while(|n| drill.atom(n)).filter_map(|a| a.text.parse().ok()).collect();
                let wide = numbers.first().copied().unwrap_or(0.0);
                it.hole = [wide, numbers.get(1).copied().unwrap_or(wide)];
                it.beside = drill.get("offset").map(spot).unwrap_or_default();
            }
            (it.round, it.chamfer) = (amount(&list, "roundrect_rratio"), amount(&list, "chamfer_ratio"));
            it.cut = list.get("chamfer").map(words).unwrap_or_default();
            it.slant = at("rect_delta");
            it.property = says(&list, "property");
            [it.mask, it.paste, it.paste_ratio, it.clearance] = share(&list);
            (it.zone, it.spoke) = (zone(&list), said_amount(&list, "thermal_bridge_width"));
            it.anchor = list.get("options").map(|o| says(o, "anchor")).unwrap_or_default();
            for part in list.get("primitives").into_iter().flat_map(|p| p.lists()) {
                it.parts.push(read_mark(&text[part.at.clone()])?);
            }
        }
        "property" | "text" | "text_box" => {
            let first = if it.kind == "text_box" || (it.kind == "property" && list.atom(1).is_some_and(|a| a.text == "private")) { 2 } else { 1 };
            if it.kind == "text_box" {
                it.said = word(&list, 1);
            } else {
                (it.name, it.said) = (word(&list, first), word(&list, first + 1));
            }
            it.hidden = yes(&list, "hide");
            if let Some(font) = within(&list, &["effects", "font"]) {
                let size = font.get("size").map(spot).unwrap_or([1.0; 2]);
                (it.size, it.wide, it.thick) = (size[0], size[1], amount(font, "thickness"));
                (it.bold, it.italic) = (yes(font, "bold"), yes(font, "italic"));
            }
            it.justify = within(&list, &["effects", "justify"]).map(|j| words(j).join(" ")).unwrap_or_default();
        }
        _ => {}
    }
    Ok(it)
}

/// What a new one of its kind starts from. `prefix` is fp_, or gr_ for what is in a pad.
fn beginning(it: &Mark, prefix: &str) -> Result<String, Refused> {
    let font = "(effects (font (size 1 1) (thickness 0.15)))";
    Ok(match &*it.kind {
        "pad" => "(pad \"\" smd rect (at 0 0) (size 0 0) (layers))".into(),
        "property" => format!("(property {} \"\" (at 0 0 0) (layer \"F.Fab\") {font})", quote(&it.name)),
        "text" => format!("(fp_text user \"\" (at 0 0 0) (layer \"F.Fab\") {font})"),
        kind => {
            let name = DRAWN.iter().find(|(k, _)| *k == kind && kind != "text_box").ok_or_else(|| wrong(format!("A footprint can't get a {kind} here.")))?.1;
            let points = match kind {
                "circle" => "(center 0 0) (end 0 0)",
                "arc" => "(start 0 0) (mid 0 0) (end 0 0)",
                "polygon" | "bezier" => "(pts (xy 0 0))",
                _ => "(start 0 0) (end 0 0)",
            };
            let fill = if matches!(kind, "circle" | "polygon" | "rectangle") { "(fill no)" } else { "" };
            match prefix {
                "gr_" => format!("(gr_{name} {points} (width 0) {fill})"),
                _ => format!("(fp_{name} {points} (stroke (width 0) (type solid)) {fill} (layer \"\"))"),
            }
        }
    })
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn write_mark(it: &Mark, prefix: &str) -> Result<String, Refused> {
    // A shape with nothing in it and no line around it can't be seen. KiCad gives it a line.
    if prefix == "fp_" && matches!(&*it.kind, "rectangle" | "circle" | "polygon") && it.fill == "no" && it.width == 0.0 {
        return write_mark(&Mark { width: 0.1, ..it.clone() }, prefix);
    }
    let text = if it.text.is_empty() { beginning(it, prefix)? } else { it.text.clone() };
    let was = read_mark(&text)?;
    if was == (Mark { text: was.text.clone(), ..it.clone() }) {
        return Ok(text);
    }
    let list = parse(&text).map_err(|e| wrong(format!("The footprint can't be read: {e}.")))?;
    let (mut new, mut puts, kind) = (Changes::default(), Puts::new(ORDER), &*it.kind);
    let point = |name: &str, [x, y]: [f64; 2]| format!("({name} {} {})", number(x), number(y));
    let points = |all: &[[f64; 2]]| format!("(pts {})", all.iter().map(|p| point("xy", *p)).collect::<Vec<_>>().join(" "));
    let at = |n: usize| it.points.get(n).copied().unwrap_or_default();
    let mut put = |into: &List, name: &str, text: &str| puts.put(into, name, text);
    if it.points != was.points || it.angle != was.angle || (kind == "circle" && it.radius != was.radius) {
        let turn = if it.angle != 0.0 || !matches!(kind, "pad" | "point") { format!(" {}", number(it.angle)) } else { String::new() };
        match kind {
            "line" | "rectangle" | "text_box" => ["start", "end"].iter().enumerate().for_each(|(n, name)| put(&list, name, &point(name, at(n)))),
            "arc" => {
                // KiCad has every arc going the same way around.
                let ([a, b], [c, d], [e, f]) = (at(0), at(1), at(2));
                let other = (c - a) * (f - b) - (d - b) * (e - a) < 0.0;
                ["start", "mid", "end"].iter().enumerate().for_each(|(n, name)| put(&list, name, &point(name, at(if other { 2 - n } else { n }))));
            }
            "circle" => {
                // The point on it goes along, and is at the right if it has another radius.
                let ([x, y], [a, b]) = (at(0), was.points[0]);
                let [u, v] = list.get("end").map(spot).filter(|_| near(it.radius, was.radius)).unwrap_or([a + it.radius, b]);
                put(&list, "center", &point("center", at(0)));
                put(&list, "end", &point("end", [u + x - a, v + y - b]));
            }
            "polygon" | "bezier" => put(&list, "pts", &points(&it.points)),
            "zone" => {
                if let Some(polygon) = list.get("polygon") {
                    put(polygon, "pts", &points(&it.points));
                }
            }
            _ => put(&list, "at", &format!("(at {} {}{turn})", number(at(0)[0]), number(at(0)[1]))),
        }
    }
    if let Some(stroke) = list.get("stroke") {
        if it.width != was.width {
            put(stroke, "width", &format!("(width {})", number(it.width)));
        }
        if it.dash != was.dash && !it.dash.is_empty() {
            put(stroke, "type", &format!("(type {})", plain(&it.dash)?));
        }
    } else if it.width != was.width && list.get("width").is_some() {
        put(&list, "width", &format!("(width {})", number(it.width)));
    }
    if it.fill != was.fill && matches!(kind, "circle" | "polygon" | "rectangle") {
        put(&list, "fill", &format!("(fill {})", plain(&it.fill)?));
    }
    if it.layers != was.layers && kind != "zone" {
        let all = it.layers.iter().map(|l| quote(l)).collect::<Vec<_>>().join(" ");
        match list.get("layer").or(list.get("layers")) {
            Some(l) if kind != "pad" => {
                let out = if words(l).iter().any(|w| w == "knockout") { " knockout" } else { "" };
                put(&list, l.name(), &format!("({} {all}{out})", if it.layers.len() > 1 { "layers" } else { "layer" }));
            }
            _ => put(&list, "layers", &format!("(layers {all})")),
        }
    }
    match kind {
        "pad" => {
            if it.sizes != was.sizes {
                put(&list, "size", &point("size", it.sizes));
            }
            if it.hole != was.hole || it.beside != was.beside {
                let [w, h] = it.hole;
                let hole = if w == 0.0 {
                    String::new()
                } else if near(w, h) {
                    format!(" {}", number(w))
                } else {
                    format!(" oval {} {}", number(w), number(h))
                };
                let beside = if it.beside == [0.0; 2] { String::new() } else { format!(" {}", point("offset", it.beside)) };
                put(&list, "drill", &if hole.is_empty() && beside.is_empty() { String::new() } else { format!("(drill{hole}{beside})") });
            }
            if it.slant != was.slant {
                put(&list, "rect_delta", &if it.slant == [0.0; 2] { String::new() } else { point("rect_delta", it.slant) });
            }
            if it.property != was.property {
                put(&list, "property", &if it.property.is_empty() { String::new() } else { format!("(property {})", plain(&it.property)?) });
            }
            // A plated hole always says what becomes of its rings.
            if (it.does == "thru_hole") != (list.get("remove_unused_layers").is_some()) {
                put(&list, "remove_unused_layers", if it.does == "thru_hole" { "(remove_unused_layers no)" } else { "" });
                if it.does != "thru_hole" {
                    put(&list, "keep_end_layers", "");
                    put(&list, "zone_layer_connections", "");
                }
            }
            // KiCad says these only of a rectangle with other corners.
            let cut = it.shape == "roundrect" && it.chamfer > 0.0 && !it.cut.is_empty();
            let ratio = |is: bool, name: &str, v: f64| if is { format!("({name} {})", number(v)) } else { String::new() };
            let round = it.shape == "roundrect";
            if it.round != was.round || round != (was.shape == "roundrect") || round != list.get("roundrect_rratio").is_some() {
                put(&list, "roundrect_rratio", &ratio(round, "roundrect_rratio", it.round));
            }
            if it.chamfer != was.chamfer || cut != list.get("chamfer").is_some() || it.cut != was.cut {
                put(&list, "chamfer_ratio", &ratio(cut, "chamfer_ratio", it.chamfer));
                let corners = it.cut.iter().map(|c| plain(c)).collect::<Result<Vec<_>, _>>()?.join(" ");
                put(&list, "chamfer", &if cut { format!("(chamfer {corners})") } else { String::new() });
            }
            for (name, now, before) in [
                ("solder_mask_margin", it.mask, was.mask),
                ("solder_paste_margin", it.paste, was.paste),
                ("solder_paste_margin_ratio", it.paste_ratio, was.paste_ratio),
                ("clearance", it.clearance, was.clearance),
                ("zone_connect", it.zone.map(f64::from), was.zone.map(f64::from)),
                ("thermal_bridge_width", it.spoke, was.spoke),
            ] {
                if now != before {
                    put(&list, name, &now.map(|v| format!("({name} {})", number(v))).unwrap_or_default());
                }
            }
            let custom = it.shape == "custom";
            if it.parts != was.parts || it.anchor != was.anchor || custom != (was.shape == "custom") {
                let anchor = if it.anchor == "rect" { "rect" } else { "circle" };
                match list.get("options").filter(|_| custom) {
                    Some(options) => put(options, "anchor", &format!("(anchor {anchor})")),
                    None => put(&list, "options", &if custom { format!("(options (clearance outline) (anchor {anchor}))") } else { String::new() }),
                }
                let parts = it.parts.iter().map(|p| write_mark(p, "gr_")).collect::<Result<Vec<_>, _>>()?.join(" ");
                put(&list, "primitives", &if custom { format!("(primitives {parts})") } else { String::new() });
            }
            for (n, with) in [(1, quote(it.counts_as())), (2, plain(&it.does)?.into()), (3, plain(&it.shape)?.into())] {
                if let Some(a) = list.atom(n) {
                    new.atom(a, with);
                }
            }
        }
        "property" | "text" | "text_box" => {
            if it.hidden != was.hidden && kind != "text_box" {
                put(&list, "hide", if it.hidden { "(hide yes)" } else { "" });
            }
            if it.justify != was.justify
                && let Some(effects) = list.get("effects")
            {
                let words = it.justify.split_whitespace().map(plain).collect::<Result<Vec<_>, _>>()?.join(" ");
                put(effects, "justify", &if words.is_empty() { words } else { format!("(justify {words})") });
            }
            let first = if kind == "text_box" {
                1
            } else if kind == "property" {
                let first = if list.atom(1).is_some_and(|a| a.text == "private") { 2 } else { 1 };
                if let Some(a) = list.atom(first) {
                    new.atom(a, quote(&it.name));
                }
                first + 1
            } else {
                2
            };
            if let Some(a) = list.atom(first) {
                new.atom(a, quote(&it.said));
            }
            let mut font = |name: &str, text: &str| within(&list, &["effects", "font"]).into_iter().for_each(|f| put(f, name, text));
            if it.italic != was.italic {
                font("italic", if it.italic { "(italic yes)" } else { "" });
            }
            if it.bold != was.bold {
                font("bold", if it.bold { "(bold yes)" } else { "" });
            }
            if it.thick != was.thick {
                font("thickness", &if it.thick > 0.0 { format!("(thickness {})", number(it.thick)) } else { String::new() });
            }
            if (it.size, it.wide) != (was.size, was.wide) {
                font("size", &point("size", [it.size, it.wide]));
            }
        }
        _ => {}
    }
    puts.give(&mut new);
    Ok(new.done(&Text::from(text.clone())).to_string())
}

fn read_model(text: &str) -> Result<Model, Refused> {
    let list = parse(text).map_err(|e| wrong(format!("The footprint can't be read: {e}.")))?;
    let xyz = |name: &str, usual: f64| {
        let list = within(&list, &[name, "xyz"]);
        [1, 2, 3].map(|n| list.and_then(|l| value(l, n)).unwrap_or(usual))
    };
    Ok(Model { path: word(&list, 1), hidden: yes(&list, "hide"), offset: xyz("offset", 0.0), scale: xyz("scale", 1.0), rotate: xyz("rotate", 0.0), text: text.trim().into() })
}

fn write_model(it: &Model) -> Result<String, Refused> {
    let text = if it.text.is_empty() { "(model \"\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))".into() } else { it.text.clone() };
    let was = read_model(&text)?;
    let list = parse(&text).map_err(|e| wrong(format!("The footprint can't be read: {e}.")))?;
    let mut new = Changes::default();
    for (name, now, before) in [("offset", it.offset, was.offset), ("scale", it.scale, was.scale), ("rotate", it.rotate, was.rotate)] {
        if now != before {
            item::put(&mut new, ORDER, &list, name, &format!("({name} (xyz {}))", now.map(number).join(" ")));
        }
    }
    if it.hidden != was.hidden {
        item::put(&mut new, ORDER, &list, "hide", if it.hidden { "(hide yes)" } else { "" });
    }
    if let Some(a) = list.atom(1).filter(|_| it.path != was.path) {
        new.atom(a, quote(&it.path));
    }
    Ok(new.done(&Text::from(text.clone())).to_string())
}

/// The layers in KiCad's order, without those of copper inside the board and the user's own, which have numbers.
const LAYERS: [&str; 18] = [
    "F.Cu",
    "F.Mask",
    "B.Cu",
    "B.Mask",
    "F.SilkS",
    "B.SilkS",
    "F.Adhes",
    "B.Adhes",
    "F.Paste",
    "B.Paste",
    "Dwgs.User",
    "Cmts.User",
    "Eco1.User",
    "Eco2.User",
    "Edge.Cuts",
    "Margin",
    "B.CrtYd",
    "F.CrtYd",
];
const LATER: [&str; 2] = ["B.Fab", "F.Fab"];

/// KiCad's number for a layer.
fn number_of(layer: &str) -> usize {
    let inner = layer.strip_prefix("In").and_then(|l| l.strip_suffix(".Cu")).and_then(|n| n.parse::<usize>().ok());
    let user = layer.strip_prefix("User.").and_then(|n| n.parse::<usize>().ok());
    match LAYERS.iter().chain(&LATER).position(|l| *l == layer) {
        Some(n) if n < 4 => n,
        // Those of copper have even numbers, and the others odd ones.
        Some(n) => 2 * n - 3,
        None => inner.map(|n| 2 * n + 2).or(user.map(|n| 2 * n + 37)).unwrap_or(usize::MAX),
    }
}

/// KiCad has the four fields of every footprint first. Then what is drawn by its layer, its kind and its place, texts by their
/// layer and their place, and pads by their numbers and places. The others stay as they are.
fn in_order(a: &Mark, b: &Mark) -> std::cmp::Ordering {
    const SHAPES: [&str; 6] = ["line", "rectangle", "arc", "circle", "polygon", "bezier"];
    let whole = |v: f64| (v * 1e6).round() as i64;
    let places = |m: &Mark| {
        let mut all: Vec<[i64; 2]> = m.points.iter().map(|p| p.map(whole)).collect();
        match &*m.kind {
            "arc" if all.len() == 3 => all.swap(1, 2),
            "circle" if all.len() == 1 => all.push([all[0][0] + whole(m.radius), all[0][1]]),
            _ => {}
        }
        (if m.kind == "polygon" { all.len() } else { 0 }, all)
    };
    let group = |m: &Mark| match &*m.kind {
        "property" => 0,
        kind if SHAPES.contains(&kind) => 1,
        "text" => 2,
        "pad" => 4,
        _ => 3,
    };
    let layer = |m: &Mark| m.layers.first().map_or(usize::MAX, |l| number_of(l));
    group(a).cmp(&group(b)).then_with(|| match group(a) {
        0 => {
            let rank = |m: &Mark| ["Reference", "Value", "Datasheet", "Description"].iter().position(|n| *n == m.name).unwrap_or(4);
            rank(a).cmp(&rank(b))
        }
        1 | 2 => {
            let kind = |m: &Mark| SHAPES.iter().position(|k| *k == m.kind);
            (layer(a), kind(a), places(a), whole(a.width)).cmp(&(layer(b), kind(b), places(b), whole(b.width)))
        }
        4 => natural(a.counts_as(), b.counts_as()).then_with(|| (places(a), a.sizes.map(whole)).cmp(&(places(b), b.sizes.map(whole)))).then_with(|| {
            let shape = |m: &Mark| ["circle", "rect", "oval", "trapezoid", "roundrect"].iter().position(|s| *s == m.shape).unwrap_or(6);
            (shape(a), a.hole == [0.0; 2], layer(a)).cmp(&(shape(b), b.hole == [0.0; 2], layer(b)))
        }),
        _ => std::cmp::Ordering::Equal,
    })
}

impl Mark {
    /// Whether it is copper that something can be connected to.
    pub fn is_copper(&self) -> bool {
        self.does != "np_thru_hole" && self.layers.iter().any(|l| l.ends_with(".Cu"))
    }

    /// The number that it has in the file: a hole without copper has none, and neither has one that is only for solder paste.
    fn counts_as(&self) -> &str {
        if self.is_copper() { &self.number } else { "" }
    }
}

impl Pattern {
    /// One with nothing in it yet but the fields that every footprint has.
    pub fn new(name: &str) -> Self {
        let field = |name: &str, said: &str, y: f64, layer: &str, size: f64, hidden| Mark {
            kind: "property".into(),
            name: name.into(),
            said: said.into(),
            points: vec![[0.0, y]],
            layers: vec![layer.into()],
            size,
            wide: size,
            thick: if hidden { 0.0 } else { 0.15 },
            hidden,
            ..Mark::default()
        };
        Pattern {
            name: name.into(),
            mount: "smd".into(),
            jumpers: Some(false),
            fields: vec![
                field("Reference", "REF**", -2.0, "F.SilkS", 1.0, false),
                field("Value", name, 2.0, "F.Fab", 1.0, false),
                field("Datasheet", "", 0.0, "F.Fab", 1.27, true),
                field("Description", "", 0.0, "F.Fab", 1.27, true),
            ],
            items: vec![Mark {
                kind: "text".into(),
                name: "user".into(),
                said: "${REFERENCE}".into(),
                points: vec![[0.0, 0.0]],
                layers: vec!["F.Fab".into()],
                size: 1.0,
                wide: 1.0,
                thick: 0.15,
                ..Mark::default()
            }],
            rest: vec!["(layer \"F.Cu\")".into(), "(embedded_fonts no)".into()],
            ..Pattern::default()
        }
    }

    /// From the text of its file. `name` is what the file is called, which is what counts.
    pub fn read(name: &str, text: &str) -> Result<Self, Refused> {
        let list = parse(text.trim()).map_err(|e| wrong(format!("The footprint can't be read: {e}.")))?;
        let text = text.trim();
        if list.name() != "footprint" {
            return Err(wrong("That isn't a footprint."));
        }
        let mut it = Pattern { name: name.into(), text: text.into(), ..Pattern::default() };
        [it.mask, it.paste, it.paste_ratio, it.clearance] = share(&list);
        it.zone = zone(&list);
        for l in list.lists() {
            let own = &text[l.at.clone()];
            match l.name() {
                "descr" => it.about = word(l, 1),
                "tags" => it.tags = word(l, 1),
                "attr" => {
                    for w in words(l) {
                        if w == "smd" || w == "through_hole" { it.mount = w } else { it.flags.push(w) }
                    }
                }
                "duplicate_pad_numbers_are_jumpers" => it.jumpers = Some(word(l, 1) == "yes"),
                "net_tie_pad_groups" => it.ties = words(l),
                "solder_mask_margin" | "solder_paste_margin" | "solder_paste_margin_ratio" | "clearance" | "zone_connect" => {}
                "property" => it.fields.push(read_mark(own)?),
                "model" => it.models.push(read_model(own)?),
                "pad" | "zone" | "point" => it.items.push(read_mark(own)?),
                name if name.starts_with("fp_") => it.items.push(read_mark(own)?),
                _ => it.rest.push(own.into()),
            }
        }
        Ok(it)
    }

    /// As KiCad would write its file, or as it was if nothing has changed.
    pub fn text(&self) -> Result<String, Refused> {
        let called = parse(&self.text).ok().map(|l| word(&l, 1));
        if called.as_ref() == Some(&self.name) && Pattern::read(&self.name, &self.text)? == *self {
            return Ok(format!("{}\n", self.text));
        }
        self.made()
    }

    fn made(&self) -> Result<String, Refused> {
        let mut all = format!("(footprint {}", quote(&self.name));
        if !self.rest.iter().any(|r| r.starts_with("(version")) {
            for text in crate::table::beginning(crate::file::Kind::Footprint, &self.name).iter().skip(1) {
                all += text;
            }
        }
        for (name, said) in [("descr", &self.about), ("tags", &self.tags)] {
            if !said.is_empty() {
                all += &format!(" ({name} {})", quote(said));
            }
        }
        for (name, v) in [
            ("solder_mask_margin", self.mask),
            ("solder_paste_margin", self.paste),
            ("solder_paste_margin_ratio", self.paste_ratio),
            ("clearance", self.clearance),
            ("zone_connect", self.zone.map(f64::from)),
        ] {
            if let Some(v) = v {
                all += &format!(" ({name} {})", number(v));
            }
        }
        let attributes: Vec<&str> = Some(&*self.mount).filter(|m| !m.is_empty()).into_iter().chain(self.flags.iter().map(|f| &**f)).map(plain).collect::<Result<_, _>>()?;
        if !attributes.is_empty() {
            all += &format!(" (attr {})", attributes.join(" "));
        }
        if !self.ties.is_empty() {
            all += &format!(" (net_tie_pad_groups {})", self.ties.iter().map(|t| quote(t)).collect::<Vec<_>>().join(" "));
        }
        if let Some(yes) = self.jumpers {
            all += &format!(" (duplicate_pad_numbers_are_jumpers {})", if yes { "yes" } else { "no" });
        }
        let mut marks: Vec<&Mark> = self.fields.iter().chain(&self.items).collect();
        marks.sort_by(|a, b| in_order(a, b));
        for mark in marks {
            all += " ";
            all += &write_mark(mark, "fp_")?;
        }
        for model in &self.models {
            all += " ";
            all += &write_model(model)?;
        }
        let ids: HashSet<&str> = self.items.iter().filter_map(|m| m.text.rsplit("(uuid \"").next()?.split('"').next()).collect();
        for text in &self.rest {
            all += " ";
            all += &if text.starts_with("(group") { without_missing(text, &ids) } else { text.clone() };
        }
        let broken = |e: crate::Fault| wrong(format!("The footprint can't be written: {e}."));
        let all = crate::part::in_order(&(all + ")")).map_err(broken)?;
        Ok(tidy(&all, 0).map_err(broken)? + "\n")
    }

    pub fn pads(&self) -> impl Iterator<Item = (usize, &Mark)> {
        self.items.iter().enumerate().filter(|(_, i)| i.kind == "pad")
    }
}

/// A group without those that are no longer there.
fn without_missing(group: &str, ids: &HashSet<&str>) -> String {
    let Ok(list) = parse(group) else { return group.into() };
    let Some(members) = list.get("members") else { return group.into() };
    let mut new = Changes::default();
    for a in crate::place::atoms(members).filter(|a| !ids.contains(&*a.value())) {
        new.set(a.range(), "");
    }
    new.done(&Text::from(group.to_string())).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAD: &str = r#"(pad "1" smd roundrect (at 1 2) (size 0.85 0.2) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.25) (future yes) (uuid "a"))"#;

    fn changed(text: &str, how: impl Fn(&mut Mark)) -> String {
        let mut it = read_mark(text).unwrap();
        how(&mut it);
        write_mark(&it, "fp_").unwrap().split_whitespace().collect::<Vec<_>>().join(" ").replace(" )", ")")
    }

    #[test]
    fn a_pad_gets_what_it_is_given_where_kicad_has_it_and_loses_what_it_no_longer_has() {
        assert_eq!(changed(PAD, |_| ()), PAD);
        let hole = changed(PAD, |p| (p.does, p.hole, p.beside, p.layers) = ("thru_hole".into(), [1.0, 1.8], [0.2, 0.0], vec!["*.Cu".into(), "*.Mask".into()]));
        assert_eq!(
            hole,
            r#"(pad "1" thru_hole roundrect (at 1 2) (size 0.85 0.2) (drill oval 1 1.8 (offset 0.2 0)) (layers "*.Cu" "*.Mask") (remove_unused_layers no) (roundrect_rratio 0.25) (future yes) (uuid "a"))"#
        );
        assert_eq!(changed(&hole, |p| (p.does, p.hole, p.beside) = ("smd".into(), [0.0; 2], [0.0; 2])), PAD.replace(" \"F.Cu\" \"F.Mask\" \"F.Paste\"", " \"*.Cu\" \"*.Mask\""));
        let cut = changed(PAD, |p| (p.chamfer, p.cut, p.mask, p.angle) = (0.2, vec!["top_left".into()], Some(0.05), 90.0));
        assert_eq!(
            cut,
            r#"(pad "1" smd roundrect (at 1 2 90) (size 0.85 0.2) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.25) (chamfer_ratio 0.2) (chamfer top_left) (solder_mask_margin 0.05) (future yes) (uuid "a"))"#
        );
        assert!(!changed(&cut, |p| p.shape = "rect".into()).contains("ratio"));
        let custom = changed(PAD, |p| {
            p.shape = "custom".into();
            p.parts = vec![Mark { kind: "polygon".into(), points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], fill: "yes".into(), ..Mark::default() }];
        });
        assert!(custom.contains("(options (clearance outline) (anchor circle)) (primitives (gr_poly (pts (xy 0 0) (xy 1 0) (xy 1 1)) (width 0) (fill yes)))"), "{custom}");
        let it = read_mark(&custom).unwrap();
        assert_eq!((it.parts[0].kind.as_str(), it.parts[0].points.len(), it.anchor.as_str()), ("polygon", 3, "circle"));
    }

    #[test]
    fn what_is_drawn_keeps_its_shape_and_what_isnt_known() {
        let circle = r#"(fp_circle (center 1 1) (end 1 3) (stroke (width 0.12) (type solid)) (fill no) (layer "F.SilkS") (uuid "c"))"#;
        assert_eq!(changed(circle, |c| c.points = vec![[2.0, 1.0]]), circle.replace("(center 1 1) (end 1 3)", "(center 2 1) (end 2 3)"));
        assert_eq!(changed(circle, |c| c.radius = 0.5), circle.replace("(end 1 3)", "(end 1.5 1)"));
        let text = r#"(fp_text user "old" (at 0 0 0) (unlocked yes) (layer "F.SilkS" knockout) (uuid "t") (effects (font (size 1 1) (thickness 0.15))))"#;
        let new = changed(text, |t| (t.said, t.layers, t.bold, t.thick, t.justify) = ("new \"1\"".into(), vec!["B.SilkS".into()], true, 0.2, "mirror".into()));
        assert_eq!(
            new,
            r#"(fp_text user "new \"1\"" (at 0 0 0) (unlocked yes) (layer "B.SilkS" knockout) (uuid "t") (effects (font (size 1 1) (thickness 0.2) (bold yes)) (justify mirror)))"#
        );
    }
}
