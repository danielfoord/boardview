//! Which pins are connected, and what their net is called. Each of these was asked of KiCad 10 first. `scripts/referee.py`
//! compares the nets of whole projects.

mod drawing;
use drawing::{Draw, ROOT, all_nets, on_one, path, pins, project};
use kicad::{Says, wired};

const LEFT: &str = "/00000000-0000-4000-8000-000000000000/aaaaaaaa-0000-4000-8000-000000000000";
const RIGHT: &str = "/00000000-0000-4000-8000-000000000000/bbbbbbbb-0000-4000-8000-000000000000";
const A: &str = "aaaaaaaa-0000-4000-8000-000000000000";
const B: &str = "bbbbbbbb-0000-4000-8000-000000000000";

#[test]
fn only_ends_a_dot_and_a_label_join_wires() {
    let wire = || Draw::first().wire([0., 0.], [20., 0.]).pin("P1", [0., 0.]);
    assert_eq!(on_one(wire().label("MID", [10., 0.])), "/MID: P1");
    assert_eq!(on_one(wire().pin("P2", [20., 0.])), "Net-(P1-Pad1): P1 P2");
    assert_eq!(on_one(wire().pin("P2", [10., 0.])), "unconnected-(P1-Pad1): P1, unconnected-(P2-Pad1): P2");
    assert_eq!(on_one(wire().pin("P2", [10., 0.]).dot([10., 0.])), "Net-(P1-Pad1): P1 P2");
    let crossed = || wire().wire([10., -5.], [10., 5.]).pin("P2", [10., 5.]);
    assert_eq!(on_one(crossed()), "unconnected-(P1-Pad1): P1, unconnected-(P2-Pad1): P2");
    assert_eq!(on_one(crossed().dot([10., 0.])), "Net-(P1-Pad1): P1 P2");
    // On top of each other, with other ends.
    assert_eq!(on_one(wire().wire([10., 0.], [30., 0.]).pin("P2", [30., 0.])), "unconnected-(P1-Pad1): P1, unconnected-(P2-Pad1): P2");
    assert_eq!(on_one(Draw::first().pin("P1", [0., 0.]).pin("P2", [0., 0.])), "Net-(P1-Pad1): P1 P2");
}

/// KiCad's check says that it is an error, but it has nets for it.
#[test]
fn a_pin_a_dot_and_a_label_join_a_wire_with_a_bus() {
    const APART: &str = "unconnected-(P1-Pad1): P1, unconnected-(P2-Pad1): P2";
    const ONE: &str = "Net-(P1-Pad1): P1 P2";
    let pins = || Draw::first().pin("P1", [0., 0.]).pin("P2", [40., 0.]);
    let meet = || pins().wire([0., 0.], [10., 0.]).bus([10., 0.], [40., 0.]);
    assert_eq!(on_one(meet()), APART);
    assert_eq!(on_one(meet().dot([10., 0.])), ONE);
    assert_eq!(on_one(meet().pin("P3", [10., 0.])), "Net-(P1-Pad1): P1 P2 P3");
    assert_eq!(on_one(meet().label("A", [10., 0.])), "/A: P1 P2");
    assert_eq!(on_one(pins().bus([0., 0.], [40., 0.])), ONE);
    assert_eq!(on_one(pins().bus([-9., 0.], [40., 0.])), APART, "the pin isn't at an end of the bus");
    assert_eq!(on_one(pins().bus([-9., 0.], [40., 0.]).dot([0., 0.])), ONE);
    let across = || Draw::first().pin("P1", [20., 9.]).pin("P2", [40., 0.]).wire([20., 9.], [20., -9.]).bus([0., 0.], [40., 0.]);
    assert_eq!(on_one(across()), APART);
    assert_eq!(on_one(across().label("A", [20., 0.])), "/A: P1 P2");
    // The bus's own name counts there too.
    assert_eq!(on_one(pins().bus([0., 0.], [40., 0.]).label("D[0..1]", [20., 0.])), "/D[0..1]: P1 P2");
    let two = || Draw::first().pin("P1", [0., 0.]).bus([0., 0.], [9., 0.]).label("D[0..1]", [5., 0.]).pin("P2", [0., 9.]);
    assert_eq!(on_one(two().bus([0., 9.], [9., 9.]).label("D[0..1]", [5., 9.])), "/D[0..1]: P1 P2");
    assert_eq!(on_one(two().label("D1", [0., 9.])), "/D1: P2, /D[0..1]: P1");
}

