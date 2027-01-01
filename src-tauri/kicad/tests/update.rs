//! Parts that are brought up to date with their library, and others in their place. Whether KiCad agrees is for `npm run referee`.

use kicad::{Compared, Draft, File, Kind, New, Project, Take, compare, overlay, parse, update, whole_symbol};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").canonicalize().unwrap()
}

fn open(files: &[&str]) -> Project {
    let mut project = Project::default();
    for path in files.iter().map(|f| examples().join(f)) {
        let kind = Kind::of(path.extension().unwrap().to_str().unwrap()).unwrap();
        project.open(&path, File::read(kind, std::fs::read_to_string(&path).unwrap()).unwrap());
    }
    project
}
const NIGHT: [&str; 3] = ["night-light/night-light.kicad_sch", "night-light/channel.kicad_sch", "night-light/night-light.kicad_pcb"];

/// What the libraries of the examples have.
fn library(kind: Kind, name: &str) -> Result<String, String> {
    let (library, name) = name.split_once(':').unwrap();
    let folder = examples().join(if library == "card" { "test-card" } else { "night-light" });
    if kind == Kind::Board {
        return std::fs::read_to_string(folder.join(format!("{library}.pretty/{name}.kicad_mod"))).map_err(|e| e.to_string());
    }
    let file = File::read(Kind::Symbols, std::fs::read_to_string(folder.join(format!("{library}.kicad_sym"))).unwrap()).unwrap();
    whole_symbol(&[&file], name).map(|t| t.to_string()).map_err(|e| e.to_string())
}

/// The same with some of its text changed, each as often as it is there.
fn corrected(kind: Kind, name: &str, changes: &[(&str, &str)]) -> String {
    let mut text = library(kind, name).unwrap();
    for (old, new) in changes {
        assert!(text.contains(old), "{name} has no {old}");
        text = text.replace(old, new);
    }
    text
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("00000000-0000-4000-9000-{n:012}")
    }
}

/// The text of a part, by its reference.
fn part(project: &Project, kind: Kind, reference: &str) -> String {
    let is = |p: &str| p.contains(&format!("\"Reference\" \"{reference}\""));
    let all = project.files().filter(|(_, f)| f.kind() == kind).flat_map(|(_, f)| f.pieces());
    all.map(|p| p.to_string()).find(|p| is(p) && !p.trim_start().starts_with("(lib_symbols")).unwrap_or_else(|| panic!("there is no {reference}"))
}
fn id(piece: &str) -> String {
    parse(piece).unwrap().get("uuid").unwrap().atom(1).unwrap().value().into()
}
fn lists(piece: &str, name: &str) -> Vec<String> {
    parse(piece).unwrap().lists().filter(|l| l.name() == name).map(|l| piece[l.at.clone()].to_string()).collect()
}
fn fields(piece: &str) -> HashMap<String, String> {
    kicad::fields(piece).into_iter().collect()
}

fn bring(project: &mut Project, ids_of: &[String], new: impl Fn(&str) -> New, take: &Take) -> Result<usize, String> {
    let mut count = 0;
    let done = project.change("update", |w| {
        count = update(w, ids_of, &|_, name| Ok(new(name)), take, &mut ids())?;
        Ok(())
    });
    done.map(|_| count).map_err(|e: kicad::Refused| e.to_string())
}
fn now(name: &str, text: &str) -> New {
    New { name: name.into(), text: text.into(), ..New::default() }
}
fn one(all: Vec<Compared>) -> Compared {
    assert_eq!(all.len(), 1);
    all.into_iter().next().unwrap()
}

#[test]
fn the_examples_are_as_their_libraries() {
    for files in [&NIGHT[..], &["test-card/test-card.kicad_sch", "test-card/test-card.kicad_pcb"]] {
        let all = compare(&open(files), &library, None);
        assert!(!all.is_empty());
        for it in all {
            assert_eq!((it.differs.changes.as_slice(), it.problem), (&[][..], None), "{}", it.name);
        }
    }
}

