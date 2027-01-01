//! What is more than a place and an angle to turn and to flip: pads that have other copper on each layer, pictures, tables,
//! barcodes, dimensions, and tracks with a tuned length. KiCad wrote `turned.kicad_pcb`, and the referee has it turn and
//! flip that board too. What is expected here is what it wrote then.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use kicad::{Act, File, Kind, New, Project, Step, Take, act, compare, parse, update};
use std::io::Cursor;
use std::path::{Path, PathBuf};

const A: &str = "00000000-0000-4000-8000-000000000101";
const B: &str = "00000000-0000-4000-8000-000000000102";
const TRACKS: [&str; 2] = ["00000000-0000-4000-8000-000000000201", "00000000-0000-4000-8000-000000000202"];
const TUNED: &str = "00000000-0000-4000-8000-000000000203";
const ABOUT: [f64; 2] = [100.0, 100.0];
const FLIP: Step = Step::Mirror { about: ABOUT, down: false };
fn turn(by: f64) -> Step {
    Step::Turn { about: ABOUT, by }
}

fn open(name: &str, text: &str) -> (Project, PathBuf) {
    let path = PathBuf::from("/made").join(name);
    let mut project = Project::default();
    project.open(&path, File::read(Kind::of(path.extension().unwrap().to_str().unwrap()).unwrap(), text.to_string()).unwrap());
    (project, path)
}
fn board() -> (Project, PathBuf) {
    open("turned.kicad_pcb", include_str!("turned.kicad_pcb"))
}
fn go(project: &mut Project, path: &Path, ids: &[String], steps: &[Step]) {
    project.change("place", |w| act(w, path, &[Act::Place { ids: ids.into(), steps: steps.into() }])).unwrap();
}
/// The ids of everything of a kind that is on the board itself.
fn all(project: &Project, path: &Path, kind: &str) -> Vec<String> {
    let id = |p: &str| parse(p).ok().filter(|l| l.name() == kind)?.get("uuid")?.atom(1).map(|a| a.value().into_owned());
    project.file(path).unwrap().pieces().iter().filter_map(|p| id(p)).collect()
}
/// A piece on one line.
fn piece(project: &Project, path: &Path, id: &str) -> String {
    let own = |p: &str| parse(p).is_ok_and(|l| l.get("uuid").and_then(|u| u.atom(1)).is_some_and(|a| a.value() == id));
    plain(project.file(path).unwrap().pieces().iter().find(|p| own(p)).unwrap())
}
fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").replace(" )", ")")
}
/// What is in a piece, by its name, each on one line.
fn inside(piece: &str, names: &[&str]) -> Vec<String> {
    let list = parse(piece).unwrap();
    let mut found = vec![&list];
    for name in names {
        found = found.into_iter().flat_map(|l| l.all(name)).collect();
    }
    found.iter().map(|l| piece[l.at.clone()].to_string()).collect()
}
fn pad(footprint: &str, number: &str) -> String {
    inside(footprint, &["pad"]).into_iter().find(|p| p.starts_with(&format!("(pad \"{number}\""))).unwrap()
}
/// The pixels of a picture in a piece.
fn pixels(piece: &str) -> image::RgbaImage {
    let data = inside(piece, &["data"]).concat();
    image::load_from_memory(&STANDARD.decode(data.split('"').skip(1).step_by(2).collect::<String>()).unwrap()).unwrap().to_rgba8()
}

#[test]
fn what_is_on_the_front_of_a_pad_and_on_its_back_change_places() {
    let (mut project, path) = board();
    go(&mut project, &path, &[A.into()], &[FLIP]);
    let a = piece(&project, &path, A);
    let five = pad(&a, "5");
    assert!(five.starts_with("(pad \"5\" thru_hole oval (at 5 -9 90) (size 3.4 1.8) (drill oval 1.4 0.8 (offset 0.4 0.3)) "), "{five}");
    let layers = inside(&five, &["padstack", "layer"]);
    assert_eq!(layers[0], "(layer \"Inner\" (shape circle) (size 1.7 1.7))");
    assert!(layers[1].starts_with("(layer \"B.Cu\" (shape roundrect) (size 3.4 1.8) (roundrect_rratio 0.2) (chamfer_ratio 0.3) (chamfer bottom_left)"), "{}", layers[1]);
    // The layers inside change places too, and what is drawn on one is upside down then.
    let four = pad(&a, "4");
    assert!(four.contains("thru_hole custom") && four.contains("(options (clearance outline) (anchor circle))") && four.contains("(xy 0 2) (xy 1.6 -1) (xy -1.6 -1)"), "{four}");
    let layers = inside(&four, &["padstack", "layer"]);
    assert!(layers[0].starts_with("(layer \"In1.Cu\" (shape trapezoid)") && layers[0].contains("(rect_delta 0 -0.6)"), "{}", layers[0]);
    assert_eq!(layers[1], "(layer \"In2.Cu\" (shape oval) (size 2.6 1.6))");
    assert!(layers[2].starts_with("(layer \"B.Cu\" (shape circle) (size 2.4 2.4)"), "{}", layers[2]);
}