#[test]
fn an_entry_joins_its_ends_if_neither_is_on_a_bus() {
    let all = || Draw::first().entry([0., 0.]).wire([-9., 0.], [0., 0.]).pin("P1", [-9., 0.]).wire([2.54, 2.54], [9., 2.54]).pin("P2", [9., 2.54]);
    assert_eq!(on_one(all()), "Net-(P1-Pad1): P1 P2");
    for bus in [[[0., -9.], [0., 9.]], [[0., 0.], [0., 9.]], [[2.54, 0.], [2.54, 9.]]] {
        assert_eq!(on_one(all().bus(bus[0], bus[1])), "unconnected-(P1-Pad1): P1, unconnected-(P2-Pad1): P2", "{bus:?}");
    }
    let through = || Draw::first().entry([0., 0.]).wire([-9., 0.], [9., 0.]).pin("P1", [-9., 0.]).pin("P2", [2.54, 2.54]);
    assert_eq!(on_one(through()), "unconnected-(P1-Pad1): P1, unconnected-(P2-Pad1): P2");
    assert_eq!(on_one(through().dot([0., 0.])), "Net-(P1-Pad1): P1 P2");
}

#[test]
fn what_has_the_same_text_on_a_sheet_is_one_net() {
    let all = Draw::first().pin("P1", [0., 0.]).label("X", [0., 0.]).pin("P2", [0., 10.]).above("X", [0., 10.]).pin("P3", [0., 20.]).global("X", [0., 20.]);
    assert_eq!(on_one(all.pin("P4", [0., 30.]).supply("X", [0., 30.]).pin("P5", [0., 40.]).own_supply("X", [0., 40.])), "X: P1 P2 P3 P4 P5");
    // Each label on a wire counts, not only the one that names it.
    let two = Draw::first().pin("P1", [0., 0.]).label("A", [0., 0.]).label("B", [0., 0.]).pin("P2", [0., 10.]).label("B", [0., 10.]);
    assert_eq!(on_one(two), "/A: P1 P2");
}

#[test]
fn the_strongest_name_counts_and_then_the_first_one() {
    let on = |f: fn(Draw) -> Draw| on_one(f(Draw::first().pin("P1", [0., 0.])));
    assert_eq!(on(|d| d.supply("A", [0., 0.]).global("Z", [0., 0.])), "Z: P1");
    assert_eq!(on(|d| d.own_supply("A", [0., 0.]).supply("Z", [0., 0.])), "Z: P1");
    assert_eq!(on(|d| d.label("A", [0., 0.]).own_supply("Z", [0., 0.])), "/Z: P1");
    assert_eq!(on(|d| d.above("A", [0., 0.]).label("Z", [0., 0.])), "/Z: P1");
    assert_eq!(on(|d| d.label("B2", [0., 0.]).label("B10", [0., 0.])), "/B10: P1");
    assert_eq!(on(|d| d.label("zz", [0., 0.]).label("ZA", [0., 0.])), "/ZA: P1");
    assert_eq!(on(|d| d.label("~{E}", [0., 0.]).label("E1", [0., 0.])), "/E1: P1");
    // A slash in a name isn't one between two sheets.
    assert_eq!(on(|d| d.label("SDA/MOSI", [0., 0.])), "/SDA{slash}MOSI: P1");
}

#[test]
fn a_net_without_a_label_is_called_after_a_pin() {
    let chip = |n: f64| Draw::first().of("Chip", "U1", "Chip", 1, [0., 0.]).pin("P1", [0., 5. * n]);
    let of = |sheet| on_one(sheet).split(", ").find(|n| n.contains("P1")).unwrap().to_string();
    assert_eq!(of(chip(0.)), "Net-(U1-IN): P1 U1");
    assert_eq!(of(chip(1.)), "VCC: P1 U1.2", "a hidden pin is a supply");
    assert_eq!(of(chip(2.)), "Net-(P1-Pad1): P1 U1.3", "there are two with that name");
    assert_eq!(on_one(Draw::first().of("Chip", "U1", "Chip", 1, [0., 0.]).pin("X1", [0., 10.])).split(", ").next(), Some("Net-(U1-GND-Pad3): U1.3 X1"));
    assert_eq!(of(chip(4.)), "Net-(P1-Pad1): P1 U1.5");
    assert_eq!(of(chip(5.)), "Net-(U1-~): P1 U1.6");
    assert_eq!(of(chip(5.).version(20250114)), "Net-(P1-Pad1): P1 U1.6", "before version 10 that was no name");
    assert_eq!(of(chip(6.)), "Net-(U1-AB): P1 U1.7 U1.8", "two pins in one place");
    // A unit counts its own pins, and has its letter.
    let two = Draw::first().of("Two", "U1", "Two", 1, [0., 0.]).pin("P1", [0., 0.]).of("Two", "U1", "Two", 2, [50., 0.]);
    assert_eq!(on_one(two), "Net-(U1A-A): P1 U1, unconnected-(U1B-A-Pad2): U1.2");
    assert_eq!(on_one(Draw::first().pin("P1", [0., 0.]).pin("P2", [0., 0.]).cross([0., 0.])), "unconnected-(P1-Pad1): P1 P2");
}

