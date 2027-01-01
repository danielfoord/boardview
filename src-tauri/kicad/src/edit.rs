//! What can be done to a project.

use crate::act::name;
use crate::field::{add_field, fields, set_field};
use crate::file::File;
use crate::place::Changes;
use crate::project::{Project, Refused, Work};
use crate::quote;
use crate::sexpr::parse;
use crate::sheets::{places, text_of};
use crate::text::Text;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The id of a symbol on a sheet, or of a footprint on a board.
fn part(piece: &str) -> Option<String> {
    matches!(name(piece), "symbol" | "footprint").then(|| parse(piece).ok()).flatten()?.get("uuid").map(|id| id.atom(1).map_or_else(String::new, |a| a.value().into()))
}

/// The names and values of a part, in the order of the file.
pub type Fields = Vec<(String, String)>;

/// The fields of each symbol and footprint by its id, as they are written in the file.
pub fn fields_of(project: &Project, ids: Option<&HashSet<String>>) -> Vec<(String, Fields)> {
    let pieces = project.files().flat_map(|(_, f)| f.pieces());
    let wanted = pieces.filter(|p| ids.is_none_or(|ids| p.split('"').any(|w| ids.contains(w))));
    wanted.filter_map(|p| Some((part(p).filter(|id| ids.is_none_or(|ids| ids.contains(id)))?, fields(p)))).collect()
}

/// A value for a field of some symbols and footprints.
#[derive(Clone, Debug, Deserialize)]
pub struct Set {
    pub ids: Vec<String>,
    pub field: String,
    pub value: String,
}

/// Gives fields other values. One that isn't there yet is added, except for the footprint: that on the board stays
/// until it is replaced by another one.
pub fn set_fields(work: &mut Work, sets: &[Set], new_id: &mut dyn FnMut() -> String) -> Result<(), Refused> {
    let mut by_id: HashMap<&str, Vec<&Set>> = HashMap::new();
    for set in sets {
        match set.field.trim() {
            "" => return Err(Refused::Missing("A field has to have a name.".into())),
            "Reference" => return Err(Refused::Missing("Each part has a reference of its own.".into())),
            _ => set.ids.iter().for_each(|id| by_id.entry(id).or_default().push(set)),
        }
    }
    let mut new: Vec<(PathBuf, usize, Text)> = Vec::new();
    let mut found = false;
    for (path, file) in work.files() {
        for (at, old) in file.pieces().iter().enumerate() {
            let Some(sets) = old.split('"').any(|w| by_id.contains_key(w)).then(|| by_id.get(&*part(old)?)).flatten() else { continue };
            let mut piece = old.clone();
            for Set { field, value, .. } in sets.iter().filter(|s| s.field != "Footprint" || name(old) == "symbol") {
                let now = set_field(&piece, field, value).or_else(|| if value.is_empty() { Some(piece.clone()) } else { add_field(&piece, field, value, &new_id()) });
                piece = now.ok_or_else(|| Refused::Missing(format!("{field} can't be added to it.")))?;
                found = true;
            }
            if piece != *old {
                new.push((path.into(), at, piece));
            }
        }
    }
    if !found {
        return Err(Refused::Missing("What was to be changed is no longer there.".into()));
    }
    new.into_iter().try_for_each(|(path, at, piece)| work.replace(&path, at..at + 1, vec![piece]))
}

/// Gives a part another reference, each of its units and its footprint. `id` is the footprint that is meant, when there
/// are several with that reference and no symbol, such as holes.
pub fn set_reference(work: &mut Work, old: &str, new: &str, id: Option<&str>) -> Result<(), Refused> {
    let no = |why: String| Err(Refused::Missing(why));
    if new.is_empty() || new.starts_with(|c: char| c.is_ascii_digit()) || new.contains(|c: char| c.is_whitespace() || c == '"') {
        return no("A reference starts with a letter and has no spaces, such as R12.".into());
    }
    let places = places(work.files());
    let (mut symbols, mut footprints): (BTreeMap<(PathBuf, usize), Text>, Vec<_>) = Default::default();
    for (path, file) in work.files() {
        for (at, piece) in file.pieces().iter().enumerate() {
            // Any other piece with the text isn't about a part.
            if !matches!(name(piece), "symbol" | "footprint") || ![old, new].iter().any(|r| piece.contains(&quote(r))) {
                continue;
            }
            let Ok(list) = parse(piece) else { continue };
            let said = fields(piece).into_iter().find(|(n, _)| n == "Reference").map(|(_, v)| v);
            if list.name() == "footprint" {
                if said.as_deref() == Some(new) {
                    return no(format!("{new} is taken."));
                }
                if said.as_deref() == Some(old) {
                    footprints.push((path.to_path_buf(), at, piece.clone(), part(piece)));
                }
                continue;
            }
            let (mut changes, mut first, mut count) = (Changes::default(), None, 0);
            for place in list.get("instances").into_iter().flat_map(|i| i.lists()).flat_map(|p| p.all("path")) {
                let Some(mut reference) = text_of(place, "reference") else { continue };
                if place.atom(1).is_some_and(|a| places.contains(&*a.value())) {
                    if reference == new {
                        return no(format!("{new} is taken."));
                    }
                    if reference == old {
                        changes.atom(place.get("reference").and_then(|r| r.atom(1)).expect("it was read"), quote(new));
                        (reference, count) = (new.into(), count + 1);
                    }
                }
                first.get_or_insert(reference);
            }
            if count > 0 {
                let mut now = changes.done(piece);
                // KiCad has that of the first place there, whichever sheet shows.
                if let Some(first) = first.filter(|_| said.as_deref() == Some(old)) {
                    now = set_field(&now, "Reference", &first).unwrap_or(now);
                }
                symbols.insert((path.into(), at), now);
            }
        }
    }
    if !symbols.is_empty() && !new.ends_with(|c: char| c.is_ascii_digit()) {
        return no("In a schematic a reference ends with a number, such as R12.".into());
    }
    if symbols.is_empty() && footprints.len() > 1 && id.is_some() {
        footprints.retain(|(.., own)| own.as_deref() == id);
    }
    if symbols.is_empty() && footprints.is_empty() {
        return no(format!("There is no {old} any more."));
    }
    for (path, at, piece, _) in footprints {
        symbols.insert((path, at), set_field(&piece, "Reference", new).expect("it has one"));
    }
    symbols.into_iter().try_for_each(|((path, at), piece)| work.replace(&path, at..at + 1, vec![piece]))
}

/// Gives a file all the pieces of another version of it. Only those between the first and the last that differ are replaced.
pub fn set_file(work: &mut Work, path: &Path, to: &File) -> Result<(), Refused> {
    let from = work.files().find(|(p, _)| *p == path).ok_or_else(|| Refused::NotOpen(path.into()))?.1.pieces();
    let same = |n: &(usize, (&Text, &Text))| n.1.0 == n.1.1;
    let start = from.iter().zip(to.pieces()).enumerate().take_while(same).count();
    let end = from[start..].iter().rev().zip(to.pieces()[start..].iter().rev()).enumerate().take_while(same).count();
    let (at, with) = (start..from.len() - end, to.pieces()[start..to.pieces().len() - end].to_vec());
    work.replace(path, at, with)
}