/// What issue 55 asks for. C1 is on the back, and turned.
#[test]
fn a_corrected_footprint_comes_without_moving_anything_or_losing_a_field() {
    let mut project = open(&NIGHT);
    let board = examples().join(NIGHT[2]);
    let (before, was) = (project.file(&board).unwrap().to_string(), part(&project, Kind::Board, "C1"));
    assert!(was.contains("(layer \"B.Cu\")") && was.contains(" 90)"));
    let new = corrected(Kind::Board, "lamp:C_1206", &[("(size 1.2 1.8)", "(size 1.4 2)"), ("(start -2.4 -1.2)", "(start -2.6 -1.2)")]);
    let at = |_: Kind, _: &str| Ok(new.clone());
    let only = HashSet::from([id(&was)]);
    let it = one(compare(&project, &at, Some(&only)));
    assert_eq!(it.differs.changes, ["Pads 1 and 2 have another size.", "The drawing on F.SilkS is another one."]);

    assert_eq!(bring(&mut project, &[id(&was)], |n| now(n, &new), &Take::default()), Ok(1));
    let is = part(&project, Kind::Board, "C1");
    for name in ["layer", "uuid", "at", "path", "sheetname", "sheetfile", "property"] {
        assert_eq!(lists(&is, name), lists(&was, name), "{name}");
    }
    let pads = |piece: &str| -> Vec<Vec<String>> { lists(piece, "pad").iter().map(|p| ["uuid", "net", "at", "layers"].iter().flat_map(|n| lists(p, n)).collect()).collect() };
    assert_eq!(pads(&is), pads(&was));
    assert_eq!((is.matches("(size 1.4 2)").count(), is.matches("(size 1.2 1.8)").count()), (2, 0));
    assert!(one(compare(&project, &at, Some(&only))).differs.changes.is_empty());
    // Nothing else on the board is another one, and it can be undone.
    let others = |p: &Project| p.file(&board).unwrap().pieces().iter().filter(|t| !t.contains(&id(&was))).map(|t| t.to_string()).collect::<Vec<_>>();
    let now_others = others(&project);
    project.undo();
    assert_eq!((project.file(&board).unwrap().to_string(), others(&project)), (before, now_others));
}

#[test]
fn what_the_design_has_of_its_own_on_a_board_stays() {
    let mut project = open(&NIGHT);
    let board = examples().join(NIGHT[2]);
    let was = part(&project, Kind::Board, "R1");
    // In no parts list, with a margin of its own, and a text.
    let own = was.replacen("(attr smd)", "(attr smd exclude_from_bom dnp)", 1).replacen("(roundrect_rratio 0.25)", "(roundrect_rratio 0.25)\n\t\t\t(clearance 0.4)", 1).replacen(
        "(pad ",
        "(fp_text user \"HOT\" (at 0 3 0) (layer \"F.SilkS\") (uuid \"00000000-0000-4000-8000-000000000001\") (effects (font (size 1 1) (thickness 0.15))))\n\t\t(pad ",
        1,
    );
    let n = project.file(&board).unwrap().pieces().iter().position(|p| **p == *was).unwrap();
    project.change("own", |w| w.replace(&board, n..n + 1, vec![own.clone().into()])).unwrap();
    let ids_of = [id(&was)];
    let only = HashSet::from(ids_of.clone());
    let it = one(compare(&project, &library, Some(&only)));
    assert_eq!((it.differs.changes, it.differs.looks), (vec![], true), "a text of its own isn't a change in the library");

    let new = corrected(
        Kind::Board,
        "lamp:R_1206",
        &[("(at 1.5 0)", "(at 1.6 0)"), ("(attr smd)", "(attr smd allow_missing_courtyard)"), ("\"Datasheet\" \"\"", "\"Datasheet\" \"https://example.com/r\"")],
    );
    let it = one(compare(&project, &|_, _| Ok(new.clone()), Some(&only)));
    assert_eq!(it.differs.changes, ["Pad 2 has another place.", "It has other rules for how it is mounted or for its pads."]);
    assert_eq!(it.differs.fields, ["Datasheet"]);
    bring(&mut project, &ids_of, |n| now(n, &new), &Take::default()).unwrap();
    let is = part(&project, Kind::Board, "R1");
    assert!(is.contains("(attr smd exclude_from_bom allow_missing_courtyard dnp)") && is.contains("\"HOT\"") && is.contains("(at 1.6 0)"), "{is}");
    assert_eq!((is.matches("(clearance 0.4)").count(), fields(&is)), (1, fields(&was)));
    // Unless the user wants what the library has.
    let take = Take { fields: vec!["Datasheet".into()], looks: true };
    bring(&mut project, &ids_of, |n| now(n, &corrected(Kind::Board, n, &[("(at 1.5 0)", "(at 1.7 0)"), ("\"Datasheet\" \"\"", "\"Datasheet\" \"https://example.com/r\"")])), &take)
        .unwrap();
    let is = part(&project, Kind::Board, "R1");
    assert!(!is.contains("\"HOT\"") && is.contains("(at 1.7 0)"));
    assert_eq!((fields(&is)["Datasheet"].as_str(), fields(&is)["Value"].as_str(), fields(&is)["Maker"].as_str()), ("https://example.com/r", "330", "Example"));
}

