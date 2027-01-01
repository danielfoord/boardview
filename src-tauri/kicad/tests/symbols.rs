//! Editing symbols. That KiCad would write the same is for the referee to say.

use kicad::{Draft, File, Item, Kind, Other, PinRow, Project, boxed, complaints, copy_of, count_of, library_of, parse, pins_in, put_symbol, redraw, remove_symbol};
use std::path::{Path, PathBuf};

const LIBRARY: &str = r#"(kicad_symbol_lib
	(version 20251024)
	(generator "kicad_symbol_editor")
	(generator_version "10.0")
	(symbol "GATE"
		(pin_names
			(offset 0)
		)
		(exclude_from_sim no)
		(in_bom yes)
		(on_board yes)
		(in_pos_files yes)
		(duplicate_pin_numbers_are_jumpers no)
		(property "Reference" "U"
			(at 0 5.08 0)
			(show_name no)
			(do_not_autoplace no)
			(effects
				(font
					(size 1.27 1.27)
				)
			)
		)
		(property "Value" "GATE"
			(at 0 -5.08 0)
			(show_name no)
			(do_not_autoplace no)
			(effects
				(font
					(size 1.27 1.27)
				)
			)
		)
		(symbol "GATE_1_1"
			(rectangle
				(start -2.54 2.54)
				(end 2.54 -2.54)
				(stroke
					(width 0.254)
					(type default)
				)
				(fill
					(type background)
				)
			)
			(pin input line
				(at -5.08 0 0)
				(length 2.54)
				(name "A"
					(effects
						(font
							(size 1.27 1.27)
						)
					)
				)
				(number "1"
					(effects
						(font
							(size 1.27 1.27)
						)
					)
				)
				(something_new 7)
			)
		)
		(embedded_fonts no)
	)
	(symbol "GATE2"
		(extends "GATE")
		(property "Value" "GATE2"
			(at 0 -5.08 0)
			(show_name no)
			(do_not_autoplace no)
			(effects
				(font
					(size 1.27 1.27)
				)
			)
		)
		(embedded_fonts no)
	)
)
"#;

fn library() -> (Project, PathBuf) {
    let path = PathBuf::from("/lamp/parts.kicad_sym");
    let mut project = Project::default();
    project.open(&path, File::read(Kind::Symbols, LIBRARY.into()).unwrap());
    (project, path)
}
fn names(project: &Project, path: &Path) -> Vec<String> {
    kicad::symbols([project.file(path).unwrap()]).into_iter().map(|s| s.name).collect()
}
fn symbol(project: &Project, path: &Path, name: &str) -> Draft {
    project.file(path).unwrap().pieces().iter().filter(|p| p.contains("(symbol")).map(|p| Draft::read(p).unwrap()).find(|d| d.name == name).unwrap()
}
fn pin(number: &str, name: &str, at: [f64; 2]) -> Item {
    Item {
        kind: "pin".into(),
        unit: 1,
        style: 1,
        points: vec![at],
        length: 2.54,
        number: number.into(),
        name: name.into(),
        does: "output".into(),
        shape: "line".into(),
        size: 1.27,
        number_size: 1.27,
        ..Item::default()
    }
}

#[test]
fn only_what_was_changed_is_another_and_what_is_unknown_stays() {
    let (mut project, path) = library();
    let mut gate = symbol(&project, &path, "GATE");
    assert_eq!((gate.names_offset, gate.in_bom, gate.fields.len(), gate.items.len()), (0.0, Some(true), 2, 2));
    // Down is positive here.
    assert_eq!((gate.fields[0].points[0], gate.items[0].points.clone()), ([0.0, -5.08], vec![[-2.54, -2.54], [2.54, 2.54]]));
    project.change("same", |w| put_symbol(w, &path, Some("GATE"), &gate)).unwrap();
    assert_eq!(project.file(&path).unwrap().to_string(), LIBRARY);

    let pin = &mut gate.items[1];
    (pin.points[0][1], pin.name, pin.hidden) = (-1.27, "~{A}".into(), true);
    pin.others = vec![Other { name: "CLK".into(), does: "input".into(), shape: "clock".into() }];
    (gate.fields[1].bold, gate.fields[1].justify) = (true, "left".into());
    project.change("pin", |w| put_symbol(w, &path, Some("GATE"), &gate)).unwrap();
    let now = project.file(&path).unwrap().to_string();
    let changed: Vec<_> = now.lines().filter(|l| !LIBRARY.lines().any(|o| o == *l)).map(str::trim).collect();
    assert_eq!(changed, ["(bold yes)", "(justify left)", "(at -5.08 1.27 0)", "(hide yes)", "(name \"~{A}\"", "(alternate \"CLK\" input clock)"]);
    assert!(now.contains("(something_new 7)"));
}