#[test]
fn pins_of_sheets_go_to_the_labels_inside() {
    let inside = |place, p: &str, q: &str| Draw::used(&[place]).pin(p, [0., 0.]).above("IN", [0., 0.]).pin(q, [0., 10.]).label("XG", [0., 10.]);
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [0., 0.], &["IN"]).sheet(B, "Right", "right.kicad_sch", [50., 0.], &["IN"]);
    let all = |top: Draw| {
        let all = project("{}", &[("lamp.kicad_sch", top), ("left.kicad_sch", inside(LEFT, "P1", "P2")), ("right.kicad_sch", inside(RIGHT, "P3", "P4"))]);
        pins(&all).into_iter().map(|(n, p)| format!("{n}: {p}")).collect::<Vec<_>>().join(", ")
    };
    // The pins of two sheets have nothing to do with each other, and a label only with others on its sheet.
    let apart = all(top.pin("P5", [0., 0.]).pin("P6", [99., 0.]).global("XG", [99., 0.]));
    assert_eq!(apart, "/Left/IN: P1 P5, /Left/XG: P2, /Right/IN: P3, /Right/XG: P4, XG: P6");
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [0., 0.], &["IN"]).sheet(B, "Right", "right.kicad_sch", [50., 0.], &["IN"]);
    let joined = all(top.wire([0., 0.], [50., 0.]).label("ON TOP", [0., 0.]));
    assert_eq!(joined, "/Left/XG: P2, /ON TOP: P1 P3, /Right/XG: P4");
}

#[test]
fn a_file_used_twice_has_nets_of_its_own_in_each_place() {
    let top = Draw::first().sheet(A, "Left", "one.kicad_sch", [0., 0.], &["IN"]).sheet(B, "Right", "one.kicad_sch", [50., 0.], &["IN"]).pin("P9", [50., 0.]);
    let one = Draw::used(&[LEFT, RIGHT]).pin("P1/P2", [0., 0.]).above("IN", [0., 0.]).pin("P3/P4", [0., 10.]).label("OWN", [0., 10.]);
    let all: Vec<_> = pins(&project("{}", &[("lamp.kicad_sch", top), ("one.kicad_sch", one)])).into_iter().collect();
    let all: Vec<_> = all.iter().map(|(n, p)| (n.as_str(), p.as_str())).collect();
    assert_eq!(all, [("/Left/IN", "P1"), ("/Left/OWN", "P3"), ("/Right/IN", "P2 P9"), ("/Right/OWN", "P4")]);
}

#[test]
fn the_members_of_a_bus_go_to_another_sheet_by_their_place() {
    let bus = |sheet: Draw, name: &str| sheet.bus([0., 0.], [0., 50.]).above(name, [0., 0.]);
    let inside = bus(Draw::used(&[LEFT]), "D[0..7]").pin("P1", [20., 0.]).label("D3", [20., 0.]);
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [50., 0.], &["D[0..7]"]).bus([50., 0.], [30., 0.]).label("A[8..15]", [30., 0.]);
    let all = project("{}", &[("lamp.kicad_sch", top.pin("P2", [99., 0.]).label("A11", [99., 0.])), ("left.kicad_sch", inside)]);
    assert_eq!(pins(&all).into_iter().collect::<Vec<_>>(), [("/A11".to_string(), "P1 P2".to_string())]);
}

/// Two sheets, each with a bus `D[0..1]` of two pins, `A0 A1` and `B0 B1`. On the first sheet each bus is by itself, and only
/// has its name from the pin of its sheet.
fn two_buses(more: impl Fn(Draw) -> Draw) -> String {
    let inside = |place, a: &str, b: &str| {
        let bus = Draw::used(&[place]).bus([0., 0.], [0., 50.]).above("D[0..1]", [0., 0.]);
        bus.pin(a, [20., 0.]).label("D0", [20., 0.]).pin(b, [20., 9.]).label("D1", [20., 9.])
    };
    let top = Draw::first().sheet(A, "A", "a.kicad_sch", [50., 0.], &["D[0..1]"]).bus([50., 0.], [30., 0.]);
    let top = top.sheet(B, "B", "b.kicad_sch", [50., 100.], &["D[0..1]"]).bus([50., 100.], [30., 100.]);
    let all = project("{}", &[("lamp.kicad_sch", more(top)), ("a.kicad_sch", inside(LEFT, "A0", "A1")), ("b.kicad_sch", inside(RIGHT, "B0", "B1"))]);
    pins(&all).into_iter().map(|(n, p)| format!("{n}: {p}")).collect::<Vec<_>>().join(", ")
}

