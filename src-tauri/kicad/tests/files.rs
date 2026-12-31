//! Real files: the examples, and with KICAD_FILES=<folder> any others, such as KiCad's demos.

use kicad::{File, Kind, LookOnly, set_field, tidy};
use std::path::{Path, PathBuf};

fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found)
        } else if kind(&path).is_some() {
            found.push(path)
        }
    }
}

fn kind(path: &Path) -> Option<Kind> {
    Kind::of(path.extension()?.to_str()?)
}

fn files() -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples"), &mut found);
    assert!(found.len() >= 7);
    if let Some(more) = std::env::var_os("KICAD_FILES") {
        let own = found.len();
        walk(Path::new(&more), &mut found);
        assert!(found.len() > own, "there are no KiCad files in KICAD_FILES");
    }
    found
}

/// The first line that differs, for a message that can be read.
fn difference(a: &str, b: &str) -> String {
    let at = a.lines().zip(b.lines()).position(|(a, b)| a != b);
    at.map_or("one is longer".into(), |n| format!("line {}:\n  {}\n  {}", n + 1, a.lines().nth(n).unwrap(), b.lines().nth(n).unwrap()))
}

#[test]
fn every_file_comes_out_byte_for_byte_the_same() {
    for path in files() {
        let text = std::fs::read_to_string(&path).unwrap();
        let file = File::read(kind(&path).unwrap(), text.clone()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(file.to_string() == text, "{} has changed", path.display());
    }
}

#[test]
fn what_is_written_anew_looks_as_if_kicad_had_written_it() {
    let (mut tried, mut wrong) = (0, Vec::new());
    for path in files() {
        let text = std::fs::read_to_string(&path).unwrap();
        let file = File::read(kind(&path).unwrap(), text).unwrap();
        // Other programs write these too, each in its own way.
        let by_kicad = ["pcbnew", "eeschema", "kicad_symbol_editor"].iter().any(|g| file.pieces().iter().take(3).any(|p| p.contains(&format!("(generator \"{g}\")"))));
        if file.kind() == Kind::Project || file.look_only().is_some() || !by_kicad {
            continue;
        }
        for piece in file.pieces().iter().filter(|p| p.trim_start().starts_with('(')) {
            let (was, now) = (piece.trim_start(), tidy(piece, 1).unwrap());
            tried += 1;
            if was != now {
                wrong.push(format!("{}: {}", path.display(), difference(was, &now)));
                break;
            }
        }
    }
    assert!(tried > 100, "only {tried} pieces");
    assert!(wrong.is_empty(), "{} files, such as {}", wrong.len(), wrong[..wrong.len().min(5)].join("\n"));
}

#[test]
fn one_changed_field_changes_only_its_own_line() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/night-light/night-light.kicad_pcb");
    let text = std::fs::read_to_string(path).unwrap();
    let mut file = File::read(Kind::Board, text.clone()).unwrap();
    assert_eq!(file.look_only(), None::<LookOnly>);
    let at = file.pieces().iter().position(|p| p.contains("(property \"Reference\" \"R1\"")).unwrap();
    let new = set_field(&file.pieces()[at], "Value", "470").unwrap();
    file.replace(at..at + 1, [new]);
    let now = file.to_string();
    let changed: Vec<_> = text.lines().zip(now.lines()).filter(|(a, b)| a != b).collect();
    assert_eq!(changed, [("\t\t(property \"Value\" \"330\"", "\t\t(property \"Value\" \"470\"")]);
    assert_eq!(text.lines().count(), now.lines().count());
}