#[test]
fn a_new_symbol_goes_where_kicad_has_it_and_those_drawn_as_another_follow_its_name() {
    let (mut project, path) = library();
    let mut new = Draft::new("DIODE");
    new.items.push(pin("1", "K", [-5.08, 0.0]));
    project.change("new", |w| put_symbol(w, &path, None, &new)).unwrap();
    assert_eq!(names(&project, &path), ["DIODE", "GATE", "GATE2"]);
    // One that is drawn as another comes after all that aren't.
    let child = Draft { name: "AND".into(), like: Some("DIODE".into()), fields: new.fields.clone(), ..Draft::default() };
    project.change("child", |w| put_symbol(w, &path, None, &child)).unwrap();
    assert_eq!(names(&project, &path), ["DIODE", "GATE", "AND", "GATE2"]);

    let mut gate = symbol(&project, &path, "GATE");
    gate.name = "ZGATE".into();
    project.change("name", |w| put_symbol(w, &path, Some("GATE"), &gate)).unwrap();
    assert_eq!(names(&project, &path), ["DIODE", "ZGATE", "AND", "GATE2"]);
    assert_eq!(symbol(&project, &path, "GATE2").like.as_deref(), Some("ZGATE"));
    assert!(project.file(&path).unwrap().to_string().contains("(symbol \"ZGATE_1_1\""));

    let why = |project: &mut Project, was: Option<&str>, d: &Draft| project.change("x", |w| put_symbol(w, &path, was, d)).unwrap_err().to_string();
    assert_eq!(why(&mut project, None, &gate), "There is a symbol called ZGATE in that library already.");
    assert_eq!(why(&mut project, None, &Draft::new("a/b")), "A name can't have one of : / \\ \" < > | * ? in it.");
    gate.like = Some("GATE2".into());
    assert_eq!(why(&mut project, Some("ZGATE"), &gate), "A symbol can't be drawn as itself.");
    assert_eq!(project.change("x", |w| remove_symbol(w, &path, "ZGATE")).unwrap_err().to_string(), "GATE2 is drawn as it.");
    project.change("x", |w| remove_symbol(w, &path, "GATE2")).unwrap();
    project.change("x", |w| remove_symbol(w, &path, "ZGATE")).unwrap();
    assert_eq!(names(&project, &path), ["DIODE", "AND"]);
}

