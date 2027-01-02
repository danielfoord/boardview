//! Another name for a net. Whatever it changes, the same pins are connected after it.

mod drawing;
use drawing::{At, Draw, path, pins, project};
use kicad::{File, Kind, Project, Refused, Renamed, Says, rename_net};
use std::collections::BTreeMap;
use std::path::Path;

const LEFT: &str = "/00000000-0000-4000-8000-000000000000/aaaaaaaa-0000-4000-8000-000000000000";
const RIGHT: &str = "/00000000-0000-4000-8000-000000000000/bbbbbbbb-0000-4000-8000-000000000000";
const A: &str = "aaaaaaaa-0000-4000-8000-000000000000";
const B: &str = "bbbbbbbb-0000-4000-8000-000000000000";
const O: At = [0., 0.];

fn at(settings: &Path, all: &mut Project, net: &str, text: Option<&str>, to: &str) -> Result<Renamed, String> {
    let mut done = None;
    all.change("Rename", |work| rename_net(work, settings, net, text, to).map(|r| done = Some(r))).map_err(|e: Refused| e.to_string())?;
    Ok(done.unwrap())
}
fn rename(all: &mut Project, net: &str, to: &str) -> Result<Renamed, String> {
    at(&path("lamp.kicad_pro"), all, net, None, to)
}
fn why(all: &mut Project, net: &str, to: &str) -> String {
    let was: Vec<String> = all.files().map(|(_, f)| f.to_string()).collect();
    let why = rename(all, net, to).unwrap_err();
    assert_eq!(all.files().map(|(_, f)| f.to_string()).collect::<Vec<_>>(), was, "nothing is left of it");
    why
}
fn one(sheet: Draw) -> Project {
    project("{}", &[("lamp.kicad_sch", sheet)])
}
fn names(all: &Project) -> Vec<String> {
    pins(all).into_keys().collect()
}
/// Left and Right, each with its own file, and both on one wire.
fn lamp() -> Project {
    let inside = |place, pin| Draw::used(&[place]).pin(pin, O).above("EN", O).label("EN", [0., 9.]);
    let top =
        Draw::first().sheet(A, "Left", "left.kicad_sch", O, &["EN", "IN"]).sheet(B, "Right", "right.kicad_sch", [50., 0.], &["EN"]).wire(O, [50., 0.]).label("EN", O).pin("P3", O);
    project("{}", &[("lamp.kicad_sch", top), ("left.kicad_sch", inside(LEFT, "P1")), ("right.kicad_sch", inside(RIGHT, "P2"))])
}

#[test]
fn a_net_gets_another_name_on_three_sheets_at_once() {
    let mut all = lamp();
    assert_eq!(pins(&all), BTreeMap::from([("/EN".into(), "P1 P2 P3".into())]));
    let done = rename(&mut all, "/EN", "ENABLE").unwrap();
    assert_eq!(pins(&all), BTreeMap::from([("/ENABLE".into(), "P1 P2 P3".into())]));
    assert_eq!((&*done.was, &*done.now, done.stay.len()), ("/EN", "/ENABLE", 0));
    let mut said: Vec<_> = done.changes.iter().map(|c| (c.sheet.as_str(), c.kind)).collect();
    said.sort();
    assert_eq!(
        said,
        [("/", Says::SheetPin), ("/", Says::SheetPin), ("/", Says::Label), ("/Left/", Says::Above), ("/Left/", Says::Label), ("/Right/", Says::Above), ("/Right/", Says::Label)]
    );
    assert!(all.files().all(|(_, f)| !f.to_string().contains("\"EN\"")));
    all.undo();
    assert_eq!(names(&all), ["/EN"]);
}

#[test]
fn only_the_name_on_this_side_of_a_sheets_pin_changes_if_the_other_is_another_one() {
    let inside = Draw::used(&[LEFT]).pin("P1", O).above("EN", O);
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", O, &["EN"]).label("LAMP_EN", O);
    let mut all = project("{}", &[("lamp.kicad_sch", top), ("left.kicad_sch", inside)]);
    let done = rename(&mut all, "/LAMP_EN", "ON").unwrap();
    assert_eq!(done.changes.len(), 1);
    assert_eq!(done.stay.iter().map(|s| (&*s.text, s.kind)).collect::<Vec<_>>(), [("EN", Says::SheetPin), ("EN", Says::Above)]);
    // The one inside goes together with the pin, also when the net isn't called after it.
    let done = at(&path("lamp.kicad_pro"), &mut all, "/ON", Some("EN"), "INNER").unwrap();
    assert_eq!((done.changes.len(), &*done.now, done.nets.len()), (2, "/ON", 0));
}

