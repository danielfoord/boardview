//! The sheets of a project, and their pages. That KiCad reads what comes of it is for the referee to say.

use kicad::{File, Kind, Page, Paper, Project, Refused, Sheet, Work, add_sheet, file_for, move_sheet, nothing, page, parse, remove_sheet, rename_sheet, set_pages, tree};
use std::path::{Path, PathBuf};

const ROOT: &str = "/fb80fc04-e46a-5fbe-8f23-4fa9a43c55b2";
const LEFT: &str = "/fb80fc04-e46a-5fbe-8f23-4fa9a43c55b2/157eae97-6700-5aee-8350-6f09a0f21413";
const RIGHT: &str = "/fb80fc04-e46a-5fbe-8f23-4fa9a43c55b2/a403b165-bedd-548f-a884-57f899ba079e";
/// What `counting` gives the first new sheet.
const NEW: &str = "/00000000-0000-4000-9000-000000000001";

struct Lamp {
    project: Project,
    settings: PathBuf,
}

/// The example with its settings and both sheets.
fn lamp() -> Lamp {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/night-light").canonicalize().unwrap();
    let mut project = Project::default();
    for name in ["night-light.kicad_pro", "night-light.kicad_sch", "channel.kicad_sch"] {
        let path = dir.join(name);
        project.open(&path, File::read(Kind::at(&path).unwrap(), std::fs::read_to_string(&path).unwrap()).unwrap());
    }
    Lamp { project, settings: dir.join("night-light.kicad_pro") }
}

fn counting() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("00000000-0000-4000-9000-{n:012}")
    }
}

impl Lamp {
    fn tree(&self) -> Vec<Sheet> {
        tree(&self.settings, self.project.files())
    }
    /// Their pages and names, with a dot for each sheet that they are on.
    fn names(&self) -> Vec<String> {
        let all = self.tree();
        let depth = |n: usize| std::iter::successors(all[n].on, |n| all[*n].on).count();
        all.iter().enumerate().map(|(n, s)| format!("{}{} {}", ".".repeat(depth(n)), s.page.as_deref().unwrap_or("-"), s.name)).collect()
    }
    fn at(&self, name: &str) -> PathBuf {
        self.settings.with_file_name(name)
    }
    fn does(&mut self, work: impl FnOnce(&mut Work, &Path) -> Result<(), Refused>) -> Result<(), String> {
        let settings = self.settings.clone();
        self.project.change("it", |w| work(w, &settings)).map(drop).map_err(|e| e.to_string())
    }
    /// A new sheet in a file that isn't there yet.
    fn add(&mut self, name: &str, file: &str) -> Result<(), String> {
        let file = self.at(file);
        if self.project.file(&file).is_none() {
            self.project.open(&file, nothing(Kind::Sheet));
        }
        self.does(|w, p| add_sheet(w, p, name, &file, &mut counting()))
    }
    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.project.file(&self.settings).unwrap().to_string()).unwrap()
    }
    fn texts(&self) -> Vec<String> {
        self.project.files().map(|(_, f)| f.to_string()).collect()
    }
    /// The references in a file on one sheet.
    fn references(&self, file: &str, sheet: &str) -> Vec<String> {
        let file = self.project.file(&self.at(file)).unwrap();
        let symbols = file.pieces().iter().filter_map(|p| parse(p).ok()).filter(|l| l.name() == "symbol").collect::<Vec<_>>();
        let on = symbols.iter().flat_map(|s| s.get("instances").unwrap().lists()).flat_map(|p| p.all("path")).filter(|p| p.atom(1).unwrap().value() == sheet);
        on.map(|p| p.get("reference").unwrap().atom(1).unwrap().value().into_owned()).collect()
    }
}

#[test]
fn the_sheets_are_listed_by_their_pages() {
    let lamp = lamp();
    assert_eq!(lamp.names(), ["1 night-light", ".2 Left", ".3 Right"]);
    assert_eq!(lamp.tree().iter().map(|s| s.path.as_str()).collect::<Vec<_>>(), [ROOT, LEFT, RIGHT]);
    // The board alone has none.
    let mut alone = Project::default();
    alone.open(&lamp.settings, File::read(Kind::Project, "{}".into()).unwrap());
    assert_eq!(tree(&lamp.settings, alone.files()), []);
}

