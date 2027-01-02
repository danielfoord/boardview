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
fn one_member_of_a_row_cant_have_a_name_of_its_own() {
    let mut all = one(Draw::first().bus(O, [0., 50.]).label("D[0..3]", O).pin("P1", [20., 0.]).label("D1", [20., 0.]).pin("P2", [20., 9.]).label("X", [20., 9.]));
    assert_eq!(why(&mut all, "/D1", "E"), "D1 is in the bus D[0..3] on lamp.kicad_sch. Change the name of that.");
    assert_eq!(why(&mut all, "/X", "D2"), "D2 is in the bus D[0..3] on lamp.kicad_sch.");
    assert_eq!(why(&mut all, "/X", "D[4..5]"), "D[4..5] is the name of a bus.");
}

/// A bus from the first sheet to one on it, with pins at `D0` and `D9` on the first and `D0` on the other.
fn bus(inside: &str, outside: Option<&str>, first: &str) -> Project {
    let left = Draw::used(&[LEFT]).bus(O, [0., 50.]).above(inside, O).pin("P1", [20., 0.]).label(first, [20., 0.]);
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [50., 0.], &[inside]).bus([50., 0.], [30., 0.]);
    let top = outside.into_iter().fold(top, |d, text| d.label(text, [30., 0.]));
    project("{}", &[("lamp.kicad_sch", top.pin("P2", [99., 0.]).label(first, [99., 0.])), ("left.kicad_sch", left)])
}
fn texts(all: &Project, file: &str) -> Vec<String> {
    let text = all.file(&path(file)).unwrap().to_string();
    text.split("label \"").skip(1).map(|t| t.split('"').next().unwrap().to_string()).collect()
}
fn of(all: &mut Project, net: &str, text: &str, to: &str) -> Result<Renamed, String> {
    at(&path("lamp.kicad_pro"), all, net, Some(text), to)
}

#[test]
fn a_bus_gets_another_name_with_all_its_members() {
    for outside in [Some("D[0..3]"), None] {
        let mut all = bus("D[0..3]", outside, "D0");
        assert_eq!(pins(&all).into_values().collect::<Vec<_>>(), ["P1 P2"]);
        let done = of(&mut all, if outside.is_some() { "/D0" } else { "/Left/D0" }, "D[0..3]", "DATA[0..3]").unwrap();
        assert!(done.is_bus);
        let on = if outside.is_some() { "/" } else { "/Left/" };
        // Also those that nothing is on yet.
        let nets: BTreeMap<_, _> = (0..4).map(|n| (format!("{on}D{n}"), format!("{on}DATA{n}"))).collect();
        assert_eq!((done.nets.len(), done.nets.into_iter().collect::<BTreeMap<_, _>>()), (4, nets));
        assert_eq!(pins(&all), BTreeMap::from([(if outside.is_some() { "/DATA0" } else { "/Left/DATA0" }.into(), "P1 P2".into())]));
        assert_eq!(texts(&all, "left.kicad_sch"), ["DATA[0..3]", "DATA0"]);
        assert!(all.file(&path("lamp.kicad_sch")).unwrap().to_string().contains("(pin \"DATA[0..3]\""));
        // A label and a pin on each sheet for the net, and for the bus those on both and the pin between them.
        let mut said: Vec<_> = done.changes.iter().map(|c| (c.text.as_str(), c.kind)).collect();
        said.sort();
        let bus = [("D[0..3]", Says::SheetPin), ("D[0..3]", Says::Above), ("D[0..3]", Says::Label)];
        assert_eq!(said, [&[("D0", Says::Label); 2], &bus[..if outside.is_some() { 3 } else { 2 }]].concat());
    }
}

#[test]
fn a_bus_that_nothing_is_on_yet_gets_another_name() {
    let mut all = one(Draw::first().bus(O, [0., 50.]).label("D[0..1]", O));
    let done = of(&mut all, "/D0", "D[0..1]", "E[0..1]").unwrap();
    assert_eq!((&*done.was, &*done.now, done.nets), ("/D0", "/E0", vec![("/D0".into(), "/E0".into()), ("/D1".into(), "/E1".into())]));
}

#[test]
fn a_bus_that_is_called_otherwise_on_the_next_sheet_keeps_that_name() {
    let mut all = bus("D[0..3]", Some("A[8..11]"), "A8");
    assert!(pins(&all).contains_key("/A8"));
    let done = of(&mut all, "/A8", "A[8..11]", "B[0..3]").unwrap();
    assert_eq!(done.now, "/B0");
    assert_eq!((texts(&all, "lamp.kicad_sch"), texts(&all, "left.kicad_sch")), (vec!["B[0..3]".into(), "B0".into()], vec!["D[0..3]".into(), "A8".into()]));
}

