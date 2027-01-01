//! Which sheets are on which, and where each of them is used.

use crate::act::{id_of, name};
use crate::field::fields;
use crate::file::{File, Kind};
use crate::json;
use crate::project::Refused;
use crate::sexpr::{List, parse};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

pub(crate) fn text_of(list: &List, name: &str) -> Option<String> {
    Some(list.get(name)?.atom(1)?.value().into_owned())
}

/// The id that a sheet's file has for itself.
pub(crate) fn file_id(file: &File) -> Option<String> {
    file.pieces().iter().find(|p| name(p) == "uuid").and_then(|p| Some(parse(p).ok()?.atom(1)?.value().into_owned()))
}

/// A sheet that is on no other one.
pub(crate) struct Top {
    pub file: PathBuf,
    pub name: Option<String>,
}

/// Those that the project's settings say, or else the one with the name of the project. Without settings it can be any.
pub(crate) fn tops<'f>(files: impl Iterator<Item = (&'f Path, &'f File)>) -> Vec<Top> {
    let files: Vec<_> = files.collect();
    let Some((project, settings)) = files.iter().find(|(_, f)| f.kind() == Kind::Project) else {
        return files.iter().filter(|(_, f)| f.kind() == Kind::Sheet).map(|(p, _)| Top { file: p.to_path_buf(), name: None }).collect();
    };
    let settings = json::read(settings);
    let text = |value: &Value| value.as_str().filter(|t| !t.is_empty()).map(str::to_string);
    let listed = settings["schematic"]["top_level_sheets"].as_array().into_iter().flatten();
    let listed: Vec<Top> = listed.filter_map(|s| Some(Top { file: resolve(project, &text(&s["filename"])?), name: text(&s["name"]) })).collect();
    if listed.is_empty() { vec![Top { file: project.with_extension("kicad_sch"), name: None }] } else { listed }
}

/// Every place where a sheet is used, by the ids down to it. A file can still say where it was used once.
pub(crate) fn places<'f>(files: impl Iterator<Item = (&'f Path, &'f File)>) -> HashSet<String> {
    let all: Vec<_> = files.collect();
    let first = tops(all.iter().copied());
    let files: HashMap<&Path, &File> = all.into_iter().filter(|(_, f)| f.kind() == Kind::Sheet).collect();
    let on = |path: &Path| -> Vec<(String, PathBuf)> {
        let sheets = files[path].pieces().iter().filter(|p| name(p) == "sheet");
        sheets.filter_map(|p| Some((id_of(p)?, sheet_file(p, path, files.iter().map(|(p, f)| (*p, *f))).ok()?))).collect()
    };
    let sheets: HashMap<PathBuf, Vec<(String, PathBuf)>> = files.keys().map(|p| (p.to_path_buf(), on(p))).collect();
    let mut all = HashSet::new();
    for Top { file, .. } in first {
        let Some(own) = files.get(&*file).and_then(|f| file_id(f)) else { continue };
        let mut left = vec![(file, format!("/{own}"))];
        while let Some((file, place)) = left.pop().filter(|_| all.len() < MOST_PLACES) {
            left.extend(sheets[&file].iter().map(|(id, child)| (child.clone(), format!("{place}/{id}"))));
            all.insert(place);
        }
    }
    all
}
/// A sheet that is on itself has to end somewhere.
const MOST_PLACES: usize = 10_000;

/// The file of a sheet that is drawn on another, if the project has it.
pub(crate) fn sheet_file<'f>(piece: &str, on: &Path, mut files: impl Iterator<Item = (&'f Path, &'f File)>) -> Result<PathBuf, Refused> {
    let all = fields(piece);
    let field = |names: [&str; 2]| all.iter().find(|(n, _)| names.contains(&n.as_str())).map(|(_, v)| v.as_str()).unwrap_or_default();
    let (title, file) = (field(["Sheetname", "Sheet name"]), field(["Sheetfile", "Sheet file"]));
    let path = resolve(on, file);
    files
        .find(|(p, _)| *p == path)
        .map(|(p, _)| p.to_path_buf())
        .ok_or_else(|| Refused::Missing(format!("The sheet {title} is in the file {file}, and this project has no such file.")))
}

/// A file that another one names, from the folder of that.
pub(crate) fn resolve(on: &Path, file: &str) -> PathBuf {
    let mut path = PathBuf::new();
    for part in on.parent().unwrap_or(Path::new("")).join(file.replace('\\', "/")).components() {
        match part {
            Component::ParentDir => drop(path.pop()),
            Component::CurDir => {}
            other => path.push(other),
        }
    }
    path
}
