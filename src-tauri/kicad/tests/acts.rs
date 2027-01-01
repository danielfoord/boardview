//! Moving, turning, flipping, adding and removing. That it is done as KiCad does it is for the referee to say.

use kicad::{Act, File, Kind, Project, Refused, Step, act, out_of_date, parse};
use std::path::{Path, PathBuf};

fn read(name: &str) -> (Project, PathBuf) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name);
    let kind = Kind::of(path.extension().unwrap().to_str().unwrap()).unwrap();
    let mut project = Project::default();
    project.open(&path, File::read(kind, std::fs::read_to_string(&path).unwrap()).unwrap());
    (project, path)
}

/// A file with a few pieces of our own.
fn made(name: &str, pieces: &str) -> (Project, PathBuf) {
    let path = PathBuf::from(format!("/made/{name}"));
    let (kind, head) = if name.ends_with("pcb") { (Kind::Board, "kicad_pcb\n\t(version 20260206)") } else { (Kind::Sheet, "kicad_sch\n\t(version 20260306)") };
    let mut project = Project::default();
    project.open(&path, File::read(kind, format!("({head}{pieces}\n)\n")).unwrap());
    (project, path)
}

fn ids(project: &Project, path: &Path, kinds: &[&str]) -> Vec<String> {
    let all = project.file(path).unwrap().pieces().iter().filter_map(|p| {
        let list = parse(p).ok()?;
        kinds.contains(&list.name()).then(|| list.get("uuid").unwrap().atom(1).unwrap().value().into_owned())
    });
    all.collect()
}

fn go(project: &mut Project, path: &Path, acts: &[Act]) -> Result<usize, Refused> {
    project.change("Act", |w| act(w, path, acts)).map(|edits| edits.len())
}

fn place(ids: &[String], steps: &[Step]) -> Vec<Act> {
    vec![Act::Place { ids: ids.to_vec(), steps: steps.to_vec() }]
}

fn text(project: &Project, path: &Path) -> String {
    project.file(path).unwrap().to_string()
}

const ON_BOARD: [&str; 11] = ["footprint", "segment", "arc", "via", "zone", "gr_line", "gr_arc", "gr_circle", "gr_rect", "gr_text", "gr_poly"];
const ON_SHEET: [&str; 9] = ["symbol", "wire", "junction", "no_connect", "label", "global_label", "hierarchical_label", "sheet", "text"];

#[test]
fn what_is_moved_or_turned_and_back_is_as_it_was() {
    let about = [100.0, 70.0];
    for (name, kinds) in [("night-light/night-light.kicad_pcb", &ON_BOARD[..]), ("night-light/channel.kicad_sch", &ON_SHEET[..])] {
        let (mut project, path) = read(name);
        let (before, ids) = (text(&project, &path), ids(&project, &path, kinds));
        assert!(ids.len() > 10, "{name} has only {}", ids.len());
        for steps in [[Step::Move([1.27, -25.4]), Step::Move([-1.27, 25.4])], [Step::Turn { about, by: 180.0 }, Step::Turn { about, by: -180.0 }]] {
            // Once as one change, and once as two.
            go(&mut project, &path, &place(&ids, &steps)).unwrap();
            go(&mut project, &path, &place(&ids, &steps[..1])).unwrap();
            assert_ne!(text(&project, &path), before);
            go(&mut project, &path, &place(&ids, &steps[1..])).unwrap();
            let same = |t: &str| t.split_whitespace().filter(|w| !w.starts_with("(justify")).collect::<Vec<_>>().join(" ");
            if name.ends_with("pcb") {
                assert_eq!(same(&text(&project, &path)), same(&before), "{name} {steps:?}");
            }
        }
        while project.undo().is_some() {}
        assert!(text(&project, &path) == before, "undoing doesn't bring {name} back");
    }
}

