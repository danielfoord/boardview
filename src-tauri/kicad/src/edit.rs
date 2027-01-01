//! What can be done to a project.

use crate::field::{fields, set_field};
use crate::file::File;
use crate::project::{Project, Refused, Work};
use crate::sexpr::parse;
use crate::text::Text;
use std::path::{Path, PathBuf};

/// Whether a piece is a symbol on a sheet or a footprint on a board, and has one of the ids.
fn is_part(piece: &str, ids: &[String]) -> bool {
    let after = piece.trim_start().strip_prefix("(symbol").or_else(|| piece.trim_start().strip_prefix("(footprint"));
    if !after.is_some_and(|a| a.starts_with(|c: char| c.is_whitespace() || c == '(')) || !ids.iter().any(|id| piece.contains(id.as_str())) {
        return false;
    }
    // The id can also be in another place, such as in the path of the symbol that a footprint is for.
    let own = parse(piece).ok().and_then(|p| Some(p.get("uuid")?.atom(1)?.value().into_owned()));
    own.is_some_and(|own| ids.contains(&own))
}

/// The fields of a part that has one of the ids, as they are written in the file. Those of its other units and of its
/// footprint are added if it doesn't have them itself. Fails if one of its files can't be edited.
pub fn part_fields(project: &Project, ids: &[String]) -> Result<Vec<(String, String)>, Refused> {
    let mut found: Vec<(String, String)> = Vec::new();
    for (path, file) in project.files() {
        for piece in file.pieces().iter().filter(|p| is_part(p, ids)) {
            if let Some(why) = file.look_only() {
                return Err(Refused::LookOnly(path.file_name().unwrap_or_default().to_string_lossy().into(), why));
            }
            for (name, value) in fields(piece) {
                if !found.iter().any(|(n, _)| *n == name) {
                    found.push((name, value));
                }
            }
        }
    }
    Ok(found)
}

/// Gives a field another value in every part that has one of the ids and that field: in each unit of a symbol, and in
/// its footprint.
pub fn set_part_field(work: &mut Work, ids: &[String], name: &str, value: &str) -> Result<(), Refused> {
    let mut new: Vec<(PathBuf, usize, Text)> = Vec::new();
    for (path, file) in work.files() {
        for (at, piece) in file.pieces().iter().enumerate().filter(|(_, p)| is_part(p, ids)) {
            new.extend(set_field(piece, name, value).map(|piece| (path.to_path_buf(), at, piece)));
        }
    }
    if new.is_empty() {
        return Err(Refused::Missing(format!("There is no field {name} any more.")));
    }
    new.into_iter().try_for_each(|(path, at, piece)| work.replace(&path, at..at + 1, vec![piece]))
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
