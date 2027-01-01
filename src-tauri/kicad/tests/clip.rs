//! Copying and pasting. That KiCad reads what comes of it is for the referee to say.

use kicad::{Act, File, Kind, Project, Refused, Step, Target, act, copy, fields, parse, prepare, unit_to_place};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const ROOT: &str = "/fb80fc04-e46a-5fbe-8f23-4fa9a43c55b2";
const LEFT: &str = "/fb80fc04-e46a-5fbe-8f23-4fa9a43c55b2/157eae97-6700-5aee-8350-6f09a0f21413";
const RIGHT: &str = "/fb80fc04-e46a-5fbe-8f23-4fa9a43c55b2/a403b165-bedd-548f-a884-57f899ba079e";

/// The example with its board and both sheets.
fn lamp() -> (Project, PathBuf, PathBuf, PathBuf) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/night-light").canonicalize().unwrap();
    let mut project = Project::default();
    let [board, top, channel] = ["night-light.kicad_pcb", "night-light.kicad_sch", "channel.kicad_sch"].map(|name| {
        let path = dir.join(name);
        let kind = Kind::of(path.extension().unwrap().to_str().unwrap()).unwrap();
        project.open(&path, File::read(kind, std::fs::read_to_string(&path).unwrap()).unwrap());
        path
    });
    (project, board, top, channel)
}

/// An empty project with a file of each kind, as KiCad begins them.
fn empty(head: &str) -> (Project, PathBuf) {
    let (kind, name) = if head.starts_with("kicad_pcb") { (Kind::Board, "/other/new.kicad_pcb") } else { (Kind::Sheet, "/other/new.kicad_sch") };
    let mut project = Project::default();
    project.open(Path::new(name), File::read(kind, format!("({head}\n)\n")).unwrap());
    (project, name.into())
}
const SHEET: &str = "kicad_sch\n\t(version 20260306)\n\t(uuid \"00000000-0000-4000-8000-00000000000a\")\n\t(lib_symbols)";
const BOARD: &str = "kicad_pcb\n\t(version 20260206)\n\t(layers\n\t\t(0 \"F.Cu\" signal)\n\t\t(2 \"B.Cu\" signal)\n\t)";

fn counting() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("00000000-0000-4000-9000-{n:012}")
    }
}

fn pieces<'p>(project: &'p Project, path: &Path, kind: &str) -> Vec<&'p str> {
    project.file(path).unwrap().pieces().iter().map(|p| &**p).filter(|p| parse(p).is_ok_and(|l| l.name() == kind)).collect()
}
fn field(piece: &str, name: &str) -> String {
    fields(piece).into_iter().find(|(n, _)| n == name).unwrap().1
}
fn id(piece: &str) -> String {
    parse(piece).unwrap().get("uuid").unwrap().atom(1).unwrap().value().into_owned()
}
fn all_ids(project: &Project, path: &Path, but: &[&str]) -> Vec<String> {
    let all = project.file(path).unwrap().pieces().iter().filter_map(|p| parse(p).ok());
    all.filter(|l| l.get("uuid").is_some() && !but.contains(&l.name())).map(|l| l.get("uuid").unwrap().atom(1).unwrap().value().into_owned()).collect()
}
/// The references on the sheets of a project, with where they are.
fn references(project: &Project, path: &Path) -> Vec<(String, String)> {
    let mut all = Vec::new();
    for piece in pieces(project, path, "symbol") {
        for path in parse(piece).unwrap().get("instances").unwrap().lists().flat_map(|p| p.all("path")) {
            all.push((path.atom(1).unwrap().value().into_owned(), path.get("reference").unwrap().atom(1).unwrap().value().into_owned()));
        }
    }
    all.sort();
    all
}

fn paste(project: &mut Project, to: &Target, text: &str, times: usize, steps: &[Step]) -> Result<(), Refused> {
    let all = prepare(project, text, to, times, &mut counting())?;
    let acts: Vec<Act> = all.into_iter().map(|text| Act::Paste { text, steps: steps.to_vec() }).collect();
    project.change("Paste", |w| act(w, to.file, &acts)).map(drop)
}

