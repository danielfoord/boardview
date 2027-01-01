//! Makes edits to the files of a folder with this library, for `scripts/referee.py` to compare with what KiCad makes of
//! the same edits: `referee <folder> <edits.json> [--mistake]`.
//!
//! An edit is `{"ids": [...], "field": "Value", "value": "10k"}`, `{"was": "R1", "reference": "R99"}`, or `{"file": "a.kicad_pcb", "acts": [...]}` with what
//! the page sends. `{"file": "a.kicad_pcb", "project": "a", "again": "clipboard.txt"}` cuts everything but the sheets, and pastes it.
//! Everything else is laid out anew, so that KiCad judges that too.

use kicad::{Act, File, Kind, List, Project, Refused, Step, Target, Text, Work, act, copy, parse, prepare, set_fields, set_reference, tidy};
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
    let mut count = 0u64;
    let mut new_id = || {
        count += 1;
        format!("b0a2d71e-0000-4000-8000-{count:012x}")
    };
    for edit in edits {
        if let Some(was) = edit["was"].as_str() {
            set_reference(work, was, edit["reference"].as_str().unwrap(), None)?;
            continue;
        }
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
        set_fields(work, &[serde_json::from_value(edit.clone()).unwrap()], &mut new_id)?;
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

/// Cuts and pastes everything on a board or a sheet where it is.
fn again(project: &mut Project, path: &Path, name: &str, clipboard: &Path) {
    let lists = |p: &Project| p.file(path).unwrap().pieces().iter().map(|t| t.to_string()).collect::<Vec<_>>();
    let pieces = lists(project);
    let own = |f: &File| f.pieces().iter().filter_map(|p| parse(p).ok()).find(|l| l.name() == "uuid").map(|l| format!("/{}", l.atom(1).unwrap().value()));
    let first = project.files().find(|(p, _)| p.ends_with(format!("{name}.kicad_sch"))).and_then(|(_, f)| own(f)).unwrap_or_default();
    // Where a place ends that this file is used at: with itself, or with a sheet that names it.
    let called = path.file_name().unwrap().to_string_lossy().into_owned();
    let mut ends: Vec<String> = project.file(path).and_then(own).into_iter().collect();
    for sheet in project.files().flat_map(|(_, f)| f.pieces()).filter_map(|p| parse(p).ok()).filter(|l| l.name() == "sheet") {
        let file = sheet.all("property").find(|p| p.atom(1).is_some_and(|a| a.value() == "Sheetfile")).and_then(|p| p.atom(2));
        if file.is_some_and(|f| f.value().rsplit('/').next() == Some(&*called)) {
            ends.extend(sheet.get("uuid").and_then(|u| u.atom(1)).map(|a| format!("/{}", a.value())));
        }
    }
    let is_locked = |l: &List| l.get("locked").is_some_and(|l| l.atom(1).is_some_and(|a| a.text == "yes"));
    let members = |l: &List| l.get("members").into_iter().flat_map(|m| (1..).map_while(|n| Some(m.atom(n)?.value().into_owned()))).collect::<Vec<_>>();
    let locked: Vec<String> =
        pieces.iter().filter_map(|p| parse(p).ok()).filter(|l| l.name() == "generated" || (l.name() == "group" && is_locked(l))).flat_map(|l| members(&l)).collect();
    let (mut ids, mut sheets) = (Vec::new(), Vec::new());
    for list in pieces.iter().filter_map(|p| parse(p).ok()) {
        // With a place on a sheet that is used more often, it is on each of them.
        for of in list.get("instances").into_iter().flat_map(|i| i.lists()) {
            // A file can still have those of a project that it was copied from, and of where it was once.
            let paths = of.all("path").map(|p| p.atom(1).unwrap().value().into_owned()).filter(|p| p.starts_with(&first) && ends.iter().any(|e| p.ends_with(e.as_str())));
            for path in paths {
                if !sheets.contains(&path) {
                    sheets.push(path);
                }
            }
        }
        if !matches!(list.name(), "sheet" | "group" | "generated" | "image")
            && !is_locked(&list)
            && let Some(id) = list.get("uuid").and_then(|u| u.atom(1)).filter(|id| list.lists().count() > 1 && !locked.contains(&id.value().into_owned()))
        {
            ids.push(id.value().into_owned());
        }
    }
    // Another project can be in the same folder.
    if sheets.is_empty() && path.extension().is_some_and(|e| e == "kicad_sch") {
        return;
    }
    let text = copy(project, path, &ids, sheets.first().map_or("", |s| s)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(clipboard, &text).unwrap();
    project.change("cut", |w| act(w, path, &[Act::Remove { ids }])).unwrap_or_else(|e| panic!("{e}"));
    let mut count = 0u64;
    let mut new_id = || {
        count += 1;
        format!("b0a2d71e-0000-4000-8000-{count:012x}")
    };
    // A board can have the same reference more than once, as those of its holes.
    let keep = path.extension().is_some_and(|e| e == "kicad_pcb");
    let to = Target { file: path, project: name, sheets: &sheets, keep };
    let text = prepare(project, &text, &to, 1, &mut new_id).unwrap_or_else(|e| panic!("{e}")).remove(0);
    project.change("paste", |w| act(w, path, &[Act::Paste { text, steps: vec![] }])).unwrap_or_else(|e| panic!("{e}"));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let edits: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let mut project = Project::default();
    walk(Path::new(&args[1]), &mut project);
    let (pasted, edits): (Vec<Value>, Vec<Value>) = edits.into_iter().partition(|e| e["again"].is_string());
    for edit in pasted {
        let path = Path::new(&args[1]).join(edit["file"].as_str().unwrap());
        again(&mut project, &path, edit["project"].as_str().unwrap(), Path::new(edit["again"].as_str().unwrap()));
    }
    project.change("the referee's", |work| all(work, &edits, args.get(3).is_some_and(|a| a == "--mistake"))).unwrap_or_else(|e| panic!("{e}"));
    for path in project.unsaved() {
        std::fs::write(path, project.file(path).unwrap().to_string()).unwrap();
    }
}
