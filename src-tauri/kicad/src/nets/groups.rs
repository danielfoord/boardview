//! Names for groups of nets, to have them in buses: `{I2C}` for `{SDA SCL}`.

use super::{Drawn, aliases, plain};
use crate::act::name;
use crate::bus::members;
use crate::file::{File, Kind};
use crate::project::{Refused, Work};
use crate::tree::set_setting;
use serde::{Deserialize, Serialize};
use serde_json::{Map, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Group {
    pub name: String,
    /// Names of nets, rows such as `D[0..7]`, and other groups.
    pub members: Vec<String>,
}

fn no<T>(why: String) -> Result<T, Refused> {
    Err(Refused::Missing(why))
}

/// Those of a project, in the order of their names.
pub fn groups<'f>(project: &Path, files: impl Iterator<Item = (&'f Path, &'f File)>) -> Vec<Group> {
    let (settings, sheets): (Vec<_>, Vec<_>) = files.filter(|(p, f)| *p == project || f.kind() == Kind::Sheet).partition(|(p, _)| *p == project);
    let drawn: Vec<Drawn> = sheets.into_iter().filter(|(_, f)| f.pieces().iter().any(|p| name(p) == "bus_alias")).map(|(p, f)| Drawn::read(p, f)).collect();
    let all: BTreeMap<_, _> = aliases(settings.first().map(|(_, f)| *f), drawn.iter()).into_iter().collect();
    all.into_iter().map(|(name, members)| Group { name, members }).collect()
}

/// What a bus with a name has in it. Nothing if that is no name for one.
pub fn members_of<'f>(project: &Path, files: impl Iterator<Item = (&'f Path, &'f File)>, bus: &str) -> Vec<String> {
    let groups = groups(project, files).into_iter().map(|g| (g.name, g.members)).collect();
    members(&plain(bus.trim()), &groups).unwrap_or_default().into_iter().map(|(_, name)| name).collect()
}

/// Gives a project these, and no others.
pub fn set_groups(work: &mut Work, project: &Path, new: &[Group]) -> Result<(), Refused> {
    let mut all: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for Group { name, members } in new {
        let name = name.trim();
        if name.is_empty() {
            return no("A group needs a name.".into());
        }
        if name.contains(|c: char| c.is_whitespace() || c.is_control() || "{}[],/\"".contains(c)) {
            return no(format!("{name}: the name of a group can't have spaces, commas, slashes, quotes or brackets in it."));
        }
        let members: Vec<String> = members.iter().map(|m| plain(m.trim())).filter(|m| !m.is_empty()).collect();
        if members.is_empty() {
            return no(format!("{name} has nothing in it."));
        }
        if let Some(bad) = members.iter().find(|m| !is_member(m)) {
            return no(format!("{name}: {bad} can't be the name of a net in a bus."));
        }
        if all.insert(name.into(), members).is_some() {
            return no(format!("There are two groups {name}."));
        }
    }
    for name in all.keys() {
        let (mut open, mut seen) = (vec![name], BTreeSet::new());
        while let Some(next) = open.pop() {
            for inner in all.get(next).into_iter().flatten().filter(|m| all.contains_key(*m) && seen.insert(*m)) {
                open.push(inner);
            }
        }
        if seen.contains(name) {
            return no(format!("{name} would be in itself."));
        }
    }
    // Older files have them on the sheets. They would come back from there.
    let places = |f: &File| f.pieces().iter().enumerate().filter(|(_, p)| name(p) == "bus_alias").map(|(n, _)| n).collect::<Vec<_>>();
    let old: Vec<(PathBuf, Vec<usize>)> = work.files().filter(|(_, f)| f.kind() == Kind::Sheet).map(|(p, f)| (p.into(), places(f))).collect();
    for (path, places) in old {
        places.into_iter().rev().try_for_each(|n| work.replace(&path, n..n + 1, Vec::new()))?;
    }
    let all: Map<_, _> = all.into_iter().map(|(name, members)| (name, json!(members))).collect();
    set_setting(work, project, &["schematic", "bus_aliases"], &all.into())
}

/// One word, in which each bracket is closed again.
fn is_member(text: &str) -> bool {
    let mut deep = 0;
    !text.contains(|c: char| c.is_whitespace() || c.is_control() || ",\"".contains(c))
        && text.chars().all(|c| {
            deep += i32::from(c == '{') - i32::from(c == '}');
            deep >= 0
        })
        && deep == 0
}