#[test]
fn pads_that_are_new_or_gone_are_said_and_keep_the_nets() {
    let mut project = open(&NIGHT);
    let was = part(&project, Kind::Board, "Q1");
    let text = library(Kind::Board, "lamp:Q_Tab").unwrap();
    let pads = lists(&text, "pad");
    // Another one with the number of the last, and the first goes.
    let more = pads[2].replacen("(at ", "(at 1", 1);
    let new = text.replacen(&pads[0], "", 1).replacen(&pads[2], &format!("{}\n{more}", pads[2]), 1);
    let it = one(compare(&project, &|_, _| Ok(new.clone()), Some(&HashSet::from([id(&was)]))));
    let number = |p: &str| parse(p).unwrap().atom(1).unwrap().value().into_owned();
    assert_eq!(it.differs.changes, [format!("Pad {} is new.", number(&pads[2])), format!("Pad {} isn't there any more.", number(&pads[0]))]);
    bring(&mut project, &[id(&was)], |n| now(n, &new), &Take::default()).unwrap();
    let nets = |piece: &str| lists(piece, "pad").iter().map(|p| (number(p), lists(p, "net"))).collect::<Vec<_>>();
    let (old, is) = (nets(&was), nets(&part(&project, Kind::Board, "Q1")));
    assert_eq!(is, [old[1].clone(), old[2].clone(), old[2].clone()]);
}

#[test]
fn a_symbol_follows_its_library_in_what_wasnt_changed_on_the_sheet() {
    let mut project = open(&NIGHT);
    let was = part(&project, Kind::Sheet, "R1");
    let changes = [
        ("\"Value\" \"R\"", "\"Value\" \"Resistor\""),
        ("\"Datasheet\" \"\"", "\"Datasheet\" \"https://example.com/r\""),
        ("(in_bom yes)", "(in_bom no)"),
        ("(length 1.27)", "(length 2.54)"),
    ];
    let new = corrected(Kind::Sheet, "lamp:R", &changes);
    let only = HashSet::from([id(&was)]);
    let it = one(compare(&project, &|_, _| Ok(new.clone()), Some(&only)));
    assert_eq!(
        it.differs.changes,
        ["Pins 1 and 2 have another look.", "It says something else in Value and Datasheet.", "It has other rules for the parts list, the board or the simulation."]
    );
    assert_eq!(it.differs.fields, ["Value", "Footprint", "Description"]);
    assert_eq!(bring(&mut project, &[id(&was)], |n| now(n, &new), &Take::default()), Ok(1));
    let is = part(&project, Kind::Sheet, "R1");
    let (old, new_fields) = (fields(&was), fields(&is));
    assert_eq!(new_fields["Datasheet"], "https://example.com/r");
    for name in ["Reference", "Value", "Footprint", "Maker", "Power"] {
        assert_eq!(new_fields[name], old[name], "{name}");
    }
    assert!(is.contains("(in_bom no)") && lists(&is, "at") == lists(&was, "at") && lists(&is, "instances") == lists(&was, "instances"));
    assert!(one(compare(&project, &|_, _| Ok(new.clone()), Some(&only))).differs.changes.is_empty());
    // Now the value of the library is wanted too.
    let newer = new.replace("(length 2.54)", "(length 1.27)");
    bring(&mut project, &[id(&was)], |n| now(n, &newer), &Take { fields: vec!["Value".into()], looks: false }).unwrap();
    assert_eq!(fields(&part(&project, Kind::Sheet, "R1"))["Value"], "Resistor");
}