#[test]
fn a_label_changes_with_the_pin_of_the_sheet_where_the_same_file_has_one() {
    // On the right the label is on no pin, and on the left it is.
    let inside = Draw::used(&[LEFT, RIGHT]).pin("P1/P2", O).above("EN", O);
    let top = Draw::first().sheet(A, "Left", "side.kicad_sch", O, &["EN"]).sheet(B, "Right", "side.kicad_sch", [50., 0.], &[]).pin("P3", O);
    let mut all = project("{}", &[("lamp.kicad_sch", top), ("side.kicad_sch", inside)]);
    assert_eq!(pins(&all), BTreeMap::from([("/Left/EN".into(), "P1 P3".into()), ("/Right/EN".into(), "P2".into())]));
    let done = rename(&mut all, "/Right/EN", "ON").unwrap();
    assert_eq!(pins(&all), BTreeMap::from([("/Left/ON".into(), "P1 P3".into()), ("/Right/ON".into(), "P2".into())]));
    assert_eq!(done.nets.len(), 2);
}

#[test]
fn a_file_used_twice_changes_in_both_places() {
    let one = Draw::used(&[LEFT, RIGHT]).pin("P1/P2", O).above("IN", O).pin("P3/P4", [0., 9.]).label("OWN", [0., 9.]);
    let top = Draw::first().sheet(A, "Left", "one.kicad_sch", O, &["IN"]).sheet(B, "Right", "one.kicad_sch", [50., 0.], &["IN"]);
    let mut all = project("{}", &[("lamp.kicad_sch", top), ("one.kicad_sch", one)]);
    let done = rename(&mut all, "/Left/OWN", "MINE").unwrap();
    assert_eq!(done.nets, [("/Left/OWN".to_string(), "/Left/MINE".to_string()), ("/Right/OWN".into(), "/Right/MINE".into())]);
    assert_eq!(rename(&mut all, "/Right/IN", "DRIVE").unwrap().nets.len(), 2);
    assert_eq!(names(&all), ["/Left/DRIVE", "/Left/MINE", "/Right/DRIVE", "/Right/MINE"]);
}

#[test]
fn a_name_for_the_whole_project_changes_everywhere_but_not_a_label_that_only_looks_the_same() {
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [99., 0.], &[]).sheet(B, "Right", "right.kicad_sch", [150., 0.], &[]);
    let top = top.supply("+5V", O).pin("P1", O).global("+5V", [0., 9.]).label("+5V", [0., 20.]).pin("P2", [0., 20.]);
    let left = Draw::used(&[LEFT]).supply("+5V", O).pin("P3", O);
    let right = Draw::used(&[RIGHT]).label("+5V", O).pin("P4", O);
    let mut all = project("{}", &[("lamp.kicad_sch", top), ("left.kicad_sch", left), ("right.kicad_sch", right)]);
    let done = rename(&mut all, "+5V", "+5V/A").unwrap();
    assert_eq!(pins(&all), BTreeMap::from([("+5V{slash}A".into(), "P1 P2 P3".into()), ("/Right/+5V".into(), "P4".into())]));
    assert_eq!(done.changes.len(), 4);
    assert!(all.file(&path("left.kicad_sch")).unwrap().to_string().contains("\"Value\" \"+5V/A\""), "a supply shows it as it is");
}

#[test]
fn a_supply_for_its_sheet_stays_on_that_sheet() {
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [99., 0.], &[]).own_supply("VA", O).pin("P1", O);
    let mut all = project("{}", &[("lamp.kicad_sch", top), ("left.kicad_sch", Draw::used(&[LEFT]).own_supply("VA", O).pin("P2", O))]);
    rename(&mut all, "/VA", "VB").unwrap();
    assert_eq!(names(&all), ["/Left/VA", "/VB"]);
}

