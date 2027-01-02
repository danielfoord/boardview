//! Labels: new ones, and others in the place of those that are there. `scripts/referee.py` has KiCad save them again.

mod drawing;
use drawing::{Draw, path, pins, project};
use kicad::{Act, Label, Project, Reach, Refused, act, label_of, new_label, set_label};

const ID: &str = "11111111-0000-4000-8000-000000000000";
const ALL: [Reach; 4] = [Reach::Sheet, Reach::All, Reach::Above, Reach::Class];

fn label(reach: Reach, text: &str, shape: &str) -> Label {
    Label { reach, text: text.into(), shape: shape.into() }
}
/// A sheet with a pin and this label on it.
fn with(label: &Label) -> Project {
    let mut all = project("{}", &[("lamp.kicad_sch", Draw::first().pin("P1", [0., 0.]).wire([0., 0.], [10., 0.]))]);
    let text = new_label(label, 1.27, ID).unwrap();
    all.change("Label", |work| act(work, &path("lamp.kicad_sch"), &[Act::Add { pieces: vec![text] }])).unwrap();
    all
}
fn set(all: &mut Project, to: &Label) -> Result<(), String> {
    all.change("Change", |work| set_label(work, &path("lamp.kicad_sch"), ID, to)).map(|_| ()).map_err(|e: Refused| e.to_string())
}
fn now(all: &Project) -> Label {
    label_of(all.file(&path("lamp.kicad_sch")).unwrap(), ID).unwrap()
}
fn piece(all: &Project) -> String {
    all.file(&path("lamp.kicad_sch")).unwrap().pieces().iter().find(|p| p.contains(ID)).unwrap().to_string()
}

#[test]
fn a_new_label_names_the_net_that_it_is_on() {
    let net = |l: &Label| pins(&with(l)).into_keys().next().unwrap();
    assert_eq!(net(&label(Reach::Sheet, "SDA/MOSI", "")), "/SDA{slash}MOSI");
    assert_eq!(net(&label(Reach::All, "SDA", "")), "SDA");
    assert_eq!(net(&label(Reach::Above, "SDA", "output")), "/SDA");
    assert_eq!(net(&label(Reach::Class, "Power", "dot")), "unconnected-(P1-Pad1)", "a class is no name");
}

#[test]
fn what_is_read_is_what_was_written() {
    for (reach, usual) in ALL.into_iter().zip(["", "input", "input", "round"]) {
        assert_eq!(now(&with(&label(reach, " A/B ", ""))), label(reach, "A/B", usual));
    }
    assert_eq!(now(&with(&label(Reach::All, "A", "tri_state"))).shape, "tri_state");
    assert!(piece(&with(&label(Reach::All, "A/B", ""))).contains("\"A{slash}B\""), "a slash alone would be one between two sheets");
}

#[test]
fn every_kind_becomes_every_other_one_and_back() {
    for from in ALL {
        for to in ALL {
            let first = label(from, "A", "");
            let mut all = with(&first);
            let was = piece(&all);
            set(&mut all, &label(to, "B", "")).unwrap();
            assert_eq!((now(&all).reach, &*now(&all).text), (to, "B"));
            set(&mut all, &label(from, "A", "")).unwrap();
            assert_eq!(piece(&all), was, "{from:?} to {to:?} and back");
        }
    }
}

#[test]
fn another_text_or_shape_leaves_the_rest_as_it_is() {
    let own = "(global_label \"A\" (shape input) (at 5 0 180) (fields_autoplaced yes) (effects (font (size 2 2) (bold yes)) (justify right)) (uuid \"11111111-0000-4000-8000-000000000000\") (property \"Intersheetrefs\" \"${INTERSHEET_REFS}\" (at 1 2 0) (effects (font (size 1 1)))) (property \"Note\" \"mine\" (at 3 4 0) (effects (font (size 1 1)))))";
    let mut all = project("{}", &[("lamp.kicad_sch", Draw::first().put(own))]);
    let was = piece(&all);
    set(&mut all, &label(Reach::All, "B", "output")).unwrap();
    assert_eq!(piece(&all).replace("\"B\"", "\"A\"").replace("(shape output)", "(shape input)").split_whitespace().collect::<String>(), was.split_whitespace().collect::<String>());
    // Of another kind it keeps its place, its font and the user's own field.
    set(&mut all, &label(Reach::Sheet, "B", "")).unwrap();
    let now: String = piece(&all).split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        now.contains("(at 5 0 180)") && now.contains("(size 2 2)") && now.contains("(bold yes)") && now.contains("(justify right bottom)") && now.contains("\"mine\""),
        "{now}"
    );
    assert!(!now.contains("Intersheetrefs") && !now.contains("shape"), "{now}");
}

#[test]
fn what_makes_no_sense_is_refused() {
    let mut all = with(&label(Reach::Sheet, "A", ""));
    assert_eq!(set(&mut all, &label(Reach::Sheet, " ", "")).unwrap_err(), "A label needs a name.");
    assert_eq!(set(&mut all, &label(Reach::Class, "", "")).unwrap_err(), "It needs the name of a net class.");
    assert_eq!(set(&mut all, &label(Reach::All, "A\nB", "")).unwrap_err(), "A name is one line, without quotes.");
    assert_eq!(set(&mut all, &label(Reach::All, "A", "dot")).unwrap_err(), "There is no such shape.");
    let wire = all.change("Change", |work| set_label(work, &path("lamp.kicad_sch"), "00000002-0049-4000-8000-000000000001", &label(Reach::Sheet, "B", "")));
    assert!(wire.is_err());
}

#[test]
fn the_text_is_on_the_side_that_it_was() {
    for (angle, side) in [(0, "left"), (90, "left"), (180, "right"), (270, "right")] {
        for (reach, kind, bottom) in [(Reach::Sheet, "global_label", " bottom"), (Reach::All, "label", ""), (Reach::Above, "label", "")] {
            let was = format!("({kind} \"A\" (at 5 0 {angle}) (effects (font (size 1 1)) (justify {side})) (uuid \"{ID}\"))");
            let mut all = project("{}", &[("lamp.kicad_sch", Draw::first().put(&was))]);
            set(&mut all, &label(reach, "B", "")).unwrap();
            assert!(piece(&all).contains(&format!("(justify {side}{bottom})")), "{angle} {reach:?}: {}", piece(&all));
        }
    }
}
