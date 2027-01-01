//! Changes to a whole project, made and undone.

use kicad::{Edit, File, Kind, Project, Refused, Text, part_fields, set_file, set_part_field};
use std::path::{Path, PathBuf};

const FILES: [&str; 4] = ["night-light.kicad_pro", "night-light.kicad_pcb", "night-light.kicad_sch", "channel.kicad_sch"];

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/night-light")
}

fn read() -> Project {
    let mut project = Project::default();
    for name in FILES {
        let path = folder().join(name);
        let kind = Kind::of(path.extension().unwrap().to_str().unwrap()).unwrap();
        project.open(&path, File::read(kind, std::fs::read_to_string(&path).unwrap()).unwrap());
    }
    project
}

fn texts(project: &Project) -> Vec<String> {
    project.files().map(|(_, f)| f.to_string()).collect()
}

/// Numbers that look random, but are the same in each run.
struct Dice(u64);
impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// What the page does with the edits it gets: it has the pieces, and no more.
fn follow(pages: &mut [(PathBuf, Vec<String>)], edits: &[Edit]) {
    for e in edits {
        let page = &mut pages.iter_mut().find(|(p, _)| *p == e.file).unwrap().1;
        page.splice(e.at..e.at + e.was.len(), e.now.iter().map(|t| t.to_string()));
    }
}

#[test]
fn hundreds_of_changes_are_undone_to_the_file_it_began_with_and_made_again() {
    let mut project = read();
    let before = texts(&project);
    let mut pages: Vec<_> = project.files().map(|(p, f)| (p.to_path_buf(), f.pieces().iter().map(|t| t.to_string()).collect::<Vec<_>>())).collect();
    let mut dice = Dice(20261231);
    let mut made = 0;
    for n in 0..600 {
        let edits = project
            .change(&format!("Change {n}"), |work| {
                // Up to four edits in any of the files.
                for _ in 0..1 + dice.below(4) {
                    let files: Vec<_> = work.files().map(|(p, f)| (p.to_path_buf(), f.pieces().len())).collect();
                    let (path, count) = files[dice.below(files.len())].clone();
                    let from = dice.below(count + 1);
                    let to = from + dice.below((count - from).min(3) + 1);
                    let new = (0..dice.below(3)).map(|i| Text::from(format!("\n\t(made {n} {i})"))).collect();
                    work.replace(&path, from..to, new)?;
                }
                Ok::<_, Refused>(())
            })
            .unwrap();
        made += usize::from(!edits.is_empty());
        follow(&mut pages, &edits);
        // Now and then some are undone on the way, and new ones made from there.
        for _ in 0..if dice.below(5) == 0 { dice.below(4) } else { 0 } {
            let Some((_, edits)) = project.undo() else { break };
            follow(&mut pages, &edits);
        }
    }
    assert!(made > 400, "only {made}");
    let after = texts(&project);
    assert_ne!(before, after);
    assert!(!project.unsaved().is_empty());
    let mut undone = 0;
    while let Some((_, edits)) = project.undo() {
        follow(&mut pages, &edits);
        undone += 1;
    }
    assert!(undone > 200, "only {undone}");
    assert!(texts(&project) == before, "it isn't what it began with");
    assert!(project.unsaved().is_empty());
    for ((_, page), (_, file)) in pages.iter().zip(project.files()) {
        assert!(page.iter().map(String::as_str).eq(file.pieces().iter().map(|p| &**p)));
    }
    while project.redo().is_some() {}
    assert!(texts(&project) == after);
}

#[test]
fn a_change_that_fails_leaves_nothing_behind() {
    let mut project = read();
    let before = texts(&project);
    let board = folder().join("night-light.kicad_pcb");
    let failed = project.change("Half", |work| {
        work.replace(&board, 3..5, vec![])?;
        work.replace(&board, 3..3, vec![Text::from("\n\t(a)".to_string())])?;
        work.replace(Path::new("/elsewhere.kicad_sch"), 0..0, vec![])
    });
    assert_eq!(failed, Err(Refused::NotOpen("/elsewhere.kicad_sch".into())));
    assert_eq!((texts(&project) == before, project.next()), (true, (None, None)));
}

/// The ids of R1 and R2, which are one symbol on a sheet that is used twice, and their footprints.
fn ids(project: &Project) -> Vec<String> {
    let mut ids = Vec::new();
    for (_, file) in project.files() {
        for piece in file.pieces().iter().filter(|p| p.contains("(reference \"R1\")") || p.contains("\"Reference\" \"R1\"") || p.contains("\"Reference\" \"R2\"")) {
            ids.push(kicad::parse(piece).unwrap().get("uuid").unwrap().atom(1).unwrap().value().into_owned());
        }
    }
    assert_eq!(ids.len(), 3);
    ids
}