#[test]
fn a_net_with_several_names_can_keep_the_one_that_it_has() {
    let mut all = one(Draw::first().pin("P1", O).label("A", O).label("B", O).pin("P2", [0., 9.]).label("B", [0., 9.]));
    let done = rename(&mut all, "/A", "C").unwrap();
    assert_eq!((&*done.now, done.stay.len()), ("/B", 2), "the other one comes first then");
    assert_eq!(pins(&all), BTreeMap::from([("/B".into(), "P1 P2".into())]));
}

#[test]
fn two_nets_never_become_one() {
    let two = || Draw::first().pin("P1", O).label("A", O).pin("P2", [0., 9.]).label("B", [0., 9.]);
    assert_eq!(why(&mut one(two()), "/A", "B"), "There is a net /B already, and both would become one.");
    assert_eq!(why(&mut one(two()), "/B", "A"), "There is a net /A already, and both would become one.");
    assert!(why(&mut one(two().supply("VCC", [0., 20.])), "/A", "VCC").contains("a net VCC already"));
    // There are no pins on it yet, but a wire may be drawn to it.
    assert!(why(&mut one(two().label("LATER", [0., 20.])), "/A", "LATER").contains("/LATER already"));
    // The same one is no other net.
    let mut all = one(two().label("B", O));
    assert_eq!(rename(&mut all, "/A", "B").unwrap().now, "/B");
}

#[test]
fn a_name_on_another_sheet_is_not_in_the_way() {
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [99., 0.], &[]).label("A", O).pin("P1", O);
    let mut all = project("{}", &[("lamp.kicad_sch", top), ("left.kicad_sch", Draw::used(&[LEFT]).global("B", O).pin("P2", O).label("C", [0., 9.]))]);
    for to in ["C", "B"] {
        let was = names(&all)[0].clone();
        assert_eq!(rename(&mut all, &was, to).unwrap().now, format!("/{to}"));
    }
    assert_eq!(names(&all), ["/B", "B"]);
}

#[test]
fn the_pin_of_a_sheet_keeps_a_name_of_its_own() {
    assert_eq!(why(&mut lamp(), "/EN", "IN"), "The sheet Left has a pin IN already.");
}

#[test]
fn what_cannot_be_a_name_is_refused() {
    let mut all = one(Draw::first().pin("P1", O).label("A", O).pin("P2", [0., 9.]).of("Chip", "U1", "Chip", 1, [50., 0.]).supply("VCC", [0., 30.]));
    assert_eq!(why(&mut all, "/A", "  "), "A net has to have a name.");
    assert_eq!(why(&mut all, "/A", "D[0..7]"), "D[0..7] is the name of a bus.");
    assert_eq!(why(&mut all, "/A", "USB{DP DM}"), "USB{DP DM} is the name of a bus.");
    assert_eq!(why(&mut all, "/A", "A\nB"), "A name is one line, without quotes.");
    assert_eq!(why(&mut all, "/A", "${X}"), "The name of a net can't have a variable in it here.");
    assert_eq!(why(&mut all, "/GONE", "B"), "There is no net /GONE any more.");
    assert_eq!(why(&mut all, "unconnected-(P2-Pad1)", "B"), "unconnected-(P2-Pad1) has no name of its own. Put a label on it first.");
    assert_eq!(why(&mut all, "VCC", "3V3"), "U1 has a pin that is always connected to VCC, so that this name has to stay.");
    assert_eq!(rename(&mut all, "/A", " ~{A} ").unwrap().now, "/~{A}");
}

#[test]
fn a_member_of_a_bus_is_refused() {
    let mut all = one(Draw::first().bus(O, [0., 50.]).label("D[0..3]", O).pin("P1", [20., 0.]).label("D1", [20., 0.]).pin("P2", [20., 9.]).label("X", [20., 9.]));
    assert_eq!(why(&mut all, "/D1", "E"), "D1 is in the bus D[0..3] on lamp.kicad_sch.");
    assert_eq!(why(&mut all, "/X", "D2"), "D2 is in the bus D[0..3] on lamp.kicad_sch.");
}