#[test]
fn a_part_that_is_flipped_twice_is_as_it_was() {
    let (mut project, path) = board();
    for id in [A, B] {
        let was = piece(&project, &path, id);
        go(&mut project, &path, &[id.into()], &[FLIP, FLIP]);
        let is = piece(&project, &path, id);
        // What a pad says of its offset and its zones without anything there to say is written out once it was on the back.
        let pads = |p: &str| inside(p, &["pad"]).iter().map(|p| p.replace("(offset 0 0)", "").replace("(zone_connect -1)", "").replace(' ', "")).collect::<Vec<_>>();
        assert_eq!(pads(&is), pads(&was));
        let cells = |p: &str| inside(p, &["table", "cells", "table_cell"]).iter().map(|c| inside(c, &["pts"]).concat() + &inside(c, &["start"]).concat()).collect::<Vec<_>>();
        assert_eq!(cells(&is), cells(&was));
        assert_eq!(inside(&is, &["barcode", "at"]), inside(&was, &["barcode", "at"]));
        for (is, was) in inside(&is, &["image"]).iter().zip(inside(&was, &["image"])) {
            assert_eq!((inside(is, &["at"]), pixels(is)), (inside(&was, &["at"]), pixels(&was)));
        }
    }
}

/// KiCad keeps the places of these in a footprint as they are on the board.
#[test]
fn a_picture_and_a_barcode_go_where_their_part_goes() {
    let (mut project, path) = board();
    let was = piece(&project, &path, B);
    go(&mut project, &path, &[B.into()], &[Step::Move([10.0, -5.0])]);
    let is = piece(&project, &path, B);
    assert_eq!((inside(&was, &["image", "at"]), inside(&is, &["image", "at"])), (vec!["(at 118 90)".into()], vec!["(at 128 85)".to_string()]));
    assert_eq!((inside(&was, &["barcode", "at"]), inside(&is, &["barcode", "at"])), (vec!["(at 125 95 0)".into()], vec!["(at 135 90 0)".to_string()]));
    go(&mut project, &path, &[B.into()], &[Step::Move([-10.0, 5.0]), turn(90.0)]);
    let is = piece(&project, &path, B);
    assert_eq!((inside(&is, &["image", "at"]), inside(&is, &["barcode", "at"])), (vec!["(at 90 82)".to_string()], vec!["(at 95 75 90)".to_string()]));
    let (was, is) = (pixels(&inside(&was, &["image"])[0]), pixels(&inside(&is, &["image"])[0]));
    assert_eq!(is, image::imageops::rotate270(&was));
}

#[test]
fn a_picture_is_turned_by_quarters_and_mirrored_on_the_back() {
    let (mut project, path) = board();
    let id = all(&project, &path, "image");
    let was = pixels(&piece(&project, &path, &id[0]));
    go(&mut project, &path, &id, &[FLIP]);
    let is = piece(&project, &path, &id[0]);
    assert!(is.contains("(layer \"B."), "{}", &is[..200]);
    assert_eq!(pixels(&is), image::imageops::flip_horizontal(&was));
    // By anything else only its place changes, as in KiCad.
    go(&mut project, &path, &id, &[turn(37.5)]);
    assert_eq!(pixels(&piece(&project, &path, &id[0])), image::imageops::flip_horizontal(&was));
}