#[test]
fn a_symbol_can_be_in_eight_ways_and_comes_back_to_the_first() {
    let symbol = "\n\t(symbol (lib_id \"R\") (at 10.16 20.32 0) (uuid \"s\") (property \"Value\" \"1k\" (at 12.7 20.32 0) (effects (justify left))))";
    let (mut project, path) = made("a.kicad_sch", symbol);
    let about = [10.16, 20.32];
    let form = |project: &Project| {
        let text = text(project, &path);
        let at = text.find("(at ").unwrap();
        let mirror = text.find("(mirror ").map_or("", |m| &text[m..m + 10]);
        format!("{} {mirror}", text[at..].split(')').next().unwrap())
    };
    let mut seen = vec![form(&project)];
    let begin = text(&project, &path);
    for n in 1..8 {
        let step = if n == 4 { Step::Mirror { about, down: false } } else { Step::Turn { about, by: 90.0 } };
        go(&mut project, &path, &place(&["s".into()], &[step])).unwrap();
        seen.push(form(&project));
    }
    assert_eq!(seen[1..4], ["(at 10.16 20.32 90 ", "(at 10.16 20.32 180 ", "(at 10.16 20.32 270 "]);
    assert!(seen[4..].iter().all(|f| f.contains("(mirror ")), "{seen:?}");
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 8);
    go(&mut project, &path, &place(&["s".into()], &[Step::Mirror { about, down: false }])).unwrap();
    assert_eq!(form(&project), "(at 10.16 20.32 0 ");
    // Its text has come back too.
    let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>().join(" ").replace(" )", ")");
    assert_eq!(words(&text(&project, &path)), words(&begin));
}

#[test]
fn the_texts_of_a_turned_resistor_go_to_the_side_without_pins() {
    let library = r#"(lib_symbols (symbol "Device:R"
        (symbol "R_0_1" (rectangle (start -1.016 -2.54) (end 1.016 2.54)))
        (symbol "R_1_1"
            (pin passive line (at 0 3.81 270) (length 1.27) (name "") (number "1"))
            (pin passive line (at 0 -3.81 90) (length 1.27) (name "") (number "2")))))"#;
    let resistor = r#"(symbol (lib_id "Device:R") (at 100 100 0) (unit 1) (fields_autoplaced yes) (uuid "r")
        (property "Reference" "R1" (at 102.54 98.73 0) (effects (font (size 1.27 1.27)) (justify left)))
        (property "Value" "1k" (at 102.54 101.27 0) (effects (font (size 1.27 1.27)) (justify left)))
        (property "Footprint" "" (at 100 100 0) (hide yes) (effects (font (size 1.27 1.27)))))"#;
    let (mut project, path) = made("a.kicad_sch", &format!("\n\t{library}\n\t{resistor}"));
    let places = |project: &Project| -> String {
        let file = project.file(&path).unwrap();
        let piece = file.pieces().iter().find(|p| p.contains("\"Reference\" \"R1\"")).unwrap();
        let list = parse(piece).unwrap();
        let of = |p: &kicad::List| {
            let at = p.get("at").unwrap();
            let justify = p.get("effects").unwrap().get("justify").map_or("", |j| j.atom(1).unwrap().text);
            format!("{} {} {} {justify}", at.atom(1).unwrap().text, at.atom(2).unwrap().text, at.atom(3).unwrap().text)
        };
        list.all("property").take(2).map(of).collect::<Vec<_>>().join(", ")
    };
    // To the right of it, and then above, always the right way up. These are the places that KiCad gives them.
    let begin = "102.54 98.73 0 left, 102.54 101.27 0 left";
    let all = ["100 93.65 90 , 100 96.19 90 ", "102.54 98.73 0 right, 102.54 101.27 0 right", "100 93.65 90 , 100 96.19 90 ", begin];
    assert_eq!(places(&project), begin);
    for wanted in all {
        go(&mut project, &path, &place(&["r".into()], &[Step::Turn { about: [100.0, 100.0], by: 90.0 }])).unwrap();
        assert_eq!(places(&project), wanted);
    }
    // Somebody has put them in place by hand: they turn with it.
    let by_hand = resistor.replace("(fields_autoplaced yes) ", "");
    let (mut project, path) = made("a.kicad_sch", &format!("\n\t{library}\n\t{by_hand}"));
    go(&mut project, &path, &place(&["r".into()], &[Step::Turn { about: [100.0, 100.0], by: 90.0 }])).unwrap();
    assert!(text(&project, &path).contains("(at 98.73 97.46 0)"), "{}", text(&project, &path));
}