#[test]
fn a_bus_without_a_label_joins_what_is_called_like_its_members() {
    assert_eq!(two_buses(|d| d), "/A/D0: A0, /A/D1: A1, /B/D0: B0, /B/D1: B1");
    // It is called as in the sheet then.
    assert_eq!(two_buses(|d| d.pin("P1", [0., 0.]).label("D0", [0., 0.])), "/A/D0: A0 B0 P1, /A/D1: A1, /B/D1: B1");
    assert_eq!(two_buses(|d| d.pin("P1", [0., 0.]).global("D0", [0., 0.])), "/A/D1: A1, /B/D1: B1, D0: A0 B0 P1");
    assert_eq!(two_buses(|d| d.label("D[0..1]", [30., 0.])), "/B/D0: A0 B0, /B/D1: A1 B1");
    assert_eq!(two_buses(|d| d.label("D[0..1]", [30., 0.]).label("D[0..1]", [30., 100.])), "/D0: A0 B0, /D1: A1 B1");
    // With a label it is called after that alone, also if that is no name of a bus.
    assert_eq!(two_buses(|d| d.label("Q[0..1]", [30., 0.]).pin("P1", [0., 0.]).label("D1", [0., 0.])), "/B/D0: B0, /B/D1: B1 P1, /Q0: A0, /Q1: A1");
    assert_eq!(two_buses(|d| d.label("X", [40., 0.]).label("X", [40., 100.]).pin("P1", [0., 0.]).label("D1", [0., 0.])), "/A/D0: A0, /A/D1: A1, /B/D0: B0, /B/D1: B1, /D1: P1");
}

#[test]
fn a_bus_for_the_whole_project_is_called_so_unless_another_one_on_the_sheet_is_not() {
    assert_eq!(two_buses(|d| d.global("D[0..1]", [30., 0.])), "/B/D0: B0, /B/D1: B1, D0: A0, D1: A1");
    assert_eq!(two_buses(|d| d.global("D[0..1]", [30., 0.]).label("D[0..1]", [40., 0.])), "/B/D0: B0, /B/D1: B1, D0: A0, D1: A1");
    assert_eq!(two_buses(|d| d.global("D[0..1]", [30., 0.]).label("D[0..1]", [30., 100.])), "D0: A0 B0, D1: A1 B1");
    assert_eq!(two_buses(|d| d.global("D[0..1]", [30., 0.]).label("D[0..3]", [30., 100.])), "/D0: A0 B0, /D1: A1 B1");
    assert_eq!(two_buses(|d| d.global("D[0..1]", [30., 0.]).label("D[0..3]", [40., 0.]).label("X", [30., 100.])), "/B/D0: B0, /B/D1: B1, D0: A0, D1: A1");
}

#[test]
fn a_group_and_a_row_have_the_same_members_by_their_names() {
    assert_eq!(two_buses(|d| d.label("G{D1 D0 X}", [30., 0.])), "/B/D0: B0, /B/D1: B1, /G.D0: A0, /G.D1: A1");
}

#[test]
fn a_group_has_its_members_from_the_projects_settings() {
    let top = Draw::first().bus([0., 0.], [0., 50.]).label("PORT{USB}", [0., 0.]).pin("P1", [20., 0.]).label("PORT.DP", [20., 0.]).pin("P2", [20., 9.]).label("DP", [20., 9.]);
    let inside = Draw::used(&[LEFT]).bus([0., 0.], [0., 9.]).above("PORT{USB}", [0., 0.]).pin("P3", [20., 0.]).label("PORT.DP", [20., 0.]);
    let top = top.sheet(A, "Left", "left.kicad_sch", [0., 50.], &["PORT{USB}"]);
    let all = project(r#"{"schematic": {"bus_aliases": {"USB": ["DP", "DM"]}}}"#, &[("lamp.kicad_sch", top), ("left.kicad_sch", inside)]);
    assert_eq!(pins(&all).into_iter().map(|(n, p)| format!("{n}: {p}")).collect::<Vec<_>>(), ["/DP: P2", "/PORT.DP: P1 P3"]);
}

#[test]
fn a_net_knows_where_it_is_named_and_what_its_wires_are() {
    let sheet = Draw::first().wire([0., 0.], [10., 0.]).label("B", [0., 0.]).label("A", [10., 0.]).pin("P1", [10., 0.]);
    let all = all_nets(&project("{}", &[("lamp.kicad_sch", sheet)]));
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].said.iter().map(|s| (&*s.text, &*s.net, s.at, &*s.place)).collect::<Vec<_>>(), [("A", "/A", [10_000_000, 0], ROOT), ("B", "/B", [0, 0], ROOT)]);
    assert_eq!(all[0].lines.len(), 1);
}