#[test]
fn a_chip_with_48_pins_is_made_from_its_table() {
    let name = |n: usize| match n {
        1 => "VBAT".into(),
        7 => "NRST".into(),
        24 | 36 | 48 => format!("VDD_{}", n / 12),
        23 | 35 | 47 => format!("VSS_{}", n / 12),
        n if n < 20 => format!("PA{}", n - 2),
        n => format!("PB{}", n - 20),
    };
    let does = |n: usize| match n {
        1 | 23 | 24 | 35 | 36 | 47 | 48 => "S",
        7 => "I",
        _ => "I/O",
    };
    let text: String = std::iter::once("Pin\tName\tType\n".to_string()).chain((1..=48).map(|n| format!("{n}\t{}\t{}\n", name(n), does(n)))).collect();
    let table = pins_in(&text);
    assert_eq!((table.rows.len(), table.notes.len()), (48, 0));
    let chip = boxed(&Draft::new("CHIP"), &table.rows);
    assert_eq!(complaints(&chip), []);
    let side = |angle: f64| {
        let mut all: Vec<&Item> = chip.items.iter().filter(|i| i.kind == "pin" && i.angle == angle).collect();
        all.sort_by(|a, b| a.points[0].partial_cmp(&b.points[0]).unwrap());
        all.iter().map(|p| p.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!((side(270.0), side(90.0)), (vec!["VBAT".into(), "VDD_2".into(), "VDD_3".into(), "VDD_4".to_string()], vec!["VSS_1".into(), "VSS_2".into(), "VSS_3".to_string()]));
    let left = side(0.0);
    assert_eq!((left.len() + side(180.0).len(), &*left[0], &*left[1]), (41, "NRST", "PA0"));
    // All ends are on KiCad's grid of 2.54 mm, and the pins end at the body.
    let [[x, y], [u, v]] = chip.items.iter().find(|i| i.kind == "rectangle").unwrap().points[..] else { panic!() };
    for p in chip.items.iter().filter(|i| i.kind == "pin") {
        let [a, b] = p.points[0];
        assert!([a, b].iter().all(|v| (v / 2.54 - (v / 2.54).round()).abs() < 1e-9), "{a} {b}");
        let [c, d] = [[a + p.length, b], [a, b - p.length], [a - p.length, b], [a, b + p.length]][(p.angle / 90.0) as usize];
        let on = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(((on(c, x) || on(c, u)) && d > y && d < v) || ((on(d, y) || on(d, v)) && c > x && c < u), "{} at {a} {b}", p.name);
    }
    // Made again from another table, a pin keeps what that doesn't say.
    let mut again = chip.clone();
    again.items.iter_mut().find(|i| i.number == "7").unwrap().others = vec![Other { name: "BOOT".into(), does: "input".into(), shape: "line".into() }];
    let rows: Vec<PinRow> = table.rows.iter().map(|r| PinRow { side: "right".into(), ..r.clone() }).collect();
    let again = boxed(&again, &rows);
    assert!(again.items.iter().filter(|i| i.kind == "pin").all(|p| p.angle == 180.0));
    assert_eq!(again.items.iter().find(|i| i.number == "7").unwrap().others.len(), 1);
}

#[test]
fn what_is_probably_wrong_with_a_symbol_is_said() {
    let mut it = Draft::new("X");
    it.items = vec![pin("1", "A", [0.0, 0.0]), pin("1", "B", [2.54, 0.0]), pin("", "C", [5.08, 1.0]), Item { does: "unspecified".into(), ..pin("3", "D", [0.0, 0.0]) }];
    let said: Vec<_> = complaints(&it).into_iter().map(|c| (c.what, c.items)).collect();
    let wanted = [
        ("Two pins have the number 1.", vec![0, 1]),
        ("Pin “C” has no number.", vec![2]),
        ("Pin 3 has no type.", vec![3]),
        ("Pin “C” is off the grid of 1.27 mm, and wires won't meet it.", vec![2]),
        ("Pins 1 and 3 are in the same place.", vec![0, 3]),
    ];
    assert_eq!(said, wanted.map(|(s, i)| (s.to_string(), i)));
    it.jumpers = Some(true);
    it.items.truncate(2);
    assert_eq!(complaints(&it), []);
}

/// The example, where two sheets have the same ground.
#[test]
fn a_symbol_is_changed_in_the_schematic_alone_or_with_its_library() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/night-light").canonicalize().unwrap();
    let mut project = Project::default();
    let [top, channel] = ["night-light.kicad_sch", "channel.kicad_sch"].map(|name| dir.join(name));
    for path in [&top, &channel] {
        project.open(path, File::read(Kind::Sheet, std::fs::read_to_string(path).unwrap()).unwrap());
    }
    let grounds = |project: &Project, path: &Path| -> Vec<(String, String)> {
        let all = project.file(path).unwrap().pieces().iter().filter_map(|p| parse(p).ok()).filter(|l| l.name() == "symbol");
        let of = |l: &kicad::List, name: &str| l.get(name).and_then(|l| l.atom(1)).map(|a| a.value().into_owned()).unwrap_or_default();
        all.filter(|l| of(l, "lib_id").ends_with(":GND")).map(|l| (of(&l, "uuid"), of(&l, "lib_id"))).collect()
    };
    let (here, there) = (grounds(&project, &top), grounds(&project, &channel));
    let (first, all) = ((&top, &*here[0].0), here.len() + there.len());
    let (key, copy) = copy_of(&project, first.0, first.1).unwrap();
    assert_eq!((key.as_str(), library_of(&project, first.0, first.1).as_deref(), count_of(&project, &copy)), (&*here[0].1, Some(&*here[0].1), all));

    let mut new = Draft::read(&copy).unwrap();
    new.items.push(pin("3", "SHIELD", [5.08, 0.0]));
    let mut n = 0;
    let mut id = || {
        n += 1;
        format!("00000000-0000-4000-9000-{n:012}")
    };
    let before = project.file(&top).unwrap().to_string();
    project.change("GND", |w| redraw(w, &copy, &new, None, &mut id).map(|n| assert_eq!(n, all))).unwrap();
    for path in [&top, &channel] {
        let now = project.file(path).unwrap().to_string();
        assert_eq!(now.matches("\"SHIELD\"").count(), 1, "one copy for each sheet");
        for l in project
            .file(path)
            .unwrap()
            .pieces()
            .iter()
            .filter_map(|p| parse(p).ok())
            .filter(|l| l.name() == "symbol" && l.get("lib_id").is_some_and(|i| i.atom(1).unwrap().value() == key))
        {
            assert_eq!(l.all("pin").map(|p| p.atom(1).unwrap().value().into_owned()).collect::<Vec<_>>(), ["1", "3"]);
        }
    }
    project.undo();
    assert_eq!(project.file(&top).unwrap().to_string(), before);

    // From another library from now on. The first sheet has one of that name already, which stays as it is.
    let mut taken = Draft::read(&copy).unwrap();
    (taken.name, taken.numbers_hidden) = ("mine:GND".into(), !taken.numbers_hidden);
    let at = project.file(&top).unwrap().pieces().iter().position(|p| p.contains("(lib_symbols")).unwrap();
    let with = project.file(&top).unwrap().pieces()[at].replacen("(lib_symbols", &format!("(lib_symbols{}", &*taken.text().unwrap()), 1);
    project.change("taken", |w| w.replace(&top, at..at + 1, vec![kicad::Text::from(with)])).unwrap();
    new.name = "GND".into();
    project.change("GND", |w| redraw(w, &copy, &new, Some("mine"), &mut id).map(|_| ())).unwrap();
    assert!(grounds(&project, &top).iter().chain(&grounds(&project, &channel)).all(|(_, lib)| lib == "mine:GND"));
    let (key, _) = copy_of(&project, &top, first.1).unwrap();
    assert_eq!((&*key, &*copy_of(&project, &channel, &there[0].0).unwrap().0), ("GND_1", "mine:GND"));
    assert!(project.file(&top).unwrap().to_string().contains("(symbol \"GND_1_1_1\""));
}