#[test]
fn a_table_can_be_at_any_angle_and_is_read_from_its_first_column_on_the_back_too() {
    let (mut project, path) = board();
    let table = all(&project, &path, "table").into_iter().find(|id| !piece(&project, &path, id).contains("(angle 90)")).unwrap();
    let was = piece(&project, &path, &table);
    let words = |p: &str| inside(p, &["cells", "table_cell"]).iter().map(|c| c.split('"').nth(1).unwrap().to_string()).collect::<Vec<_>>();
    let widths = |p: &str| inside(p, &["column_widths"]).concat().trim_matches(['(', ')']).split(' ').skip(1).map(String::from).collect::<Vec<_>>();
    go(&mut project, &path, std::slice::from_ref(&table), &[turn(37.5)]);
    let is = piece(&project, &path, &table);
    assert!(inside(&is, &["cells", "table_cell"]).iter().all(|c| c.contains("(pts (xy ") && c.contains("(angle 37.5)")), "{is}");
    assert_eq!(words(&is), words(&was));
    project.undo();
    go(&mut project, &path, std::slice::from_ref(&table), &[FLIP]);
    let is = piece(&project, &path, &table);
    assert_eq!(widths(&is), widths(&was).into_iter().rev().collect::<Vec<_>>());
    let rows = |p: &str| words(p).chunks(widths(p).len()).map(|r| r.to_vec()).collect::<Vec<_>>();
    let (is, was) = (rows(&is), rows(&was));
    for row in [0, 1, 2, 4] {
        assert_eq!(is[row], was[row].iter().rev().cloned().collect::<Vec<_>>());
    }
    // The first of cells that are merged says what is in them.
    assert_eq!((was[3].as_slice(), is[3].as_slice()), (&["", "round", ""].map(String::from)[..], &["round", "", ""].map(String::from)[..]));
}