#[test]
fn a_new_sheet_has_the_paper_and_the_title_of_the_first_and_undoing_leaves_nothing() {
    let mut lamp = lamp();
    let before = lamp.texts();
    lamp.add("Power", "power.kicad_sch").unwrap();
    assert_eq!(lamp.names(), ["1 night-light", ".2 Left", ".3 Right", "4 Power"]);
    let (first, new) = ["night-light.kicad_sch", "power.kicad_sch"].map(|f| lamp.project.file(&lamp.at(f)).unwrap()).into();
    assert_eq!((page(new), new.look_only()), (page(first), None));
    let json = lamp.json();
    assert_eq!(
        json["schematic"]["top_level_sheets"],
        serde_json::json!([{"filename": "night-light.kicad_sch", "name": "night-light", "uuid": ROOT[1..]}, {"filename": "power.kicad_sch", "name": "Power", "uuid": NEW[1..]}])
    );
    assert_eq!(json["sheets"].as_array().unwrap().iter().map(|s| s[1].as_str().unwrap()).collect::<Vec<_>>(), ["night-light", "Left", "Right", "Power"]);
    assert_eq!(json["sheets"][1][0], LEFT[ROOT.len() + 1..]);
    lamp.project.undo().unwrap();
    assert_eq!(lamp.project.file(&lamp.at("power.kicad_sch")).unwrap().pieces().len(), 0);
    assert!(lamp.project.unsaved().is_empty());
    assert_eq!(lamp.texts().into_iter().filter(|t| t != "(kicad_sch\n)\n").collect::<Vec<_>>(), before);
}

#[test]
fn a_sheet_gets_another_name_but_none_that_is_taken() {
    let mut lamp = lamp();
    lamp.add("Power", "power.kicad_sch").unwrap();
    lamp.does(|w, p| rename_sheet(w, p, RIGHT, "East")).unwrap();
    lamp.does(|w, p| rename_sheet(w, p, NEW, "Supply")).unwrap();
    // One on another sheet can be called like one at the top.
    lamp.does(|w, p| rename_sheet(w, p, LEFT, "Supply")).unwrap();
    assert_eq!(lamp.names(), ["1 night-light", ".2 Supply", ".3 East", "4 Supply"]);
    assert_eq!(lamp.json()["sheets"][2][1], "East");
    let before = lamp.texts();
    for wrong in ["", " a", "a/b", "night-light", "NIGHT-light"] {
        assert!(lamp.does(|w, p| rename_sheet(w, p, NEW, wrong)).is_err(), "{wrong}");
        assert!(lamp.add(wrong, "other.kicad_sch").is_err(), "{wrong}");
    }
    assert!(lamp.does(|w, p| rename_sheet(w, p, LEFT, "east")).unwrap_err().contains("already"));
    assert_eq!(lamp.texts().into_iter().filter(|t| t != "(kicad_sch\n)\n").collect::<Vec<_>>(), before);
}

#[test]
fn sheets_change_places_and_their_pages_follow() {
    let mut lamp = lamp();
    lamp.add("Power", "power.kicad_sch").unwrap();
    lamp.does(|w, p| move_sheet(w, p, RIGHT, 0)).unwrap();
    assert_eq!(lamp.names(), ["1 night-light", ".2 Right", ".3 Left", "4 Power"]);
    // The first one goes with those on it.
    lamp.does(|w, p| move_sheet(w, p, NEW, 0)).unwrap();
    assert_eq!(lamp.names(), ["1 Power", "2 night-light", ".3 Right", ".4 Left"]);
    assert_eq!(lamp.json()["schematic"]["top_level_sheets"][0]["name"], "Power");
    lamp.does(|w, p| move_sheet(w, p, NEW, 9)).unwrap();
    assert_eq!(lamp.names(), ["1 night-light", ".2 Right", ".3 Left", "4 Power"]);
    let before = lamp.texts();
    lamp.does(|w, p| move_sheet(w, p, NEW, 1)).unwrap();
    assert_eq!(lamp.texts(), before, "it is there already");
}

