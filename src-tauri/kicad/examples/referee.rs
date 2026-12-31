//! Makes edits to the files of a folder with this library, for `scripts/referee.py` to compare with what KiCad makes of
//! the same edits: `referee <folder> <edits.json> [--mistake]`.
//!
//! An edit is `{"ids": [...], "field": "Value", "value": "10k"}` or `{"id": "...", "x": 1500000, "y": 0}`, in nanometres.
//! Everything else is laid out anew, so that KiCad judges that too.

use kicad::{File, Kind, Project, Refused, Text, Work, number, parse, set_part_field, tidy};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, project: &mut Project) {
    for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        if path.is_dir() {
            walk(&path, project);
        } else if let Some(kind) = path.extension().and_then(|e| Kind::of(e.to_str()?)).filter(|k| *k != Kind::Project) {
            let file = File::read(kind, std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            // KiCad has saved those of the project. Others in the folder can be older.
            if file.look_only().is_none() {
                project.open(&path, file);
            }
        }
    }
}

/// `mistake`: with a decimal too few, for the referee to find.
fn move_to(piece: &str, nanometres: [i64; 2], mistake: bool) -> Text {
    let list = parse(piece).unwrap();
    let at = list.get("at").unwrap();
    let mut text = piece.to_string();
    for (n, value) in [(2, nanometres[1]), (1, nanometres[0])] {
        let mm = value as f64 / 1e6;
        text.replace_range(at.atom(n).unwrap().range(), &number(if mistake { (mm * 1e5).trunc() / 1e5 } else { mm }));
    }
    text.into()
}

fn all(work: &mut Work, edits: &[Value], mistake: bool) -> Result<(), Refused> {
    let files: Vec<PathBuf> = work.files().map(|(p, _)| p.into()).collect();
    for edit in edits {
        if let Some(ids) = edit["ids"].as_array() {
            let ids: Vec<String> = ids.iter().map(|id| id.as_str().unwrap().into()).collect();
            set_part_field(work, &ids, edit["field"].as_str().unwrap(), edit["value"].as_str().unwrap())?;
            continue;
        }
        let own = format!("(uuid \"{}\")", edit["id"].as_str().unwrap());
        let found = work.files().find_map(|(p, f)| {
            let at = f.pieces().iter().position(|piece| piece.trim_start().starts_with("(footprint") && piece.split("(property").next().unwrap().contains(&own))?;
            Some((p.to_path_buf(), at, f.pieces()[at].clone()))
        });
        let (path, at, piece) = found.unwrap_or_else(|| panic!("there is no footprint with {own}"));
        work.replace(&path, at..at + 1, vec![move_to(&piece, ["x", "y"].map(|v| edit[v].as_i64().unwrap()), mistake)])?;
    }
    for path in files {
        let pieces = work.files().find(|(p, _)| *p == path).unwrap().1.pieces().to_vec();
        let anew = pieces.iter().map(|p| {
            let list = p.trim_start();
            if list.starts_with('(') { Text::from(format!("{}{}", &p[..p.len() - list.len()], tidy(list, 1).unwrap())) } else { p.clone() }
        });
        work.replace(&path, 0..pieces.len(), anew.collect())?;
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let edits: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let mut project = Project::default();
    walk(Path::new(&args[1]), &mut project);
    project.change("the referee's", |work| all(work, &edits, args.get(3).is_some_and(|a| a == "--mistake"))).unwrap_or_else(|e| panic!("{e}"));
    for path in project.unsaved() {
        std::fs::write(path, project.file(path).unwrap().to_string()).unwrap();
    }
}