#[test]
fn a_level_dimension_measures_something_else_once_it_is_turned() {
    let (mut project, path) = board();
    let ids = all(&project, &path, "dimension");
    let said = |project: &Project| ids.iter().map(|id| inside(&piece(project, &path, id), &["gr_text"]).concat().split('"').nth(1).unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(said(&project), ["a 1.181 in b", "a 472.4 (mils) b", "a 12.00 b", "a 30.0000 mm b"]);
    go(&mut project, &path, &ids, &[turn(37.5)]);
    assert_eq!(said(&project), ["a 1.225 in b", "a 344.2 (mils) b", "a 8.74 b", "a 31.1057 mm b"]);
    // By a right angle it measures the same the other way.
    project.undo();
    go(&mut project, &path, &ids, &[turn(90.0)]);
    assert_eq!(said(&project), ["a 1.181 in b", "a 472.4 (mils) b", "a 12.00 b", "a 30.0000 mm b"]);
}

/// The page shows the tracks only, and asks for those.
#[test]
fn how_a_track_is_tuned_goes_where_the_track_goes() {
    let (mut project, path) = board();
    let ids = TRACKS.map(String::from);
    go(&mut project, &path, &ids, &[Step::Move([1.0, 2.0])]);
    let is = piece(&project, &path, TUNED);
    assert!(is.contains("(base_line (pts (xy 61 62) (xy 65 62)))") && is.contains("(origin (xy 61 62))") && is.contains("(end (xy 65 62))"), "{is}");
    go(&mut project, &path, &ids, &[Step::Move([-1.0, -2.0]), FLIP]);
    let is = piece(&project, &path, TUNED);
    assert!(is.contains("(base_line (pts (xy 140 60) (xy 136 60)))") && is.contains("(initial_side \"right\")") && is.contains("(layer \"B.Cu\")"), "{is}");
    // A piece of it alone is no longer where it was tuned, and the rest stays.
    go(&mut project, &path, &ids[..1], &[Step::Move([5.0, 0.0])]);
    assert_eq!(piece(&project, &path, TUNED), is);
}

#[test]
fn a_part_on_the_back_with_such_pads_or_a_picture_is_as_in_its_library() {
    // A gets the picture that is on the board.
    let text = include_str!("turned.kicad_pcb");
    let end = text.find("\n\t)\n\t(footprint \"x:B\"").unwrap();
    let text = [&text[..end], &inside(text, &["image"]).concat(), &text[end..]].concat();
    let (mut project, path) = open("turned.kicad_pcb", &text);
    // As it is in a library: in the middle, and upright.
    let at = inside(&piece(&project, &path, A), &["at"]).concat();
    let at: Vec<f64> = at.trim_matches(['(', ')']).split(' ').skip(1).map(|n| n.parse().unwrap()).collect();
    let (mut home, there) = open("home.kicad_pcb", &text);
    go(&mut home, &there, &[A.into()], &[Step::Turn { about: [at[0], at[1]], by: -at[2] }, Step::Move([-at[0], -at[1]])]);
    let library = piece(&home, &there, A).replacen("\"x:A\"", "\"A\" (version 20260206)", 1);
    let other = library.replace("(size 2 4)", "(size 2 5)");
    let ask = |kind: Kind, name: &str| if kind == Kind::Board && name == "x:A" { Ok(library.clone()) } else { Err(String::new()) };
    for (n, steps) in [vec![], vec![FLIP], vec![turn(90.0)], vec![FLIP, turn(211.5), FLIP]].iter().enumerate() {
        if !steps.is_empty() {
            go(&mut project, &path, &[A.into()], steps);
        }
        let it = compare(&project, &ask, None).into_iter().find(|c| c.name == "x:A").unwrap();
        assert_eq!((it.problem, it.differs.changes), (None, vec![]), "{n}");
        // It gets what is another one in the library, on whatever side it is.
        let was = piece(&project, &path, A);
        let new = |_: Kind, name: &str| Ok(New { name: name.into(), text: other.clone(), ..New::default() });
        project.change("update", |w| update(w, &[A.into()], &new, &Take::default(), &mut String::new).map(|_| ())).unwrap();
        let is = piece(&project, &path, A);
        assert_eq!((is.matches("(size 2 5)").count(), is.matches("(size 2 4)").count()), (was.matches("(size 2 4)").count(), 0), "{n}");
        // The last one isn't at a right angle, so its picture is as it was before it was turned there.
        assert!(n == 3 || pixels(&inside(&is, &["image"])[0]) == pixels(&inside(&was, &["image"])[0]), "{n}");
        project.undo();
    }
}

/// A picture two pixels wide: red and blue.
fn dots() -> String {
    let mut png = Cursor::new(vec![]);
    image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap().write_to(&mut png, image::ImageFormat::Png).unwrap();
    STANDARD.encode(png.into_inner())
}

#[test]
fn a_picture_on_a_sheet_turns_and_mirrors() {
    let sheet = format!("(kicad_sch\n\t(version 20260306)\n\t(image (at 10.16 20.32) (uuid \"i\") (data \"{}\"))\n)\n", dots());
    let (red, blue) = (image::Rgba([255, 0, 0, 255]), image::Rgba([0, 0, 255, 255]));
    let about = [12.7, 20.32];
    for (step, at, size, first) in [
        (Step::Turn { about, by: 90.0 }, "(at 12.7 22.86)", (1, 2), blue),
        (Step::Turn { about, by: -90.0 }, "(at 12.7 17.78)", (1, 2), red),
        (Step::Mirror { about, down: false }, "(at 15.24 20.32)", (2, 1), blue),
        (Step::Mirror { about, down: true }, "(at 10.16 20.32)", (2, 1), red),
    ] {
        let (mut project, path) = open("a.kicad_sch", &sheet);
        go(&mut project, &path, &["i".into()], &[step]);
        let is = piece(&project, &path, "i");
        let seen = pixels(&is);
        assert!(is.contains(at), "{is}");
        assert_eq!((seen.dimensions(), *seen.get_pixel(0, 0)), (size, first), "{step:?}");
    }
}

/// The places are those that KiCad's window gave it.
#[test]
fn a_table_on_a_sheet_is_read_from_the_left_or_from_below() {
    let cell = |words: &str, x: f64| format!("(table_cell \"{words}\" (at {x} 60 0) (size {} 8) (span 1 1))", if words == "a" { 18 } else { 24 });
    let sheet = format!(
        "(kicad_sch\n\t(version 20260306)\n\t(table (column_count 2) (column_widths 18 24) (row_heights 8) (uuid \"t\") (cells {} {}))\n)\n",
        cell("a", 100.0),
        cell("b", 118.0)
    );
    let about = [100.0, 60.0];
    let places = |steps: &[Step]| {
        let (mut project, path) = open("a.kicad_sch", &sheet);
        go(&mut project, &path, &["t".into()], steps);
        let is = piece(&project, &path, "t");
        ["at", "size"].map(|n| inside(&is, &["cells", "table_cell", n]).concat())
    };
    let quarter = Step::Turn { about, by: 90.0 };
    assert_eq!(places(&[quarter]), ["(at 100 42 90)(at 100 18 90)", "(size 8 18)(size 8 24)"]);
    assert_eq!(places(&[quarter, quarter]), ["(at 58 52 0)(at 76 52 0)", "(size 18 8)(size 24 8)"]);
    assert_eq!(places(&[quarter, Step::Turn { about, by: -90.0 }]), ["(at 100 60 0)(at 118 60 0)", "(size 18 8)(size 24 8)"]);
    assert_eq!(places(&[Step::Mirror { about, down: false }]), ["(at 58 60 0)(at 76 60 0)", "(size 18 8)(size 24 8)"]);
    assert_eq!(places(&[Step::Mirror { about, down: true }]), ["(at 100 52 0)(at 118 52 0)", "(size 18 8)(size 24 8)"]);
}