#[test]
fn a_flag_for_the_rule_check_names_nothing() {
    let on = Draw::first().pin("P1", [0., 0.]).pin("P2", [0., 0.]).of("Flag", "#FLG1", "PWR_FLAG", 1, [0., 0.]);
    assert_eq!(on_one(on), "Net-(P1-Pad1): P1 P2");
}

#[test]
fn with_several_first_sheets_each_has_its_name_before_its_nets() {
    const OTHER: &str = "/00000026-0000-4000-8000-00000000f11e";
    let top = |file: &str, name: &str, place: &str| format!(r#"{{"filename": "{file}", "name": "{name}", "uuid": "{}"}}"#, &place[1..]);
    let settings = |all: &[String]| format!(r#"{{"schematic": {{"top_level_sheets": [{}]}}}}"#, all.join(", "));
    let named = |settings: &str| {
        let sheets =
            [("lamp.kicad_sch", Draw::first().pin("P1", [0., 0.]).label("A", [0., 0.])), ("other.kicad_sch", Draw::used(&[OTHER]).pin("P2", [0., 0.]).label("A", [0., 0.]))];
        pins(&project(settings, &sheets)).into_iter().map(|(n, p)| format!("{n}: {p}")).collect::<Vec<_>>().join(", ")
    };
    let (one, two) = (top("lamp.kicad_sch", "Main", ROOT), top("other.kicad_sch", "Motor", OTHER));
    assert_eq!(named(&settings(&[one.clone(), two])), "/Main/A: P1, /Motor/A: P2");
    assert_eq!(named(&settings(&[one])), "/A: P1");
}

#[test]
fn a_bus_has_its_members_with_the_net_of_each() {
    let inside = Draw::used(&[LEFT]).bus([0., 0.], [0., 50.]).above("D[0..2]", [0., 0.]).pin("P1", [20., 0.]).label("D1", [20., 0.]);
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [50., 0.], &["D[0..2]"]).bus([50., 0.], [30., 0.]).bus([30., 0.], [30., 9.]).label("A[8..10]", [30., 0.]);
    let top = top.pin("P2", [99., 0.]).label("A9", [99., 0.]).bus([0., 90.], [9., 90.]);
    let all = project("{}", &[("lamp.kicad_sch", top), ("left.kicad_sch", inside)]);
    let (nets, buses) = wired(&path("lamp.kicad_pro"), all.files());
    let said: Vec<_> = buses
        .iter()
        .map(|b| {
            let members: Vec<_> = b.members.iter().map(|m| format!("{}={}", m.name, m.net.map_or("", |n| &*nets[n].name))).collect();
            (b.place.as_str(), b.said.iter().map(|s| (s.kind, s.text.as_str())).collect::<Vec<_>>(), b.lines.len(), members.join(" "))
        })
        .collect();
    assert_eq!(
        said,
        [
            (ROOT, vec![(Says::Label, "A[8..10]"), (Says::SheetPin, "D[0..2]")], 2, "A8=/A8 A9=/A9 A10=/A10".into()),
            (ROOT, vec![], 1, String::new()),
            (LEFT, vec![(Says::Above, "D[0..2]")], 1, "D0=/A8 D1=/A9 D2=/A10".into()),
        ]
    );
    let used = &nets[buses[0].members[1].net.unwrap()];
    assert_eq!(used.pins.iter().map(|(r, _)| r.as_str()).collect::<Vec<_>>(), ["P1", "P2"]);
    // Without a label it is called as the pin of the sheet, and what has no net goes nowhere.
    let top = Draw::first().sheet(A, "Left", "left.kicad_sch", [50., 0.], &["{X Y}"]).bus([50., 0.], [30., 0.]);
    let (_, buses) = wired(&path("lamp.kicad_pro"), project("{}", &[("lamp.kicad_sch", top)]).files());
    assert_eq!(buses[0].members.iter().map(|m| (m.name.as_str(), m.net)).collect::<Vec<_>>(), [("X", None), ("Y", None)]);
}