const BOARD: &str = r#"(kicad_pcb (version 20260206) (generator "pcbnew") (layers (0 "F.Cu" signal))
	(footprint "x:y" (layer "F.Cu") (uuid "1") (at 0 0) (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "/A") (uuid "2")) (pad "2" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "/AB") (uuid "3")))
	(segment (start 0 0) (end 1 0) (width 0.2) (layer "F.Cu") (net "/A") (uuid "4"))
	(gr_text "/A" (at 0 0) (layer "F.Cu") (uuid "5"))
)"#;

#[test]
fn the_board_and_the_net_classes_get_the_new_name_too() {
    let settings = r#"{"net_settings": {"classes": [], "net_colors": {"/A": "rgb(1, 2, 3)"}, "netclass_assignments": {"/A": ["Power"], "/B": ["Power"]},
  "netclass_patterns": [{"netclass": "Power", "pattern": "/A"}, {"netclass": "Wide", "pattern": "/A*"}, {"netclass": "Fast", "pattern": "*"}, {"netclass": "Fast", "pattern": "/B"}]}}"#;
    let sheet = Draw::first().pin("P1", O).label("A", O).pin("P2", [0., 9.]).label("B", [0., 9.]);
    let mut all = project(settings, &[("lamp.kicad_sch", sheet)]);
    all.open(&path("lamp.kicad_pcb"), File::read(Kind::Board, BOARD.into()).unwrap());
    let done = rename(&mut all, "/A", "C").unwrap();
    assert_eq!(done.on_board, 2);
    let board = all.file(&path("lamp.kicad_pcb")).unwrap().to_string();
    assert_eq!((board.matches("(net \"/C\")").count(), board.matches("(net \"/AB\")").count(), board.matches("gr_text \"/A\"").count()), (2, 1, 1));
    let now: serde_json::Value = serde_json::from_str(&all.file(&path("lamp.kicad_pro")).unwrap().to_string()).unwrap();
    let own = &now["net_settings"];
    assert_eq!(own["net_colors"], serde_json::json!({"/C": "rgb(1, 2, 3)"}));
    assert_eq!(own["netclass_assignments"], serde_json::json!({"/C": ["Power"], "/B": ["Power"]}));
    assert_eq!(own["netclass_patterns"].as_array().unwrap().iter().map(|p| p["pattern"].as_str().unwrap()).collect::<Vec<_>>(), ["/C", "/A*", "*", "/B"]);
    // One that is for several nets stays, and the user has to know that it no longer counts.
    assert_eq!(
        done.rules.iter().map(|r| (&*r.pattern, &*r.class, r.now.as_deref())).collect::<Vec<_>>(),
        [("/A", "Power", Some("/C")), ("/A*", "Wide", None), ("/A", "Power", Some("/C"))]
    );
}

#[test]
fn a_sheet_that_the_project_does_not_use_stays_as_it_is() {
    let mut all = project("{}", &[("lamp.kicad_sch", Draw::first().pin("P1", O).global("A", O)), ("old.kicad_sch", Draw::used(&[LEFT]).global("A", O))]);
    rename(&mut all, "A", "B").unwrap();
    assert!(all.file(&path("old.kicad_sch")).unwrap().to_string().contains("\"A\""));
}

#[test]
fn the_supply_of_the_example_is_renamed_on_its_three_sheets() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/night-light").canonicalize().unwrap();
    let mut all = Project::default();
    for name in ["night-light.kicad_pro", "night-light.kicad_sch", "channel.kicad_sch", "night-light.kicad_pcb"] {
        let path = dir.join(name);
        all.open(&path, File::read(Kind::at(&path).unwrap(), std::fs::read_to_string(&path).unwrap()).unwrap());
    }
    let nets = |all: &Project| -> BTreeMap<String, _> { kicad::nets(&dir.join("night-light.kicad_pro"), all.files()).into_iter().map(|n| (n.name, n.pins)).collect() };
    let mut was = nets(&all);
    let done = at(&dir.join("night-light.kicad_pro"), &mut all, "/VIN", None, "12V IN").unwrap();
    let pins = was.remove("/VIN").unwrap();
    was.insert("/12V IN".into(), pins);
    assert_eq!(nets(&all), was);
    assert_eq!(done.changes.iter().map(|c| c.sheet.as_str()).collect::<std::collections::BTreeSet<_>>().len(), 3);
    assert_eq!(done.on_board, 15);
}