#[test]
fn only_what_is_free_moves() {
    let pieces = "\n\t(segment (start 1 1) (end 2 2) (width 0.2) (locked yes) (layer \"F.Cu\") (uuid \"a\"))\n\t(segment (start 1 1) (end 2 2) (width 0.2) (layer \"F.Cu\") (uuid \"b\"))\n\t(segment (start 3 3) (end 2 2) (width 0.2) (layer \"F.Cu\") (uuid \"c\"))\n\t(group \"\" (uuid \"g\") (locked yes) (members \"b\"))";
    let (mut project, path) = made("a.kicad_pcb", pieces);
    let before = text(&project, &path);
    let step = [Step::Move([1.0, 0.0])];
    for (ids, why) in [
        (vec!["a"], "It is locked."),
        (vec!["b"], "It is locked."),
        (vec!["a", "b", "c"], "2 of them are locked."),
        (vec!["x"], "Something that was to be changed is no longer there."),
    ] {
        let ids: Vec<String> = ids.into_iter().map(Into::into).collect();
        assert_eq!(go(&mut project, &path, &place(&ids, &step)).unwrap_err().to_string(), why);
        assert!(go(&mut project, &path, &[Act::Remove { ids }]).is_err());
        assert_eq!(text(&project, &path), before);
    }
    go(&mut project, &path, &place(&["c".into()], &step)).unwrap();
    assert!(text(&project, &path).contains("(start 4 3)"));
}

#[test]
fn what_is_removed_goes_out_of_its_groups_and_the_symbols_of_the_sheet() {
    let pieces = "\n\t(lib_symbols\n\t\t(symbol \"Device:R\")\n\t\t(symbol \"Device:C\")\n\t)\n\t(junction (at 1 1) (diameter 0) (color 0 0 0 0) (uuid \"j\"))\n\t(symbol (lib_id \"Device:R\") (at 1 1 0) (uuid \"r\"))\n\t(symbol (lib_id \"Device:C\") (at 1 1 0) (uuid \"c\"))\n\t(group \"\" (uuid \"in\") (members \"r\"))\n\t(group \"\" (uuid \"out\") (members \"in\" \"c\"))";
    let (mut project, path) = made("a.kicad_sch", pieces);
    let before = text(&project, &path);
    go(&mut project, &path, &[Act::Remove { ids: vec!["r".into()] }]).unwrap();
    let now = text(&project, &path);
    for (what, there) in [("\"Device:R\"", false), ("(symbol \"Device:C\")", true), ("\"in\"", false), ("\"out\"", true), ("(members \"c\")", true), ("\"j\"", true)] {
        assert_eq!(now.contains(what), there, "{what} in {now}");
    }
    project.undo();
    assert_eq!(text(&project, &path), before);
}

#[test]
fn what_is_added_goes_where_kicad_has_it() {
    let pieces = "\n\t(lib_symbols)\n\t(junction (at 1 1) (diameter 0) (color 0 0 0 0) (uuid \"5\"))\n\t(wire (pts (xy 1 1) (xy 2 1)) (stroke (width 0) (type default)) (uuid \"5\"))\n\t(symbol (lib_id \"R\") (at 1 1 0) (uuid \"5\"))\n\t(sheet_instances (path \"/\" (page \"1\")))";
    let (mut project, path) = made("a.kicad_sch", pieces);
    let wire = |id: &str| format!("(wire (pts (xy 2 1) (xy 2 3)) (stroke (width 0) (type default)) (uuid \"{id}\"))");
    let new = vec![wire("7"), "(junction (at 2 1) (diameter 0) (color 0 0 0 0) (uuid \"1\"))".into(), wire("3"), "(no_connect (at 4 4) (uuid \"9\"))".into()];
    go(&mut project, &path, &[Act::Add { pieces: new }]).unwrap();
    let file = project.file(&path).unwrap();
    let order: Vec<_> = file.pieces().iter().filter_map(|p| Some((parse(p).ok()?.name().to_string(), parse(p).ok()?.get("uuid")?.atom(1)?.value().into_owned()))).collect();
    let order: Vec<_> = order.iter().map(|(n, i)| format!("{n} {i}")).collect();
    assert_eq!(order, ["junction 1", "junction 5", "no_connect 9", "wire 3", "wire 5", "wire 7", "symbol 5"]);
    assert!(text(&project, &path).contains("\n\t(wire\n\t\t(pts\n\t\t\t(xy 2 1) (xy 2 3)\n\t\t)\n\t\t(stroke\n"), "{}", text(&project, &path));
    for wrong in ["(wire (pts))", "(footprint (uuid \"1\"))", "no list", "(wire (uuid \"1\")"] {
        assert!(go(&mut project, &path, &[Act::Add { pieces: vec![wrong.into()] }]).is_err(), "{wrong}");
    }
    // The first thing on a sheet that has nothing.
    let (mut project, path) = made("b.kicad_sch", "\n\t(lib_symbols)\n\t(sheet_instances (path \"/\" (page \"1\")))");
    go(&mut project, &path, &[Act::Add { pieces: vec![wire("1")] }]).unwrap();
    let names: Vec<_> = project.file(&path).unwrap().pieces().iter().filter_map(|p| Some(parse(p).ok()?.name().to_string())).collect();
    assert_eq!(names, ["version", "lib_symbols", "wire", "sheet_instances"]);
}

