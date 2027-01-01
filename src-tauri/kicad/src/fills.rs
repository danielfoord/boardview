//! Whether the copper that fills the zones of a board still fits what is around it.

use crate::file::File;
use crate::place::atoms;
use crate::sexpr::{List, parse};
use crate::text::Text;
use std::collections::HashSet;

fn filled(piece: &str) -> bool {
    piece.contains("(filled_polygon")
}

/// What is left of a piece when everything is taken out that no fill goes by, or nothing.
fn counts(piece: &str) -> Option<String> {
    let list = parse(piece).ok()?;
    let on_copper = |l: &List| {
        let layers = l.lists().filter(|l| matches!(l.name(), "layer" | "layers"));
        layers.flat_map(atoms).any(|a| a.value().ends_with(".Cu") || a.value() == "Edge.Cuts")
    };
    let text = |l: &List| piece[l.at.clone()].to_string();
    let parts = |names: &dyn Fn(&List) -> bool| list.lists().filter(|l| names(l)).map(text).collect::<Vec<_>>().join(" ");
    match list.name() {
        "footprint" => {
            let drawn = |l: &List| l.name().starts_with("fp_") && on_copper(l);
            Some(parts(&|l| matches!(l.name(), "at" | "layer" | "pad" | "zone" | "net_tie_pad_groups" | "clearance" | "zone_connect") || drawn(l)))
        }
        "zone" => Some(parts(&|l| !matches!(l.name(), "uuid" | "name" | "hatch" | "filled_polygon"))),
        "segment" | "arc" | "via" => Some(parts(&|l| l.name() != "uuid")),
        name if name.starts_with("gr_") || name == "image" => on_copper(&list).then(|| parts(&|l| l.name() != "uuid")),
        "net" | "setup" | "layers" => Some(piece.trim().into()),
        _ => None,
    }
}

/// `then` is the board when its zones were filled. They no longer fit if anything of copper, an edge or a zone has
/// another place or form since.
pub fn out_of_date(then: &File, now: &File) -> bool {
    if !now.pieces().iter().any(|p| filled(p)) {
        return false;
    }
    let same: HashSet<*const u8> = then.pieces().iter().map(|p| p.as_ptr()).collect();
    let kept: HashSet<*const u8> = now.pieces().iter().map(|p| p.as_ptr()).filter(|p| same.contains(p)).collect();
    let others = |file: &File| {
        let new = |p: &&Text| !kept.contains(&p.as_ptr());
        let mut all: Vec<_> = file.pieces().iter().filter(new).filter_map(|p| counts(p)).collect();
        all.sort();
        all
    };
    others(then) != others(now)
}