#[test]
fn a_field_changes_in_the_schematic_and_on_the_board_at_once() {
    let mut project = read();
    let ids = ids(&project);
    let value = |project: &Project| part_fields(project, &ids).unwrap().into_iter().find(|(n, _)| n == "Value").unwrap().1;
    assert_eq!(value(&project), "330");
    let edits = project.change("Value of R1 and R2", |w| set_part_field(w, &ids, "Value", "470")).unwrap();
    assert_eq!((edits.len(), value(&project).as_str()), (3, "470"));
    let names: Vec<_> = project.unsaved().iter().map(|p| p.file_name().unwrap().to_str().unwrap().to_string()).collect();
    assert_eq!(names, ["channel.kicad_sch", "night-light.kicad_pcb"]);
    assert_eq!(project.next(), (Some("Value of R1 and R2"), None));
    // The same again is no change.
    assert_eq!(project.change("Again", |w| set_part_field(w, &ids, "Value", "470")).unwrap(), []);
    assert_eq!(project.undo().unwrap().0, "Value of R1 and R2");
    assert_eq!((project.next(), project.unsaved().len()), ((None, Some("Value of R1 and R2")), 0));
    assert!(matches!(project.change("None", |w| set_part_field(w, &ids, "Colour", "red")), Err(Refused::Missing(_))));
}

#[test]
fn a_file_of_another_version_isnt_changed_and_says_why() {
    let mut project = read();
    let path = folder().join("channel.kicad_sch");
    let old = std::fs::read_to_string(&path).unwrap().replace("(version 20260306)", "(version 20250114)");
    let ids = ids(&project);
    project.open(&path, File::read(Kind::Sheet, old).unwrap());
    let before = texts(&project);
    let why = "channel.kicad_sch can't be edited. It was saved by a KiCad before version 10. Open it in KiCad 10 and save it there to edit it here.";
    assert_eq!(project.change("Value", |w| set_part_field(w, &ids, "Value", "470")).unwrap_err().to_string(), why);
    assert_eq!(part_fields(&project, &ids).unwrap_err().to_string(), why);
    assert!(texts(&project) == before);
}

#[test]
fn reading_a_file_again_keeps_the_changes_only_if_it_is_the_same() {
    let mut project = read();
    let ids = ids(&project);
    project.change("Value", |w| set_part_field(w, &ids, "Value", "470")).unwrap();
    let path = folder().join("channel.kicad_sch");
    let text = std::fs::read_to_string(&path).unwrap();
    let sheet = |text: String| File::read(Kind::Sheet, text).unwrap();
    project.open(&path, sheet(text.clone()));
    assert_eq!((project.unsaved().len(), project.next().0), (2, Some("Value")));
    // One that no change is about.
    project.open(&folder().join("night-light.kicad_sch"), sheet("(kicad_sch (version 20260306))".into()));
    assert_eq!((project.unsaved().len(), project.next().0), (2, Some("Value")));
    project.open(&path, sheet(text.replace("330", "220")));
    assert_eq!((project.unsaved().len(), project.next()), (1, (None, None)));
}

#[test]
fn it_knows_what_was_done_since_everything_was_saved() {
    let mut project = read();
    let ids = ids(&project);
    let set = |project: &mut Project, value: &str| {
        project.change(value, |w| set_part_field(w, &ids[..1], "Value", value)).unwrap();
    };
    let save = |project: &mut Project| {
        for path in project.unsaved().into_iter().map(PathBuf::from).collect::<Vec<_>>() {
            let file = project.file(&path).unwrap().clone();
            project.saved(&path, file);
        }
    };
    set(&mut project, "a");
    set(&mut project, "b");
    assert_eq!(project.since(), ["a", "b"]);
    save(&mut project);
    assert!(project.since().is_empty() && project.unsaved().is_empty());
    project.undo();
    assert_eq!((project.since(), project.unsaved().is_empty()), (vec!["Undo b".to_string()], false));
    // There is no way back to what was saved.
    set(&mut project, "c");
    assert_eq!(project.since(), ["a", "c"]);
    save(&mut project);
    set(&mut project, "d");
    assert_eq!(project.since(), ["d"]);
}

#[test]
fn a_file_gets_the_pieces_of_another_version_and_only_those_that_differ_change() {
    let mut project = read();
    let ids = ids(&project);
    let was = project.files().map(|(p, f)| (p.to_path_buf(), f.clone())).collect::<Vec<_>>();
    project.change("one", |w| set_part_field(w, &ids[..1], "Value", "other")).unwrap();
    let path = project.unsaved()[0].to_path_buf();
    let other = project.file(&path).unwrap().clone();
    project.undo();
    let edits = project.change("again", |w| set_file(w, &path, &other)).unwrap();
    assert_eq!((edits.len(), edits[0].was.len(), edits[0].now.len()), (1, 1, 1));
    assert_eq!(project.file(&path).unwrap().to_string(), other.to_string());
    // One that is much shorter, and back.
    let (path, full) = was.iter().max_by_key(|(_, f)| f.pieces().len()).unwrap();
    let mut short = full.clone();
    short.replace(2..full.pieces().len() - 1, []);
    for to in [&short, full, full] {
        project.change("whole", |w| set_file(w, path, to)).unwrap();
        assert_eq!(project.file(path).unwrap().to_string(), to.to_string());
    }
}