/// Of the grounds on one sheet only the first.
#[test]
fn one_symbol_can_be_updated_and_the_others_later() {
    let mut project = open(&NIGHT);
    let new = corrected(Kind::Sheet, "lamp:GND", &[("(type none)", "(type outline)")]);
    let sheet = examples().join(NIGHT[0]);
    let copies = |p: &Project| -> Vec<String> {
        let pieces = p.file(&sheet).unwrap().pieces().iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let all = pieces.iter().find(|t| t.trim_start().starts_with("(lib_symbols")).unwrap();
        parse(all).unwrap().all("symbol").map(|s| s.atom(1).unwrap().value().into_owned()).filter(|n| n.contains("GND")).collect()
    };
    let grounds = ["#PWR01", "#PWR02", "#PWR03", "#PWR04"].map(|r| id(&part(&project, Kind::Sheet, r)));
    let at = |_: Kind, name: &str| if name == "lamp:GND" { Ok(new.clone()) } else { library(Kind::Sheet, name) };
    bring(&mut project, &grounds[..1], |n| now(n, &new), &Take::default()).unwrap();
    assert_eq!(copies(&project), ["GND_1", "lamp:GND"]);
    assert!(part(&project, Kind::Sheet, "#PWR01").contains("(lib_name \"GND_1\")"));
    // They are two rows then, one of them without a difference.
    let of = |p: &Project| compare(p, &at, None).into_iter().filter(|c| c.name == "lamp:GND").map(|c| (c.ids.len(), c.differs.changes.len())).collect::<HashSet<_>>();
    assert!(of(&project).contains(&(1, 0)) && of(&project).iter().any(|(_, n)| *n > 0), "{:?}", of(&project));
    bring(&mut project, &grounds, |n| now(n, &new), &Take::default()).unwrap();
    assert_eq!(copies(&project), ["lamp:GND"]);
    assert!(!part(&project, Kind::Sheet, "#PWR01").contains("lib_name"));
}

#[test]
fn a_unit_that_is_no_longer_there_is_refused() {
    let mut project = open(&NIGHT);
    let mut draft = Draft::read(&library(Kind::Sheet, "lamp:BUF2").unwrap()).unwrap();
    draft.items.retain(|i| i.unit < 3);
    draft.units.retain(|u| u.unit < 3);
    let new = draft.text().unwrap().to_string();
    let before = project.file(&examples().join(NIGHT[0])).unwrap().to_string();
    let all: Vec<String> =
        project.file(&examples().join(NIGHT[0])).unwrap().pieces().iter().filter(|p| p.contains("\"Reference\" \"U1\"") && p.contains("(lib_id")).map(|p| id(p)).collect();
    assert_eq!(all.len(), 3);
    let at = |_: Kind, _: &str| Ok(new.clone());
    assert_eq!(one(compare(&project, &at, Some(&HashSet::from_iter(all.clone())))).problem.as_deref(), Some("U1 is unit 3, and lamp:BUF2 has only 2."));
    assert_eq!(bring(&mut project, &all, |n| now(n, &new), &Take::default()), Err("U1 is unit 3, and lamp:BUF2 has only 2.".into()));
    assert_eq!(project.file(&examples().join(NIGHT[0])).unwrap().to_string(), before);
}