#[test]
fn pages_keep_their_own_numbers() {
    let mut lamp = lamp();
    // What KiCad lets the user type.
    for (was, now) in [("(page \"2\")", "(page \"A2\")"), ("(page \"3\")", "(page \"A10\")")] {
        let path = lamp.at("night-light.kicad_sch");
        let text = lamp.project.file(&path).unwrap().to_string().replace(was, now);
        lamp.project.open(&path, File::read(Kind::Sheet, text).unwrap());
    }
    lamp.does(|w, p| move_sheet(w, p, RIGHT, 0)).unwrap();
    assert_eq!(lamp.names(), ["1 night-light", ".A2 Right", ".A10 Left"]);
    lamp.add("Power", "power.kicad_sch").unwrap();
    assert_eq!(
        lamp.names(),
        ["1 night-light", "4 Power", ".A2 Right", ".A10 Left"]
            .map(String::from)
            .to_vec()
            .into_iter()
            .filter(|n| !n.contains("Power"))
            .chain(["4 Power".into()])
            .collect::<Vec<_>>()
    );
    lamp.does(|w, p| remove_sheet(w, p, RIGHT, false)).unwrap();
    assert_eq!(lamp.names(), ["1 night-light", ".A10 Left", "4 Power"]);
}

#[test]
fn the_file_with_the_name_of_the_project_stays() {
    let mut lamp = lamp();
    lamp.add("Power", "power.kicad_sch").unwrap();
    assert!(lamp.does(|w, p| remove_sheet(w, p, ROOT, true)).unwrap_err().contains("KiCad needs night-light.kicad_sch"));
    lamp.does(|w, p| remove_sheet(w, p, ROOT, false)).unwrap();
    assert_eq!(lamp.names(), ["1 Power"]);
    assert!(!lamp.project.file(&lamp.at("night-light.kicad_sch")).unwrap().pieces().is_empty());
}

#[test]
fn a_sheet_goes_and_its_file_only_if_that_is_wanted() {
    let mut lamp = lamp();
    assert!(lamp.does(|w, p| remove_sheet(w, p, ROOT, false)).unwrap_err().contains("at least one"));
    lamp.add("Power", "power.kicad_sch").unwrap();
    let before = lamp.texts();
    assert!(lamp.does(|w, p| remove_sheet(w, p, LEFT, true)).unwrap_err().contains("still used"));
    assert_eq!(lamp.texts(), before, "nothing of it was done");
    lamp.does(|w, p| remove_sheet(w, p, LEFT, false)).unwrap();
    assert_eq!(lamp.names(), ["1 night-light", ".2 Right", "3 Power"]);
    lamp.does(|w, p| remove_sheet(w, p, NEW, false)).unwrap();
    assert_eq!(lamp.names(), ["1 night-light", ".2 Right"]);
    assert!(!lamp.project.file(&lamp.at("power.kicad_sch")).unwrap().pieces().is_empty());
    lamp.does(|w, p| remove_sheet(w, p, RIGHT, true)).unwrap();
    assert!(lamp.project.file(&lamp.at("channel.kicad_sch")).unwrap().pieces().is_empty());
    (0..3).for_each(|_| drop(lamp.project.undo().unwrap()));
    assert_eq!(lamp.texts(), before);
}

#[test]
fn a_sheet_that_comes_back_keeps_its_references_unless_they_were_taken() {
    let mut lamp = lamp();
    // On no other sheet so far, and with references of the two where it is used.
    lamp.does(|w, p| remove_sheet(w, p, RIGHT, false)).unwrap();
    lamp.does(|w, p| remove_sheet(w, p, LEFT, false)).unwrap();
    lamp.add("Channel", "channel.kicad_sch").unwrap();
    let own = format!("/{}", lamp.json()["schematic"]["top_level_sheets"][1]["uuid"].as_str().unwrap());
    let first = lamp.references("channel.kicad_sch", &own);
    assert_eq!(first.len(), 4);
    lamp.does(|w, p| remove_sheet(w, p, &own, false)).unwrap();
    let before = lamp.project.file(&lamp.at("channel.kicad_sch")).unwrap().to_string();
    lamp.add("Channel", "channel.kicad_sch").unwrap();
    let now = lamp.project.file(&lamp.at("channel.kicad_sch")).unwrap().to_string();
    assert_eq!(now.lines().zip(before.lines()).filter(|(a, b)| a != b).take(4).collect::<Vec<_>>(), [], "they are all still free");
    // A copy of the file has the id of the other, and its references are all taken.
    let copy = lamp.at("copy.kicad_sch");
    lamp.project.open(&copy, File::read(Kind::Sheet, before).unwrap());
    lamp.add("Copy", "copy.kicad_sch").unwrap();
    assert_eq!(lamp.names(), ["1 night-light", "2 Channel", "3 Copy"]);
    let second = lamp.references("copy.kicad_sch", NEW);
    assert_eq!(second.len(), 4);
    assert!(second.iter().all(|r| !first.contains(r)), "{first:?} {second:?}");
    assert!(lamp.add("Again", "copy.kicad_sch").unwrap_err().contains("already"));
}