#[test]
fn a_part_gets_the_next_free_reference_wherever_its_sheet_is_used() {
    let (mut project, _, top, channel) = lamp();
    let resistor = pieces(&project, &channel, "symbol").into_iter().find(|p| field(p, "Value") == "330").map(id).unwrap();
    let text = copy(&project, &channel, &[resistor], RIGHT).unwrap();
    // As KiCad has it: the library's symbol, and then the part with the reference that it has on that sheet.
    assert!(text.starts_with("(lib_symbols\n\t(symbol \"lamp:R\"\n"), "{text}");
    assert!(text.contains("(property \"Reference\" \"R2\"") && text.contains(RIGHT), "{text}");
    let before = project.file(&channel).unwrap().to_string();
    let sheets = [RIGHT.to_string(), LEFT.to_string()];
    paste(&mut project, &Target { file: &channel, project: "night-light", sheets: &sheets, keep: false }, &text, 2, &[Step::Move([0.0, 12.7])]).unwrap();
    let new: Vec<_> = references(&project, &channel).into_iter().filter(|(_, r)| r.starts_with('R')).collect();
    assert_eq!(new, [(LEFT, "R1"), (LEFT, "R4"), (LEFT, "R6"), (RIGHT, "R2"), (RIGHT, "R3"), (RIGHT, "R5")].map(|(a, b)| (a.to_string(), b.to_string())));
    // The library's symbol was there, and isn't put there again.
    assert_eq!(project.file(&channel).unwrap().to_string().matches("(symbol \"lamp:R\"").count(), 1);
    project.undo().unwrap();
    assert_eq!(project.file(&channel).unwrap().to_string(), before);
    // With the references as they are.
    paste(&mut project, &Target { file: &top, project: "night-light", sheets: &[ROOT.into()], keep: true }, &text, 1, &[]).unwrap();
    assert!(references(&project, &top).contains(&(ROOT.into(), "R2".into())));
}

#[test]
fn a_reference_on_a_sheet_that_is_no_longer_used_is_free() {
    let (mut project, _, top, channel) = lamp();
    let resistor = pieces(&project, &channel, "symbol").into_iter().find(|p| field(p, "Value") == "330").map(id).unwrap();
    let text = copy(&project, &channel, &[resistor], LEFT).unwrap();
    let sheets = [LEFT, RIGHT].map(|s| s.rsplit('/').next().unwrap().to_string()).to_vec();
    project.change("Delete", |w| act(w, &top, &[Act::Remove { ids: sheets }])).unwrap();
    paste(&mut project, &Target { file: &top, project: "night-light", sheets: &[ROOT.into()], keep: false }, &text, 1, &[]).unwrap();
    assert!(references(&project, &top).contains(&(ROOT.into(), "R1".into())));
}

#[test]
fn what_was_cut_comes_back_as_it_was() {
    let (mut project, board, top, channel) = lamp();
    for (path, sheets, but) in [(&top, vec![ROOT.to_string()], &["sheet"][..]), (&channel, vec![LEFT.to_string(), RIGHT.to_string()], &[]), (&board, vec![], &[])] {
        let ids = all_ids(&project, path, but);
        let text = copy(&project, path, &ids, sheets.first().map_or("", |s| s)).unwrap();
        // Without the symbols of the libraries: the sheet has some that nothing on it is of, and they go.
        let all = |p: &Project| p.file(path).unwrap().pieces().iter().filter(|p| !p.contains("(lib_symbols")).map(|p| p.to_string()).collect::<String>();
        let before = all(&project);
        project.change("Cut", |w| act(w, path, &[Act::Remove { ids: ids.clone() }])).unwrap();
        let to = Target { file: path, project: "night-light", sheets: &sheets, keep: false };
        let mut old = ids.iter();
        let mut given = HashSet::new();
        // Only the ids are others.
        paste(&mut project, &to, &text, 1, &[]).unwrap();
        let after = all(&project);
        let flat = |t: &str| {
            let mut words: Vec<String> = t.split_whitespace().filter(|w| !w.contains('-') || !w.starts_with('"')).map(|w| w.to_string()).collect();
            words.sort();
            words
        };
        let other = flat(&after).into_iter().zip(flat(&before)).find(|(a, b)| a != b);
        assert_eq!((other, after.len()), (None, before.len()), "{}", path.display());
        assert!(all_ids(&project, path, but).into_iter().all(|id| given.insert(id.clone()) && !old.any(|o| *o == id)));
        while project.undo().is_some() {}
    }
}

#[test]
fn the_units_of_a_part_stay_together() {
    let (mut project, _, top, _) = lamp();
    let units: Vec<String> = pieces(&project, &top, "symbol").into_iter().filter(|p| field(p, "Reference") == "U1").map(id).collect();
    assert_eq!(units.len(), 3);
    let text = copy(&project, &top, &units, ROOT).unwrap();
    // Twice the same unit is another part.
    let doubled = text.clone() + &text[text.find("\n(symbol").unwrap()..];
    paste(&mut project, &Target { file: &top, project: "night-light", sheets: &[ROOT.into()], keep: false }, &doubled, 1, &[]).unwrap();
    let count = |r: &str| references(&project, &top).iter().filter(|(_, own)| own == r).count();
    assert_eq!([count("U1"), count("U2"), count("U3"), count("U4")], [3, 3, 3, 0]);
}

