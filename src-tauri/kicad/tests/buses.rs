//! Names for groups of nets, and what comes out of a bus.

mod drawing;
use drawing::{Draw, on_one, path, pins, project};
use kicad::{Act, File, Group, Kind, Project, Refused, Target, act, groups, members_of, out_of_bus, prepare, set_groups};

fn group(name: &str, members: &str) -> Group {
    Group { name: name.into(), members: members.split(' ').map(str::to_string).collect() }
}
fn all(project: &Project) -> Vec<Group> {
    groups(&path("lamp.kicad_pro"), project.files())
}
fn set(project: &mut Project, new: &[Group]) -> Result<(), String> {
    project.change("Groups", |work| set_groups(work, &path("lamp.kicad_pro"), new)).map(drop).map_err(|e: Refused| e.to_string())
}

#[test]
fn a_group_gets_a_name_and_buses_have_its_members() {
    let sheet = Draw::first().bus([0., 0.], [0., 50.]).label("M{I2C}", [0., 0.]).bus([9., 0.], [9., 50.]).label("M{SDA SCL}", [9., 0.]);
    let mut lamp = project("{\n  \"schematic\": {\n    \"annotate_start_num\": 0\n  }\n}\n", &[("lamp.kicad_sch", sheet)]);
    assert_eq!(all(&lamp), []);
    set(&mut lamp, &[group("SPI", "SCK MOSI D[0..1]"), group(" I2C ", "SDA  SCL A/B")]).unwrap();
    assert_eq!(all(&lamp), [group("I2C", "SDA SCL A{slash}B"), group("SPI", "SCK MOSI D[0..1]")]);
    let members = |name| members_of(&path("lamp.kicad_pro"), lamp.files(), name).join(" ");
    assert_eq!([members(" {I2C} "), members("M{SPI}"), members("A/B[0..1]"), members("SPI")], ["SDA SCL A{slash}B", "M.SCK M.MOSI M.D0 M.D1", "A{slash}B0 A{slash}B1", ""]);
    let text = lamp.file(&path("lamp.kicad_pro")).unwrap().to_string();
    assert!(text.contains("  \"schematic\": {\n    \"annotate_start_num\": 0,\n    \"bus_aliases\": {\n      \"I2C\": [\n        \"SDA\","), "{text}");
    set(&mut lamp, &[]).unwrap();
    assert_eq!(all(&lamp), []);
}

#[test]
fn a_group_has_to_make_sense() {
    let mut lamp = project("{}", &[("lamp.kicad_sch", Draw::first())]);
    let why = |new: &[Group], lamp: &mut Project| set(lamp, new).unwrap_err();
    assert_eq!(why(&[group("", "A")], &mut lamp), "A group needs a name.");
    assert!(why(&[group("A B", "A")], &mut lamp).starts_with("A B: the name of a group can't have spaces"));
    assert!(why(&[group("D[0..1]", "A")], &mut lamp).starts_with("D[0..1]: "));
    assert_eq!(why(&[group("X", " ")], &mut lamp), "X has nothing in it.");
    assert_eq!(why(&[group("X", "A{B")], &mut lamp), "X: A{B can't be the name of a net in a bus.");
    assert_eq!(why(&[group("X", "A"), group("X", "B")], &mut lamp), "There are two groups X.");
    assert_eq!(why(&[group("X", "A Y"), group("Y", "Z"), group("Z", "X")], &mut lamp), "X would be in itself.");
    set(&mut lamp, &[group("X", "~{A} Y Y"), group("Y", "B")]).unwrap();
}