#[test]
fn a_new_sheet_gets_a_file_by_its_name() {
    let project = Path::new("/lamp/lamp.kicad_pro");
    let name = |title: &str, taken: &[&str]| {
        file_for(project, title, |p| taken.iter().any(|t| Path::new("/lamp").join(t) == p)).strip_prefix("/lamp").unwrap().to_str().unwrap().to_string()
    };
    assert_eq!(name("Power supply", &[]), "power-supply.kicad_sch");
    assert_eq!(name("Größe: 5 V", &[]), "größe--5-v.kicad_sch");
    assert_eq!(name("../?", &[]), "sheet.kicad_sch");
    assert_eq!(name("A", &["a.kicad_sch", "a-2.kicad_sch"]), "a-3.kicad_sch");
}

#[test]
fn a_page_gets_another_paper_and_another_title() {
    let mut lamp = lamp();
    let file = lamp.at("night-light.kicad_sch");
    let set = |lamp: &mut Lamp, paper: Option<Paper>, title: &[(&str, &str)]| {
        let page = Page { file: file.clone(), paper, title: title.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
        lamp.does(|w, _| set_pages(w, &[page]))
    };
    let text = |lamp: &Lamp| lamp.project.file(&file).unwrap().to_string();
    let before = text(&lamp);
    let paper = |name: &str, portrait, size| Some(Paper { name: name.into(), portrait, size });
    let said = page(lamp.project.file(&file).unwrap());
    assert_eq!((said.paper.name.as_str(), said.title[0].1.as_str(), said.title[3].0.as_str()), ("A5", "Night light", "1"));
    // The same again is no change.
    set(&mut lamp, Some(said.paper), &[("rev", "1"), ("9", "")]).unwrap();
    assert_eq!(text(&lamp), before);
    set(&mut lamp, paper("A3", true, None), &[("9", "nine"), ("company", "\"Us\""), ("date", ""), ("2", "two")]).unwrap();
    let head = "\t(paper \"A3\" portrait)\n\t(title_block\n\t\t(title \"Night light\")\n\t\t(rev \"1\")\n\t\t(company \"\\\"Us\\\"\")\n\t\t(comment 1 \"A made-up board for testing BoardView\")\n\t\t(comment 2 \"two\")\n\t\t(comment 9 \"nine\")\n\t)\n\t(lib_symbols";
    assert!(text(&lamp).contains(head), "{}", &text(&lamp)[..600]);
    set(&mut lamp, paper("User", false, Some([300.5, 200.0])), &["title", "rev", "company", "1", "2", "9"].map(|f| (f, ""))).unwrap();
    assert!(text(&lamp).contains("\t(paper \"User\" 300.5 200)\n\t(lib_symbols"));
    set(&mut lamp, None, &[("title", "New")]).unwrap();
    assert!(text(&lamp).contains("200)\n\t(title_block\n\t\t(title \"New\")\n\t)\n\t(lib_symbols"));
    for (wrong, title) in [
        (paper("A7", false, None), "title"),
        (paper("User", false, Some([5.0, 200.0])), "title"),
        (paper("User", false, None), "title"),
        (None, "10"),
        (None, "0"),
        (None, "author"),
    ] {
        assert!(set(&mut lamp, wrong, &[(title, "x")]).is_err());
    }
}
