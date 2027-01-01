//! Pads that have other copper on each layer: what is on the front and on the back change places.

use crate::footprint::ORDER;
use crate::item::Puts;
use crate::place::{Changes, atoms, value};
use crate::sexpr::List;
use crate::text::Text;

/// What KiCad says of the copper on a layer, in its order.
const SAID: [&str; 13] = [
    "size",
    "rect_delta",
    "offset",
    "roundrect_rratio",
    "chamfer_ratio",
    "chamfer",
    "options",
    "primitives",
    "thermal_bridge_angle",
    "thermal_gap",
    "thermal_bridge_width",
    "clearance",
    "zone_connect",
];

/// What is on the front is with the pad itself, and the rest is in its `padstack`. `other` says what a layer is called from behind.
pub(crate) fn swap(new: &mut Changes, pad: &List, piece: &Text, other: impl Fn(&str) -> Option<String>) -> Result<(), String> {
    let Some(stack) = pad.get("padstack") else { return Ok(()) };
    let named = |l: &List| l.atom(1).map(|a| a.value().into_owned()).unwrap_or_default();
    let layers: Vec<&List> = stack.all("layer").collect();
    let (Some(back), Some(shape)) = (layers.iter().find(|l| named(l) == "B.Cu"), pad.atom(3)) else { return Err("A pad doesn't say what its copper on the back is.".into()) };
    let text = |l: &List| piece[l.at.clone()].to_string();
    let drill = pad.get("drill");
    let of_pad = |name: &str| if name == "offset" { drill.and_then(|d| d.get(name)) } else { pad.get(name) };
    let set = |l: &&List| value(l, 1).zip(value(l, 2)).is_some_and(|p| p != (0.0, 0.0));
    let inherits = |l: &List| l.atom(1).is_some_and(|a| a.text == "-1");

    // To the back.
    let mut said = format!("(layer \"B.Cu\" (shape {})", shape.text);
    for name in SAID {
        said += &match of_pad(name) {
            // The rest of it is about the whole pad.
            Some(l) if name == "options" => l.get("anchor").map_or(String::new(), |a| format!(" (options {})", text(a))),
            Some(l) if name == "offset" && !set(&l) => String::new(),
            Some(l) => format!(" {}", text(l)),
            None if name == "zone_connect" => " (zone_connect -1)".into(),
            None => String::new(),
        };
    }
    said.push(')');

    // To the front.
    let mut puts = Puts::new(ORDER);
    new.atom(shape, back.get("shape").and_then(|s| s.atom(1)).map_or(shape.text, |a| a.text));
    for name in SAID.into_iter().filter(|n| *n != "offset") {
        let now = match back.get(name) {
            Some(l) if name == "zone_connect" && inherits(l) => String::new(),
            Some(l) if name == "options" => l.get("anchor").map_or(String::new(), |a| format!("(options (clearance outline) {})", text(a))),
            Some(l) => text(l),
            None => String::new(),
        };
        if pad.get(name).is_some() || !now.is_empty() {
            puts.put(pad, name, &now);
        }
    }
    // KiCad says that it is in the middle if it isn't on another layer.
    let elsewhere = of_pad("offset").filter(set).is_some() || layers.iter().any(|l| l.get("offset").filter(set).is_some());
    let offset = back.get("offset").filter(set).map(&text).unwrap_or(if elsewhere { "(offset 0 0)".into() } else { String::new() });
    match (drill, of_pad("offset")) {
        (_, Some(old)) => new.set(old.at.clone(), offset),
        (Some(drill), None) if !offset.is_empty() => new.set(drill.at.end - 1..drill.at.end - 1, format!(" {offset}")),
        (None, None) if !offset.is_empty() => puts.put(pad, "drill", &format!("(drill {offset})")),
        _ => {}
    }
    puts.give(new);

    // Those inside go the other way around, and the back stays the last.
    let number = |name: &str| name.trim_start_matches("In").trim_end_matches(".Cu").parse::<usize>().unwrap_or(usize::MAX);
    let mut all: Vec<(String, String)> = layers
        .iter()
        .map(|l| match named(l) {
            name if name == "B.Cu" => (name, said.clone()),
            name => {
                let now = if name == "Inner" { None } else { other(&name) }.unwrap_or_else(|| name.clone());
                let at = atoms(l).next().expect("it has a name").range();
                (now.clone(), format!("{}\"{now}\"{}", &piece[l.at.start..at.start], &piece[at.end..l.at.end]))
            }
        })
        .collect();
    all.sort_by_key(|(name, _)| number(name));
    for (at, (_, text)) in layers.iter().zip(all) {
        new.set(at.at.clone(), text);
    }
    Ok(())
}