#[test]
fn other_buses_with_the_same_members_get_the_name_too() {
    let sheet = || Draw::first().bus(O, [0., 50.]).label("D[0..3]", O).bus([9., 0.], [9., 50.]).label("D[1..0]", [9., 0.]).pin("P1", [20., 0.]).label("D1", [20., 0.]);
    let mut all = one(sheet());
    assert!(of(&mut all, "/D1", "D[0..3]", "E[0..3]").is_ok());
    assert_eq!(texts(&all, "lamp.kicad_sch"), ["E[0..3]", "E[1..0]", "E1"]);
    let mut all = one(sheet());
    let why = of(&mut all, "/D1", "D[1..0]", "E[0..1]").unwrap_err();
    assert_eq!(why, "D0 is in the bus D[0..3] on lamp.kicad_sch. Change the name of that.");
    for (to, said) in [("E", "E isn't the name of a bus."), ("E[0..4]", "D[0..3] has 4 members, and E[0..4] has 5."), (" ", "A net has to have a name.")] {
        assert_eq!(of(&mut all, "/D1", "D[0..3]", to).unwrap_err(), said);
    }
}

#[test]
fn a_member_with_a_name_is_changed_in_the_bus_as_well() {
    let mut all = bus("{SDA SCL}", Some("{SDA SCL}"), "SDA");
    let done = rename(&mut all, "/SDA", "DATA").unwrap();
    assert_eq!((&*done.now, done.is_bus), ("/DATA", false));
    assert_eq!(pins(&all), BTreeMap::from([("/DATA".into(), "P1 P2".into())]));
    assert_eq!((texts(&all, "lamp.kicad_sch"), texts(&all, "left.kicad_sch")), (vec!["{DATA SCL}".into(), "DATA".into()], vec!["{DATA SCL}".to_string(), "DATA".into()]));
    // In another order they are the same ones, and with a name before them too.
    assert_eq!(of(&mut all, "/DATA", "{DATA SCL}", "I2C{SCL DATA}").unwrap().now, "/I2C.DATA");
    assert_eq!(names(&all), ["/I2C.DATA"]);
}

#[test]
fn a_group_gets_another_name() {
    let sheet = Draw::first().bus(O, [0., 50.]).label("USB{DP DM}", O).pin("P1", [20., 0.]).label("USB.DP", [20., 0.]).pin("P2", [20., 9.]).label("USB.DM", [20., 9.]);
    let mut all = one(sheet);
    let done = of(&mut all, "/USB.DP", "USB{DP DM}", "HOST{DM DP}").unwrap();
    assert_eq!(pins(&all), BTreeMap::from([("/HOST.DP".into(), "P1".into()), ("/HOST.DM".into(), "P2".into())]));
    assert_eq!(done.nets.len(), 2);
}

#[test]
fn what_goes_through_a_bus_by_its_name_stays_together() {
    // On the first sheet it is USB.DP, and DP on the other.
    let left = Draw::used(&[LEFT]).bus(O, [0., 50.]).above("{DP DM}", O).pin("P1", [20., 0.]).label("DP", [20., 0.]);
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [50., 0.], &["{DP DM}"]).bus([50., 0.], [30., 0.]).label("USB{DP DM}", [30., 0.]);
    let mut all = project("{}", &[("lamp.kicad_sch", top.pin("P2", [99., 0.]).label("USB.DP", [99., 0.])), ("left.kicad_sch", left)]);
    assert_eq!(pins(&all), BTreeMap::from([("/USB.DP".into(), "P1 P2".into())]));
    assert_eq!(why(&mut all, "/USB.DP", "USB.X"), "The bus goes on as {DP DM} on lamp.kicad_sch, by the names of its members, so that DP has to stay.");
    assert!(of(&mut all, "/USB.DP", "USB{DP DM}", "HOST{DP DM}").is_ok());
    assert_eq!(pins(&all), BTreeMap::from([("/HOST.DP".into(), "P1 P2".into())]));
}

#[test]
fn a_group_with_a_name_keeps_its_members() {
    let settings = r#"{"schematic": {"bus_aliases": {"I2C": ["SDA", "SCL"]}}}"#;
    let sheet = Draw::first().bus(O, [0., 50.]).label("M{I2C}", O).pin("P1", [20., 0.]).label("M.SDA", [20., 0.]);
    let mut all = project(settings, &[("lamp.kicad_sch", sheet)]);
    assert_eq!(why(&mut all, "/M.SDA", "M.DATA"), "M.SDA is in the bus M{I2C} on lamp.kicad_sch, by the group I2C. Change it there.");
    assert!(of(&mut all, "/M.SDA", "M{I2C}", "N{I2C}").is_ok());
    assert_eq!(names(&all), ["/N.SDA"]);
}

#[test]
fn a_net_that_only_a_bus_names_has_that_name() {
    // The label is for the sheet above, and a bus comes before that.
    let left = Draw::used(&[LEFT]).bus(O, [0., 50.]).above("{X Y}", O).pin("P1", [20., 0.]).label("X", [20., 0.]);
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [50., 0.], &["{X Y}"]).bus([50., 0.], [30., 0.]).label("{X Y}", [30., 0.]);
    let mut all = project("{}", &[("lamp.kicad_sch", top), ("left.kicad_sch", left)]);
    assert_eq!(names(&all), ["/X"]);
    assert_eq!(rename(&mut all, "/X", "Z").unwrap().now, "/Z");
    assert_eq!(names(&all), ["/Z"]);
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
