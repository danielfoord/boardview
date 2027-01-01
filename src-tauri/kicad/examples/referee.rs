//! Makes edits to the files of a folder with this library, for `scripts/referee.py` to compare with what KiCad makes of
//! the same edits: `referee <folder> <edits.json> [--mistake]`.
//!
//! An edit is `{"ids": [...], "field": "Value", "value": "10k"}`, or `{"file": "a.kicad_pcb", "acts": [...]}` with what
//! the page sends.
//! Everything else is laid out anew, so that KiCad judges that too.

use kicad::{Act, File, Kind, Project, Refused, Step, Text, Work, act, set_part_field, tidy};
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

fn all(work: &mut Work, edits: &[Value], mistake: bool) -> Result<(), Refused> {
    let files: Vec<PathBuf> = work.files().map(|(p, _)| p.into()).collect();
    for edit in edits {
        if let Some(file) = edit["file"].as_str() {
            let path = files.iter().find(|f| f.ends_with(file)).unwrap_or_else(|| panic!("there is no {file} that can be edited"));
            let mut acts: Vec<Act> = serde_json::from_value(edit["acts"].clone()).unwrap();
            // With a decimal too few, for the referee to find.
            for act in acts.iter_mut().filter(|_| mistake) {
                if let Act::Place { steps, .. } = act
                    && let Some(Step::Move(by)) = steps.first_mut()
                {
                    *by = by.map(|mm| (mm * 1e5).trunc() / 1e5);
                }
            }
            act(work, path, &acts)?;
            continue;
        }
        let ids: Vec<String> = edit["ids"].as_array().unwrap().iter().map(|id| id.as_str().unwrap().into()).collect();
        set_part_field(work, &ids, edit["field"].as_str().unwrap(), edit["value"].as_str().unwrap())?;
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