#[test]
fn units_that_were_cut_go_back_to_the_others_of_their_part() {
    let (mut project, _, top, _) = lamp();
    let units: Vec<String> = pieces(&project, &top, "symbol").into_iter().filter(|p| field(p, "Reference") == "U1").map(id).collect();
    let count = |project: &Project, r: &str| references(project, &top).iter().filter(|(_, own)| own == r).count();
    let to = Target { file: &top, project: "night-light", sheets: &[ROOT.into()], keep: false };
    let (one, two) = (copy(&project, &top, &units[..1], ROOT).unwrap(), copy(&project, &top, &units[..2], ROOT).unwrap());
    project.change("Cut", |w| act(w, &top, &[Act::Remove { ids: units[..1].to_vec() }])).unwrap();
    // The second of these two is still there, so both are of another part.
    paste(&mut project, &to, &two, 1, &[]).unwrap();
    assert_eq!([count(&project, "U1"), count(&project, "U2")], [2, 2]);
    project.undo();
    // One of another project is another part too, whatever it is called.
    paste(&mut project, &to, &one.replace(ROOT, "/00000000-0000-4000-8000-00000000000a"), 1, &[]).unwrap();
    assert_eq!([count(&project, "U1"), count(&project, "U2")], [2, 1]);
    project.undo();
    paste(&mut project, &to, &one, 2, &[]).unwrap();
    assert_eq!([count(&project, "U1"), count(&project, "U2")], [3, 1]);
}

#[test]
fn a_footprint_by_itself_is_one_and_only_the_first_is_for_the_symbol() {
    let (mut project, board, ..) = lamp();
    let r1 = pieces(&project, &board, "footprint").into_iter().find(|p| field(p, "Reference") == "R1").map(id).unwrap();
    let text = copy(&project, &board, &[r1], "").unwrap();
    assert!(text.starts_with("(footprint \"lamp:R_1206\"\n\t(layer"), "{text}");
    let to = Target { file: &board, project: "night-light", sheets: &[], keep: false };
    paste(&mut project, &to, &text, 1, &[Step::Move([10.0, 0.0]), Step::Turn { about: [0.0, 0.0], by: 90.0 }]).unwrap();
    let all = pieces(&project, &board, "footprint");
    let new = all.iter().find(|p| field(p, "Reference") == "R3").unwrap();
    let list = parse(new).unwrap();
    assert!(list.get("path").is_none() && list.get("sheetfile").is_none());
    // The pads are on the same nets.
    assert!(new.contains("(net \"/VIN\")"));
    // None of its ids is that of another thing.
    let whole = project.file(&board).unwrap().to_string();
    let ids: Vec<&str> = whole.split("(uuid \"").skip(1).map(|t| t.split('"').next().unwrap()).collect();
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
}

#[test]
fn another_project_gets_the_symbols_and_the_nets_too() {
    let (lamp, board, top, channel) = lamp();
    let text = copy(&lamp, &channel, &all_ids(&lamp, &channel, &[]), LEFT).unwrap();
    let (mut other, sheet) = empty(SHEET);
    let sheets = ["/00000000-0000-4000-8000-00000000000a".to_string()];
    let to = Target { file: &sheet, project: "new", sheets: &sheets, keep: false };
    paste(&mut other, &to, &text, 1, &[]).unwrap();
    let whole = other.file(&sheet).unwrap().to_string();
    assert!(!whole.contains("night-light") && whole.contains("(project \"new\""), "{whole}");
    assert_eq!(references(&other, &sheet).iter().map(|(_, r)| r.as_str()).filter(|r| !r.starts_with('#')).collect::<Vec<_>>(), ["D1", "Q1", "R1"]);
    assert_eq!(pieces(&other, &sheet, "wire").len(), pieces(&lamp, &channel, "wire").len());
    for name in ["lamp:R", "lamp:LED"] {
        assert!(whole.contains(&format!("(symbol \"{name}\"")), "{name}");
    }
    // A sheet needs its file.
    let sheets_on = copy(&lamp, &top, &[LEFT.rsplit('/').next().unwrap().into()], ROOT).unwrap();
    let why = prepare(&other, &sheets_on, &to, 1, &mut counting()).unwrap_err().to_string();
    assert!(why.contains("channel.kicad_sch, and this project has no such file"), "{why}");
    let text = copy(&lamp, &board, &all_ids(&lamp, &board, &[]), "").unwrap();
    let (mut other, new) = empty(BOARD);
    paste(&mut other, &Target { file: &new, project: "new", sheets: &[], keep: false }, &text, 1, &[]).unwrap();
    assert_eq!(pieces(&other, &new, "footprint").len(), pieces(&lamp, &board, "footprint").len());
    assert!(pieces(&other, &new, "footprint").iter().all(|p| parse(p).unwrap().get("path").is_none()));
}

