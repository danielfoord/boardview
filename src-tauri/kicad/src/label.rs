//! Labels: new ones, and others in their place.

use crate::act::{find, name};
use crate::file::File;
use crate::layout::{number, quote, tidy};
use crate::place::{Changes, atoms};
use crate::project::{Refused, Work};
use crate::sexpr::{List, parse};
use crate::text::Text;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// For which sheets a name counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reach {
    /// The one that it is on.
    Sheet,
    /// The whole project.
    All,
    /// Its own, and the one above it through a pin.
    Above,
    /// No name: it puts the net into a net class.
    Class,
}

impl Reach {
    fn of(list: &str) -> Option<Self> {
        Some(match list {
            "label" => Reach::Sheet,
            "global_label" => Reach::All,
            "hierarchical_label" => Reach::Above,
            "netclass_flag" => Reach::Class,
            _ => return None,
        })
    }
    /// The first is the usual one.
    fn shapes(self) -> &'static [&'static str] {
        match self {
            Reach::Sheet => &[],
            Reach::All | Reach::Above => &["input", "output", "bidirectional", "tri_state", "passive"],
            Reach::Class => &["round", "dot", "diamond", "rectangle"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Label {
    pub reach: Reach,
    /// The name of the net, or of the class.
    pub text: String,
    /// Empty for one that has none.
    #[serde(default)]
    pub shape: String,
}

fn no<T>(why: &str) -> Result<T, Refused> {
    Err(Refused::Missing(why.into()))
}
fn broken(e: crate::Fault) -> Refused {
    Refused::Missing(e.to_string())
}

/// As KiCad writes it: a slash would be one between sheets.
fn written(label: &Label) -> Result<String, Refused> {
    let text = label.text.trim();
    if text.is_empty() {
        return no(if label.reach == Reach::Class { "It needs the name of a net class." } else { "A label needs a name." });
    }
    if text.contains(char::is_control) || text.contains('"') {
        return no("A name is one line, without quotes.");
    }
    if !label.shape.is_empty() && !label.reach.shapes().contains(&&*label.shape) {
        return no("There is no such shape.");
    }
    Ok(if label.reach == Reach::Class { text.into() } else { text.replace('/', "{slash}") })
}

/// What is kept of one that was there: its font, and fields that the user gave it.
struct Kept {
    at: [String; 2],
    angle: i32,
    font: String,
    id: String,
    fields: Vec<String>,
}

fn text_of(label: &Label, kept: &Kept) -> Result<Text, Refused> {
    let (text, [x, y], Kept { angle, font, id, .. }) = (written(label)?, &kept.at, kept);
    let shape = match label.reach.shapes() {
        [] => String::new(),
        [usual, ..] => format!("(shape {})", if label.shape.is_empty() { usual } else { &*label.shape }),
    };
    let side = if matches!(angle, 180 | 270) { "right" } else { "left" };
    let id = quote(id);
    let mut out = match label.reach {
        Reach::Sheet => format!("(label {} (at {x} {y} {angle}) (effects {font} (justify {side} bottom)) (uuid {id})", quote(&text)),
        Reach::All => format!(
            "(global_label {} {shape} (at {x} {y} {angle}) (effects {font} (justify {side})) (uuid {id}) (property \"Intersheetrefs\" \"${{INTERSHEET_REFS}}\" (at {x} {y} 0) (hide yes) (show_name no) (do_not_autoplace no) (effects {font}))",
            quote(&text)
        ),
        Reach::Above => format!("(hierarchical_label {} {shape} (at {x} {y} {angle}) (effects {font} (justify {side})) (uuid {id})", quote(&text)),
        Reach::Class => {
            // The name stands beside the head of the flag.
            let (x0, y0): (f64, f64) = (x.parse().unwrap_or_default(), y.parse().unwrap_or_default());
            let (right, down) = match angle {
                90 => (-2.54, -1.27),
                180 => (1.27, 2.54),
                270 => (2.54, -1.27),
                _ => (1.27, -2.54),
            };
            let (near, beside) = ([x0 + right, y0 + down].map(number), if *angle == 90 { "right" } else { "left" });
            format!(
                "(netclass_flag \"\" (length 2.54) {shape} (at {x} {y} {angle}) (effects {font} (justify {side} bottom)) (uuid {id}) (property \"Netclass\" {} (at {} {} 0) (show_name no) (do_not_autoplace no) (effects (font (size 1.27 1.27) (italic yes)) (justify {beside})))",
                quote(&text),
                near[0],
                near[1]
            )
        }
    };
    kept.fields.iter().for_each(|f| out.push_str(f));
    out.push(')');
    Ok(tidy(&out, 1).map_err(broken)?.into())
}

/// A new one at the corner of the sheet, as KiCad's text. `size` is how high its letters are, in millimetres.
pub fn new_label(label: &Label, size: f64, id: &str) -> Result<String, Refused> {
    label_at(label, size, id, [0.0, 0.0])
}
pub(crate) fn label_at(label: &Label, size: f64, id: &str, at: [f64; 2]) -> Result<String, Refused> {
    let size = number(size);
    let kept = Kept { at: at.map(number), angle: 0, font: format!("(font (size {size} {size}))"), id: id.into(), fields: Vec::new() };
    Ok(text_of(label, &kept)?[..].into())
}

fn found(file: &File, id: &str) -> Result<usize, Refused> {
    let at = find(file, &[id.to_string()])?[0];
    if Reach::of(name(&file.pieces()[at])).is_none() { no("That is no label.") } else { Ok(at) }
}
fn read(list: &List) -> Option<Label> {
    let reach = Reach::of(list.name())?;
    let field = |f: &List| Some((f.atom(1)?.value().into_owned(), f.atom(2)?.value().into_owned()));
    let text = match reach {
        Reach::Class => list.all("property").filter_map(field).find(|(n, _)| n == "Netclass").map(|(_, v)| v).unwrap_or_default(),
        _ => list.atom(1)?.value().replace("{slash}", "/"),
    };
    Some(Label { reach, text, shape: list.get("shape").and_then(|s| s.atom(1)).map(|a| a.text.to_string()).unwrap_or_default() })
}

/// What a label is, for the user to change it.
pub fn label_of(file: &File, id: &str) -> Result<Label, Refused> {
    let list = parse(&file.pieces()[found(file, id)?]).map_err(broken)?;
    read(&list).map_or_else(|| no("That is no label."), Ok)
}

/// Another label in the place of one. Where it is, its font and its own fields stay.
pub fn set_label(work: &mut Work, path: &Path, id: &str, to: &Label) -> Result<(), Refused> {
    let file = work.files().find(|(p, _)| *p == path).ok_or_else(|| Refused::NotOpen(path.into()))?.1.clone();
    let at = found(&file, id)?;
    let piece = &file.pieces()[at];
    let list = parse(piece).map_err(broken)?;
    let old = read(&list).map_or_else(|| no("That is no label."), Ok)?;
    let now = if old.reach == to.reach {
        // Everything else in it stays as it was, also what this library doesn't know.
        let (text, mut changes) = (written(to)?, Changes::default());
        let name = if to.reach == Reach::Class { list.all("property").find(|p| p.atom(1).is_some_and(|a| a.value() == "Netclass")).and_then(|p| p.atom(2)) } else { list.atom(1) };
        if let Some(name) = name.filter(|n| n.value() != text && old.text != to.text.trim()) {
            changes.atom(name, quote(&text));
        }
        if let Some(shape) = list.get("shape").and_then(|s| s.atom(1)).filter(|s| !to.shape.is_empty() && s.text != to.shape) {
            changes.atom(shape, &to.shape);
        }
        changes.done(piece)
    } else {
        let place = list.get("at").map(|a| atoms(a).map(|a| a.text.to_string()).collect::<Vec<_>>()).unwrap_or_default();
        let [x, y, angle] = &place[..] else { return no("It has no place.") };
        let own = |p: &&List| !p.atom(1).is_some_and(|a| matches!(&*a.value(), "Intersheetrefs" | "Intersheet References" | "Netclass"));
        let fields = list.all("property").filter(own).map(|p| piece[p.at.clone()].to_string()).collect();
        let font = list.get("effects").and_then(|e| e.get("font")).map_or("(font (size 1.27 1.27))".into(), |f| piece[f.at.clone()].to_string());
        text_of(to, &Kept { at: [x.clone(), y.clone()], angle: angle.parse::<f64>().unwrap_or_default() as i32, font, id: id.into(), fields })?
    };
    let space = piece.len() - piece.trim_start().len();
    let now = if now.starts_with(char::is_whitespace) { now } else { Text::from([&piece[..space], &now].concat()) };
    work.replace(path, at..at + 1, vec![now])
}