#[test]
fn a_footprint_is_swapped_for_another_and_keeps_its_connections() {
    let mut project = open(&NIGHT);
    let was = part(&project, Kind::Board, "R1");
    let other =
        New { name: "lamp:LED_Trapezoid".into(), text: library(Kind::Board, "lamp:LED_Trapezoid").unwrap(), swap: true, was: Some(library(Kind::Board, "lamp:R_1206").unwrap()) };
    bring(&mut project, &[id(&was)], |_| other.clone(), &Take::default()).unwrap();
    let is = part(&project, Kind::Board, "R1");
    assert!(is.trim_start().starts_with("(footprint \"lamp:LED_Trapezoid\""));
    for name in ["at", "uuid", "layer", "path"] {
        assert_eq!(lists(&is, name), lists(&was, name), "{name}");
    }
    assert_eq!(fields(&is), fields(&was));
    let nets = |piece: &str| lists(piece, "pad").iter().map(|p| (parse(p).unwrap().atom(1).unwrap().value().into_owned(), lists(p, "net"))).collect::<Vec<_>>();
    assert_eq!(nets(&is), nets(&was));
    assert!(one(compare(&project, &library, Some(&HashSet::from([id(&was)])))).differs.changes.is_empty());
}

#[test]
fn a_symbol_is_swapped_so_that_its_pins_stay_where_the_wires_are() {
    let mut project = open(&NIGHT);
    for (reference, turned) in [("R1", false), ("J1", true)] {
        let was = part(&project, Kind::Sheet, reference);
        let name = parse(&was).unwrap().get("lib_id").unwrap().atom(1).unwrap().value().into_owned();
        // The same one drawn somewhere else, with a field that only this one had.
        let mut draft = Draft::read(&library(Kind::Sheet, &name).unwrap()).unwrap();
        draft.name = "Other".into();
        draft.items.iter_mut().flat_map(|i| i.points.iter_mut()).for_each(|p| *p = [p[0] + 2.54, p[1] - 5.08]);
        let other = New { name: "lamp:Other".into(), text: draft.text().unwrap().to_string(), swap: true, was: Some(library(Kind::Sheet, &name).unwrap()) };
        bring(&mut project, &[id(&was)], |_| other.clone(), &Take::default()).unwrap();
        let is = part(&project, Kind::Sheet, reference);
        let place = |piece: &str| [1, 2].map(|n| parse(piece).unwrap().get("at").unwrap().atom(n).unwrap().text.parse::<f64>().unwrap());
        let ([a, b], [c, d]) = (place(&was), place(&is));
        // J1 is mirrored from side to side.
        let wanted = if turned { [2.54, 5.08] } else { [-2.54, 5.08] };
        // A library counts upwards, and a sheet downwards.
        assert!((c - a - wanted[0]).abs() < 1e-6 && (d - b).abs() > 5.0 && ((d - b).abs() - wanted[1]).abs() < 1e-6, "{reference}: {:?}", [c - a, d - b]);
        assert!(is.contains("(lib_id \"lamp:Other\")") && !is.contains("lib_name"));
        assert_eq!(fields(&is), fields(&was));
    }
}

#[test]
fn what_another_part_wouldnt_be_connected_to_is_said_before() {
    let project = open(&NIGHT);
    let said = |kind: Kind, reference: &str, name: &str| {
        let new = New { name: name.into(), text: library(kind, name).unwrap(), swap: true, was: None };
        kicad::loses(&project, &[id(&part(&project, kind, reference))], &new).unwrap()
    };
    assert_eq!(said(Kind::Board, "R1", "lamp:LED_Trapezoid"), [""; 0]);
    assert_eq!(said(Kind::Board, "Q1", "lamp:R_1206"), ["R_1206 has no pad 3, which is on /Left/DRAIN."]);
    assert_eq!(said(Kind::Sheet, "C1", "lamp:C"), [""; 0]);
    assert_eq!(said(Kind::Sheet, "J1", "lamp:GND"), ["GND has no pins 2 and 3."]);
    assert_eq!(said(Kind::Sheet, "C1", "lamp:NMOS"), ["Pins 1 and 2 are somewhere else, where their wires don't end."]);
}