#[test]
fn a_symbol_that_is_another_than_that_of_the_sheet_gets_its_own_name() {
    let (lamp, _, _, channel) = lamp();
    let resistor = pieces(&lamp, &channel, "symbol").into_iter().find(|p| field(p, "Value") == "330").map(id).unwrap();
    let text = copy(&lamp, &channel, &[resistor], LEFT).unwrap();
    let (mut other, sheet) = empty(&SHEET.replace("(lib_symbols)", "(lib_symbols\n\t\t(symbol \"lamp:R\"\n\t\t\t(power)\n\t\t)\n\t)"));
    let sheets = ["/00000000-0000-4000-8000-00000000000a".to_string()];
    let to = Target { file: &sheet, project: "new", sheets: &sheets, keep: false };
    paste(&mut other, &to, &text, 1, &[]).unwrap();
    // The next one finds it.
    paste(&mut other, &to, &text, 1, &[]).unwrap();
    let whole = other.file(&sheet).unwrap().to_string();
    assert_eq!(whole.matches("\n\t\t(symbol \"R_1\"").count(), 1, "{whole}");
    assert!(whole.contains("(symbol \"R_1_1_1\"") && !whole.contains("R_2"), "{whole}");
    assert_eq!(whole.matches("(lib_name \"R_1\")\n\t\t(lib_id \"lamp:R\")").count(), 2, "{whole}");
}

#[test]
fn a_sheet_that_is_pasted_gives_what_is_on_it_new_references() {
    let (mut project, _, top, channel) = lamp();
    let text = copy(&project, &top, &[LEFT.rsplit('/').next().unwrap().into()], ROOT).unwrap();
    let before = [&top, &channel].map(|p| project.file(p).unwrap().to_string());
    paste(&mut project, &Target { file: &top, project: "night-light", sheets: &[ROOT.into()], keep: false }, &text, 1, &[Step::Move([0.0, 76.2])]).unwrap();
    let new = pieces(&project, &top, "sheet").into_iter().find(|p| !before[0].contains(&id(p))).unwrap();
    assert!(new.contains("(page \"4\")"), "{new}");
    let path = format!("{ROOT}/{}", id(new));
    let there: Vec<_> = references(&project, &channel).into_iter().filter(|(p, _)| *p == path).map(|(_, r)| r).collect();
    assert_eq!(there.iter().filter(|r| !r.starts_with('#')).collect::<Vec<_>>(), ["D3", "Q3", "R3"]);
    // One thing to undo, in both files.
    project.undo().unwrap();
    assert_eq!([&top, &channel].map(|p| project.file(p).unwrap().to_string()), before);
    // It can't be put on itself.
    let why = prepare(&project, &text, &Target { file: &channel, project: "night-light", sheets: &[LEFT.into()], keep: false }, 1, &mut counting()).unwrap_err().to_string();
    assert!(why.contains("can't be on itself"), "{why}");
}

#[test]
fn what_isnt_kicads_or_is_for_the_other_kind_is_refused() {
    let (project, board, top, _) = lamp();
    let sheets = [ROOT.to_string()];
    let on = |file, text: &str| prepare(&project, text, &Target { file, project: "night-light", sheets: &sheets, keep: false }, 1, &mut counting()).unwrap_err().to_string();
    for text in ["", "some words", "(a list)", "(wire", "(lib_symbols)", "{\"a\": 1}"] {
        assert!(on(&top, text).contains("nothing on the clipboard"), "{text}: {}", on(&top, text));
    }
    let wire = copy(&project, &top, &all_ids(&project, &top, &["symbol", "sheet"]), ROOT).unwrap();
    assert!(on(&board, &wire).contains("from a schematic"));
    assert!(on(&top, "(footprint \"a\" (uuid \"b\"))").contains("from a board"));
    assert!(on(&board, "(kicad_pcb (version 20240101) (gr_line (uuid \"b\")))").contains("another version"));
}