#[test]
fn groups_on_a_sheet_go_to_the_project() {
    let sheet = Draw::first().put("(bus_alias \"OLD\" (members \"A\" \"B\"))").put("(bus_alias \"I2C\" (members \"SDA\" \"SCL\"))").label("X", [0., 0.]);
    let mut lamp = project("{}", &[("lamp.kicad_sch", sheet)]);
    assert_eq!(all(&lamp), [group("I2C", "SDA SCL"), group("OLD", "A B")]);
    set(&mut lamp, &[group("I2C", "SDA SCL")]).unwrap();
    assert_eq!(all(&lamp), [group("I2C", "SDA SCL")]);
    assert!(!lamp.file(&path("lamp.kicad_sch")).unwrap().to_string().contains("bus_alias"));
}

fn out(names: &[&str]) -> Result<String, String> {
    let mut count = 0;
    let mut id = || {
        count += 1;
        format!("{count:08x}-0000-4000-8000-0000000000aa")
    };
    out_of_bus(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>(), 1.27, &mut id).map_err(|e| e.to_string())
}

#[test]
fn members_come_out_of_a_bus_with_their_labels() {
    let text = out(&["D0", "D1"]).unwrap();
    let sheet =
        |more: &str| format!("(kicad_sch (version 20260306) (generator \"eeschema\") (uuid \"00000000-0000-4000-8000-000000000000\") (paper \"A4\") (lib_symbols)\n\t{more}\n)");
    let file = File::read(Kind::Sheet, sheet(&text)).unwrap();
    assert_eq!(file.to_string(), sheet(&text));
    // Each wire ends where a pin can be, and has its net.
    let drawn = Draw::first().bus([0., -9.], [0., 9.]).label("D[0..7]", [0., -9.]).pin("P1", [7.62, 2.54]).pin("P2", [7.62, 5.08]).put(&text);
    assert_eq!(on_one(drawn), "/D0: P1, /D1: P2");
    // A longer name has a longer wire.
    let long = Draw::first().put(&out(&["SDA{slash}MOSI_LEFT"]).unwrap()).pin("P1", [2.54 + 7. * 2.54, 2.54]);
    assert_eq!(pins(&project("{}", &[("lamp.kicad_sch", long)])).into_keys().collect::<Vec<_>>(), ["/SDA{slash}MOSI_LEFT"]);
    assert_eq!(out(&[]).unwrap_err(), "Nothing is chosen.");
}

/// Everything that hangs on the pointer comes through there.
#[test]
fn what_comes_out_of_a_bus_can_be_placed() {
    let on = Draw::first().bus([0., -9.], [0., 9.]).label("D[0..7]", [0., -9.]).pin("P1", [7.62, 2.54]).pin("P2", [7.62, 5.08]);
    let mut lamp = project("{}", &[("lamp.kicad_sch", on)]);
    let sheet = path("lamp.kicad_sch");
    const ENTRY: &str = "(bus_entry (at 0 0) (size 2.54 2.54) (stroke (width 0) (type default)) (uuid \"1\"))";
    for (text, count) in [(out(&["D0", "D1"]).unwrap(), 6), (ENTRY.to_string(), 1)] {
        let mut made = 0;
        let mut id = || {
            made += 1;
            format!("{made:08x}-0000-4000-8000-0000000000bb")
        };
        let ready = prepare(&lamp, &text, &Target { file: &sheet, project: "lamp", sheets: &[], keep: false }, 1, &mut id).unwrap().remove(0);
        assert_eq!(made, count, "each piece has an id of its own");
        let pieces: Vec<String> = File::read(Kind::Sheet, ready).unwrap().pieces().iter().filter(|p| !p.starts_with("(lib_symbols")).map(|p| p.to_string()).collect();
        assert_eq!(pieces.iter().filter(|p| p.contains("0000000000bb")).count(), count);
        if count > 1 {
            let pieces = pieces.into_iter().filter(|p| p.contains("0000000000bb")).collect();
            lamp.change("Place", |work| act(work, &sheet, &[Act::Add { pieces }])).unwrap();
        }
    }
    assert_eq!(pins(&lamp).into_iter().map(|(n, p)| format!("{n}: {p}")).collect::<Vec<_>>(), ["/D0: P1", "/D1: P2"]);
}