#[test]
fn fields_of_the_part_that_was_there_go_with_it() {
    let mut project = open(&NIGHT);
    let was = part(&project, Kind::Sheet, "C1");
    // It says where to buy it, as its library does. The voltage is the design's own.
    let field = |said: &str| {
        format!("(property \"Shop\" \"{said}\" (at 0 0 0) (show_name no) (do_not_autoplace no) (hide yes) (effects (font (size 1.27 1.27))))\n\t\t(property \"Value\"")
    };
    let old = library(Kind::Sheet, "lamp:C").unwrap().replacen("(property \"Value\"", &field("shop/c"), 1);
    bring(&mut project, &[id(&was)], |n| now(n, &old), &Take::default()).unwrap();
    assert_eq!(fields(&part(&project, Kind::Sheet, "C1"))["Shop"], "shop/c");
    for (new, wanted) in [(field("shop/r"), Some("shop/r")), ("(property \"Value\"".into(), None)] {
        let text = library(Kind::Sheet, "lamp:R").unwrap().replacen("(property \"Value\"", &new, 1);
        let other = New { name: "lamp:R".into(), text, swap: true, was: None };
        bring(&mut project, &[id(&was)], |_| other.clone(), &Take::default()).unwrap();
        let is = fields(&part(&project, Kind::Sheet, "C1"));
        assert_eq!((is.get("Shop").map(|s| &**s), &*is["Voltage"], &*is["Value"]), (wanted, "25 V", "10u"));
        project.undo();
    }
}

#[test]
fn a_footprint_only_goes_if_the_other_symbol_has_one() {
    let filters = "(property \"ki_fp_filters\" \"CP_*\" (at 0 0 0) (hide yes) (effects (font (size 1.27 1.27))))\n\t\t(property \"Value\"";
    for (other, wanted) in [("", "lamp:C_1206"), ("lamp:CP_Radial", "lamp:CP_Radial")] {
        let mut project = open(&NIGHT);
        let was = part(&project, Kind::Sheet, "C1");
        assert_eq!(fields(&was)["Footprint"], "lamp:C_1206");
        let mut draft = Draft::read(&library(Kind::Sheet, "lamp:C").unwrap().replacen("(property \"Value\"", filters, 1)).unwrap();
        draft.fields.iter_mut().find(|f| f.name == "Footprint").unwrap().said = other.into();
        let new = New { name: "lamp:CP".into(), text: draft.text().unwrap().to_string(), swap: true, was: library(Kind::Sheet, "lamp:C").ok() };
        bring(&mut project, &[id(&was)], |_| new.clone(), &Take::default()).unwrap();
        assert_eq!(fields(&part(&project, Kind::Sheet, "C1"))["Footprint"], wanted);
    }
}

#[test]
fn a_difference_can_be_drawn() {
    let project = open(&NIGHT);
    let new = corrected(Kind::Board, "lamp:C_1206", &[("(start -2.4 -1.2)", "(start -2.6 -1.2)")]);
    let it = overlay(&project, &id(&part(&project, Kind::Board, "C1")), &|_, _| Ok(new.clone()), None).unwrap();
    assert_eq!([&it.same, &it.here, &it.there].map(|t| (t.matches("(pad ").count(), t.matches("(fp_line").count())), [(2, 7), (0, 1), (0, 1)]);
    // At home also if it is turned and on the back.
    assert!(it.here.contains("(start -2.4 -1.2)") && it.there.contains("(start -2.6 -1.2)") && it.same.contains("F.Cu"));
    let mut draft = Draft::read(&library(Kind::Sheet, "lamp:BUF2").unwrap()).unwrap();
    draft.items.iter_mut().find(|i| i.unit == 2 && i.kind == "pin").unwrap().name = "NEW".into();
    let new = draft.text().unwrap().to_string();
    let it = overlay(&project, &id(&part(&project, Kind::Sheet, "U1")), &|_, _| Ok(new.clone()), None).unwrap();
    assert_eq!((it.unit, it.units, it.others), (2, 3, vec![2]));
    assert!(it.there.contains("\"NEW\"") && !it.same.contains("\"NEW\"") && !it.here.contains("\"NEW\""));
}

#[test]
fn a_part_that_isnt_in_its_library_says_so() {
    let mut project = open(&NIGHT);
    let none = |_: Kind, name: &str| Err(format!("There is no {name}."));
    let all = compare(&project, &none, None);
    assert!(all.iter().all(|c| c.problem.as_deref() == Some(&*format!("There is no {}.", c.name)) && c.differs.changes.is_empty()));
    let gone = bring(&mut project, &["no such part".into()], |n| now(n, ""), &Take::default());
    assert_eq!(gone, Err("What was to be changed is no longer there.".into()));
}