/// Without one of the three units of U1, which is on the first sheet.
fn without_a_unit(unit: &str) -> (Project, PathBuf, String) {
    let (mut project, _, top, _) = lamp();
    let gone = pieces(&project, &top, "symbol").into_iter().find(|p| p.contains("lamp:BUF2") && p.contains(&format!("\n\t\t(unit {unit})"))).unwrap().to_string();
    project.change("Delete", |w| act(w, &top, &[Act::Remove { ids: vec![id(&gone)] }])).unwrap();
    (project, top, gone)
}

#[test]
fn another_unit_of_a_part_belongs_to_it() {
    for unit in [1, 2, 3] {
        let (mut project, top, gone) = without_a_unit(&unit.to_string());
        let sheets = [ROOT.to_string()];
        let to = Target { file: &top, project: "night-light", sheets: &sheets, keep: false };
        let text = unit_to_place(&project, &to, "U1", unit).unwrap();
        // It is where a new part is, and knows what it belongs to.
        assert!(text.starts_with("(lib_symbols\n\t(symbol \"lamp:BUF2\"\n") && text.contains("\n\t(at 0 0 0)\n"), "{text}");
        let list = parse(&gone).unwrap();
        let at = [1, 2].map(|n| list.get("at").unwrap().atom(n).unwrap().text.parse().unwrap());
        let angle = list.get("at").unwrap().atom(3).unwrap().text.parse().unwrap();
        paste(&mut project, &to, &text, 1, &[Step::Turn { about: [0.0; 2], by: angle }, Step::Move(at)]).unwrap();
        let back = pieces(&project, &top, "symbol").into_iter().find(|p| id(p).starts_with("00000000-")).unwrap();
        let same = |piece: &str| {
            let list = parse(piece).unwrap();
            let said = |name: &str| list.get(name).map(|l| piece[l.at.clone()].to_string());
            (["lib_id", "at", "unit", "in_bom", "on_board", "dnp", "instances"].map(said), fields(piece))
        };
        assert_eq!(same(back), same(&gone), "unit {unit}");
        // There is only one of each.
        assert_eq!(unit_to_place(&project, &to, "U1", unit), Err(Refused::Missing("That unit of U1 is placed already.".into())));
    }
    let (project, top, _) = without_a_unit("3");
    let to = Target { file: &top, project: "night-light", sheets: &[ROOT.into()], keep: false };
    assert_eq!(unit_to_place(&project, &to, "U1", 4), Err(Refused::Missing("U1 has no such unit.".into())));
    assert_eq!(unit_to_place(&project, &to, "U9", 1), Err(Refused::Missing("There is no U9 any more.".into())));
}

#[test]
fn another_unit_on_a_sheet_that_is_used_twice_belongs_to_the_part_of_each_use() {
    let (mut project, _, top, channel) = lamp();
    // A part with its first unit on the sheet, which is two parts.
    let first = pieces(&project, &top, "symbol").into_iter().find(|p| p.contains("lamp:BUF2")).map(id).unwrap();
    let text = copy(&project, &top, &[first], ROOT).unwrap();
    let sheets = [RIGHT.to_string(), LEFT.to_string()];
    let to = Target { file: &channel, project: "night-light", sheets: &sheets, keep: false };
    paste(&mut project, &to, &text, 1, &[]).unwrap();
    let all = |project: &Project| references(project, &channel).into_iter().filter(|(_, r)| r.starts_with('U')).map(|(p, r)| (p == RIGHT, r)).collect::<Vec<_>>();
    let before = all(&project);
    assert_eq!(before.iter().map(|(_, r)| &**r).collect::<HashSet<_>>(), HashSet::from(["U2", "U3"]));
    // Whichever of them is asked for, the other one gets its own as well.
    let (right, left) = (before.iter().find(|b| b.0).unwrap().1.clone(), before.iter().find(|b| !b.0).unwrap().1.clone());
    let text = unit_to_place(&project, &to, &right, 2).unwrap();
    paste(&mut project, &to, &text, 1, &[]).unwrap();
    assert_eq!(all(&project), [(false, left.clone()), (false, left.clone()), (true, right.clone()), (true, right)]);
    let turned = [LEFT.to_string(), RIGHT.to_string()];
    let to = Target { file: &channel, project: "night-light", sheets: &turned, keep: false };
    let text = unit_to_place(&project, &to, &left, 3).unwrap();
    paste(&mut project, &to, &text, 1, &[]).unwrap();
    assert_eq!(all(&project).iter().filter(|(_, r)| *r == left).count(), 3);
}