#[test]
fn a_wire_gets_other_points() {
    let (mut project, path) = made("a.kicad_sch", "\n\t(wire\n\t\t(pts\n\t\t\t(xy 1 1) (xy 2 1)\n\t\t)\n\t\t(uuid \"w\")\n\t)");
    go(&mut project, &path, &[Act::Points { id: "w".into(), points: vec![[1.0, 1.0], [5.08, 1.0]] }]).unwrap();
    assert!(text(&project, &path).contains("\n\t\t(pts\n\t\t\t(xy 1 1) (xy 5.08 1)\n\t\t)\n"), "{}", text(&project, &path));
}

#[test]
fn a_line_gets_another_width_and_a_track_always_has_one() {
    let wide = |id: &str, width: f64| [Act::Width { ids: vec![id.into()], width }];
    let (mut project, path) = made(
        "a.kicad_pcb",
        "\n\t(segment\n\t\t(start 0 0)\n\t\t(end 1 0)\n\t\t(width 0.2)\n\t\t(layer \"F.Cu\")\n\t\t(uuid \"a\")\n\t)\n\t(via\n\t\t(at 0 0)\n\t\t(uuid \"b\")\n\t)",
    );
    let before = text(&project, &path);
    go(&mut project, &path, &wide("a", 0.25)).unwrap();
    assert_eq!(text(&project, &path), before.replace("0.2)", "0.25)"));
    assert_eq!(go(&mut project, &path, &wide("a", 0.25)), Ok(0));
    for (id, width, why) in [("a", 0.0, "It can't be that wide."), ("a", -1.0, "It can't be that wide."), ("a", f64::NAN, "It can't be that wide."), ("b", 1.0, "It has no width.")]
    {
        assert_eq!(go(&mut project, &path, &wide(id, width)).unwrap_err().to_string(), why);
    }
    // A wire without one is as wide as the project says.
    let (mut project, path) = read("night-light/channel.kicad_sch");
    let wires = ids(&project, &path, &["wire"]);
    go(&mut project, &path, &[Act::Width { ids: wires.clone(), width: 0.5 }]).unwrap();
    assert_eq!(text(&project, &path).matches("(width 0.5)").count(), wires.len());
    go(&mut project, &path, &[Act::Width { ids: wires, width: 0.0 }]).unwrap();
    assert_eq!(text(&project, &path), before_all(&path));
}
fn before_all(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn what_cant_be_done_yet_is_refused_and_nothing_changes() {
    let (mut project, path) = read("test-card/test-card.kicad_pcb");
    let before = text(&project, &path);
    let tables = ids(&project, &path, &["table"]);
    let about = [100.0, 100.0];
    let why = go(&mut project, &path, &place(&tables, &[Step::Mirror { about, down: false }])).unwrap_err().to_string();
    assert_eq!(why, "BoardView can't flip a table yet.");
    assert!(go(&mut project, &path, &place(&tables, &[Step::Turn { about, by: 45.0 }])).is_err());
    assert_eq!(text(&project, &path), before);
    go(&mut project, &path, &place(&tables, &[Step::Turn { about, by: 90.0 }])).unwrap();
}

#[test]
fn fills_are_out_of_date_once_copper_has_moved_and_no_longer_when_it_is_back() {
    let (mut project, path) = read("night-light/night-light.kicad_pcb");
    let then = project.file(&path).unwrap().clone();
    let stale = |project: &Project| out_of_date(&then, project.file(&path).unwrap());
    assert!(!stale(&project));
    let parts = ids(&project, &path, &["footprint"]);
    // A value is no copper.
    project.change("Value", |w| kicad::set_fields(w, &[kicad::Set { ids: parts[..1].into(), field: "Value".into(), value: "other".into() }], &mut String::new)).unwrap();
    assert!(!stale(&project));
    go(&mut project, &path, &place(&parts[..1], &[Step::Move([1.0, 0.0])])).unwrap();
    assert!(stale(&project));
    project.undo();
    assert!(!stale(&project));
    let track = ids(&project, &path, &["segment"]);
    go(&mut project, &path, &[Act::Remove { ids: track[..1].to_vec() }]).unwrap();
    assert!(stale(&project));
    // Nothing is filled when the zones are gone.
    let zones = ids(&project, &path, &["zone"]);
    go(&mut project, &path, &[Act::Remove { ids: zones }]).unwrap();
    assert!(!stale(&project));
}
