//! Labels, and what the nets of a project are called.

use crate::edit::{Done, Not, Projects, new_id};
use kicad::{Bus, Group, Kind, Label, Named, Net, Renamed, Says};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tauri::State;

/// The letters of a new label, in millimetres, if the project says nothing else.
const SIZE: f64 = 1.27;
/// The project's settings have it in mils.
const MIL: f64 = 0.0254;

/// What a label can be called.
#[derive(Debug, PartialEq, Serialize)]
pub struct Names {
    /// Everything that names a net.
    said: Vec<Named>,
    classes: Vec<String>,
    /// What buses call their members, with the ids down to the sheet.
    members: Vec<(String, String)>,
}

#[tauri::command(async)]
pub fn net_names(projects: State<Projects>, project: PathBuf) -> Result<Names, String> {
    names(&projects, &project)
}

fn settings(p: &kicad::Project, project: &Path) -> serde_json::Value {
    p.file(project).and_then(|f| serde_json::from_str(f.to_string().trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
}

fn names(projects: &Projects, project: &Path) -> Result<Names, String> {
    projects.look(project, |p| {
        let (nets, buses) = kicad::wired(project, p.files());
        // The name of a bus can be that of another one too.
        let said = nets.into_iter().flat_map(|n| n.said).chain(buses.iter().flat_map(|b| b.said.clone())).collect();
        let members: BTreeSet<_> = buses.into_iter().flat_map(|Bus { place, members, .. }| members.into_iter().map(move |m| (place.clone(), m.name))).collect();
        Ok(Names { said, classes: classes(&settings(p, project)), members: members.into_iter().collect() })
    })
}
/// KiCad has one for all nets that are in no other, whether the settings say so or not.
fn classes(settings: &serde_json::Value) -> Vec<String> {
    let mut all: Vec<String> = settings["net_settings"]["classes"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str()).map(str::to_string).collect();
    if !all.iter().any(|c| c == "Default") {
        all.insert(0, "Default".into());
    }
    all
}

/// A net or a bus, for the user to give it another name.
#[derive(Debug, PartialEq, Serialize)]
pub struct About {
    name: String,
    /// What a new name is for. Of a bus that is one of its nets.
    net: String,
    said: Vec<Named>,
    /// What the buses are called that it is in, and the names that they have for it. Of a bus that is its own.
    buses: Vec<Named>,
    members: Vec<String>,
    pins: usize,
    is_bus: bool,
}

/// The net of a wire or a label on a sheet by its id and the ids down to that, or else the one with a name.
#[tauri::command(async)]
pub fn net_at(projects: State<Projects>, project: PathBuf, sheet: String, id: String, name: Option<String>) -> Result<About, String> {
    at(&projects, &project, &sheet, &id, name.as_deref())
}

fn at(projects: &Projects, project: &Path, sheet: &str, id: &str, name: Option<&str>) -> Result<About, String> {
    // A sheet has pins on many nets, so that its id says nothing.
    let is_here = |n: &Net| n.lines.iter().any(|(s, i)| s == sheet && i == id) || n.said.iter().any(|s| s.kind != Says::SheetPin && s.place == sheet && s.id == id);
    let has_name = |n: &Net| name.is_some_and(|name| n.name == name || n.name.replace("{slash}", "/") == name);
    projects.look(project, |p| {
        let (mut all, buses) = kicad::wired(project, p.files());
        if let Some(Bus { said, members, .. }) = buses.iter().find(|b| is_on(b, sheet, id)) {
            let Some(first) = said.first() else { return Err(NO_NAME.into()) };
            let net = members.iter().find_map(|m| m.net).ok_or("This bus goes nowhere yet. Change its label.")?;
            let (name, members) = (first.text.clone(), members.iter().map(|m| m.name.clone()).collect());
            return Ok(About { name, net: all[net].name.clone(), said: vec![], buses: said.clone(), members, pins: 0, is_bus: true });
        }
        let found = all.iter().position(is_here).or_else(|| all.iter().position(has_name)).ok_or("That is on no net that has a name or a pin.")?;
        let with = || buses.iter().filter(|b| b.members.iter().any(|m| m.net == Some(found)));
        let members: BTreeSet<_> = with().flat_map(|b| &b.members).filter(|m| m.net == Some(found)).map(|m| m.name.clone()).collect();
        let buses = with().flat_map(|b| b.said.clone()).collect();
        let Net { name, said, pins, .. } = all.swap_remove(found);
        Ok(About { net: name.clone(), name, said: said.into_iter().collect(), buses, members: members.into_iter().collect(), pins: pins.len(), is_bus: false })
    })
}

const NO_NAME: &str = "This bus has no name yet. Put a label on it, such as D[0..7] or USB{DP DM}.";
/// Whether a piece of a bus or a label on it is that, by its id and those down to the sheet.
fn is_on(bus: &Bus, sheet: &str, id: &str) -> bool {
    bus.place == sheet && (bus.lines.contains(id) || bus.said.iter().any(|s| s.kind != Says::SheetPin && s.id == id))
}

/// A bus with what is in it, and where each goes.
#[derive(Debug, PartialEq, Serialize)]
pub struct Inside {
    /// Its labels and the pins of sheets that it is at, the one that it is called after first.
    said: Vec<Named>,
    members: Vec<Goes>,
}
#[derive(Debug, PartialEq, Serialize)]
pub struct Goes {
    /// What the bus calls it.
    name: String,
    /// The references and numbers of its pins.
    pins: Vec<(String, String)>,
    /// Whether it has a label by itself on the sheet of the bus.
    is_out: bool,
}

#[tauri::command(async)]
pub fn bus_at(projects: State<Projects>, project: PathBuf, sheet: String, id: String) -> Result<Inside, String> {
    inside(&projects, &project, &sheet, &id)
}

fn inside(projects: &Projects, project: &Path, sheet: &str, id: &str) -> Result<Inside, String> {
    projects.look(project, |p| {
        let (nets, buses) = kicad::wired(project, p.files());
        let bus = buses.into_iter().find(|b| is_on(b, sheet, id)).ok_or("That is no bus.")?;
        if bus.said.is_empty() {
            return Err(NO_NAME.into());
        }
        let goes = |m: kicad::Member| {
            let net = m.net.map(|n| &nets[n]);
            let is_out = net.is_some_and(|n| n.said.iter().any(|s| s.place == sheet && s.kind != Says::SheetPin && s.text == m.name));
            Goes { pins: net.into_iter().flat_map(|n| n.pins.iter().cloned()).collect(), name: m.name, is_out }
        };
        Ok(Inside { said: bus.said, members: bus.members.into_iter().map(goes).collect() })
    })
}

/// What a bus with a name would have in it. Nothing if that is no name for one.
#[tauri::command(async)]
pub fn members_of(projects: State<Projects>, project: PathBuf, name: String) -> Result<Vec<String>, String> {
    projects.look(&project, |p| Ok(kicad::members_of(&project, p.files(), &name)))
}

#[tauri::command(async)]
pub fn bus_groups(projects: State<Projects>, project: PathBuf) -> Result<Vec<Group>, String> {
    projects.look(&project, |p| Ok(kicad::groups(&project, p.files())))
}
#[tauri::command(async)]
pub fn set_bus_groups(projects: State<Projects>, project: PathBuf, groups: Vec<Group>) -> Result<Done, Not> {
    projects.change(&project, "Names for Groups of Nets", |work| kicad::set_groups(work, &project, &groups))
}

/// Members of a bus, each with an entry, a wire and a label, as KiCad's text to place them.
#[tauri::command(async)]
pub fn out_of_bus(projects: State<Projects>, project: PathBuf, names: Vec<String>) -> Result<String, String> {
    kicad::out_of_bus(&names, letters(&projects, &project)?, &mut new_id).map_err(|e| e.to_string())
}

/// How high those of a new label are, in millimetres.
fn letters(projects: &Projects, project: &Path) -> Result<f64, String> {
    let size = projects.look(project, |p| Ok(settings(p, project)["schematic"]["drawing"]["default_text_size"].as_f64()))?;
    // As exact as KiCad's own.
    Ok(size.filter(|s| *s > 0.0).map_or(SIZE, |mils| (mils * MIL * 1e4).round() / 1e4))
}

/// What another name changes, before it is done.
#[derive(Debug, PartialEq, Serialize)]
pub struct Preview {
    #[serde(flatten)]
    renamed: Renamed,
    /// The project's own design rules name it, and aren't changed.
    in_rules: bool,
}

/// `text` is the one of its names that changes. Without it that is the one that the net is called after.
#[tauri::command(async)]
pub fn preview_rename(projects: State<Projects>, project: PathBuf, net: String, text: Option<String>, to: String) -> Result<Preview, String> {
    preview(&projects, &project, &net, text.as_deref(), &to)
}

fn preview(projects: &Projects, project: &Path, net: &str, text: Option<&str>, to: &str) -> Result<Preview, String> {
    let renamed = projects.try_out(project, |work| kicad::rename_net(work, project, net, text, to))?;
    let rules = std::fs::read_to_string(project.with_extension("kicad_dru")).unwrap_or_default();
    let in_rules = renamed.nets.iter().any(|(was, _)| ["'", "\""].iter().any(|q| rules.contains(&format!("{q}{}{q}", was.replace("{slash}", "/")))));
    Ok(Preview { renamed, in_rules })
}

#[tauri::command(async)]
pub fn rename_net(projects: State<Projects>, project: PathBuf, net: String, text: Option<String>, to: String) -> Result<Done, Not> {
    projects.change(&project, "Name of a Net", |work| kicad::rename_net(work, &project, &net, text.as_deref(), &to).map(drop))
}

/// As KiCad's text, to place it.
#[tauri::command(async)]
pub fn new_label(projects: State<Projects>, project: PathBuf, label: Label) -> Result<String, String> {
    kicad::new_label(&label, letters(&projects, &project)?, &new_id()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn label_of(projects: State<Projects>, project: PathBuf, file: PathBuf, id: String) -> Result<Label, String> {
    projects.look(&project, |p| {
        let sheet = p.file(&file).filter(|f| f.kind() == Kind::Sheet).ok_or_else(|| format!("{} can't be edited.", file.display()))?;
        kicad::label_of(sheet, &id).map_err(|e| e.to_string())
    })
}

#[tauri::command(async)]
pub fn set_label(projects: State<Projects>, project: PathBuf, file: PathBuf, id: String, label: Label) -> Result<Done, Not> {
    projects.change(&project, "Change a Label", |work| kicad::set_label(work, &file, &id, &label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// The example, with rules of its own, in a folder by itself.
    fn lamp(name: &str, rules: &str) -> (Projects, PathBuf) {
        let dir = std::env::temp_dir().join(format!("boardview-nets-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (projects, project) = (Projects::default(), dir.join("night-light.kicad_pro"));
        projects.open(&project);
        for file in ["night-light.kicad_pro", "night-light.kicad_sch", "channel.kicad_sch", "night-light.kicad_pcb"] {
            let text = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/night-light").join(file)).unwrap();
            fs::write(dir.join(file), &text).unwrap();
            projects.read(&project, &dir.join(file), Some(&text));
        }
        fs::write(project.with_extension("kicad_dru"), rules).unwrap();
        (projects, project)
    }

    /// A bus with a label on it that goes to another sheet, where a part is on one of its nets.
    fn with_bus(name: &str) -> (Projects, PathBuf) {
        let dir = std::env::temp_dir().join(format!("boardview-nets-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let sheet = |id: &str, all: &str| {
            format!(
                r#"(kicad_sch (version 20260306) (generator "eeschema") (uuid "{id}") (paper "A4") (lib_symbols
  (symbol "t:P" (symbol "P_1_1" (pin passive line (at 0 0 0) (length 2) (name "") (number "1"))))) {all})"#
            )
        };
        let bus = |id: &str, x: u32| format!(r#"(bus (pts (xy {x} 0) (xy {x} 20)) (uuid "{id}"))"#);
        let label = |id: &str, kind: &str, text: &str, x: u32| format!(r#"({kind} "{text}" (at {x} 0 0) (effects (font (size 1.27 1.27))) (uuid "{id}"))"#);
        let block =
            r#"(sheet (at 50 0) (size 9 9) (uuid "in") (property "Sheetname" "In") (property "Sheetfile" "in.kicad_sch") (pin "D[0..2]" input (at 50 0 180) (uuid "pin")))"#;
        let part = r#"(symbol (lib_id "t:P") (at 20 0 0) (unit 1) (uuid "part") (property "Reference" "J1") (property "Value" "P"))"#;
        let top =
            [bus("bus", 50), label("name", "label", "A[0..2]", 50), label("one", "label", "A1", 90), bus("other", 70), bus("empty", 80), label("group", "label", "USB{DP DM}", 80)];
        let inside = [bus("below", 0), label("above", "hierarchical_label", "D[0..2]", 0), label("d1", "label", "D1", 20), part.to_string()];
        let (projects, project) = (Projects::default(), dir.join("lamp.kicad_pro"));
        projects.open(&project);
        for (file, text) in
            [("lamp.kicad_pro", "{}".to_string()), ("lamp.kicad_sch", sheet("top", &format!("{} {block}", top.join(" ")))), ("in.kicad_sch", sheet("x", &inside.join(" ")))]
        {
            fs::write(dir.join(file), &text).unwrap();
            projects.read(&project, &dir.join(file), Some(text.as_bytes()));
        }
        (projects, project)
    }

    #[test]
    fn a_bus_says_what_is_in_it_and_where_each_goes() {
        let (projects, project) = with_bus("inside");
        let goes = |sheet: &str, id: &str| {
            let Inside { said, members } = inside(&projects, &project, sheet, id).unwrap();
            let members: Vec<_> =
                members.iter().map(|m| format!("{}:{}{}", m.name, m.pins.iter().map(|(r, n)| format!("{r}.{n}")).collect::<String>(), if m.is_out { "+" } else { "" })).collect();
            (said.into_iter().map(|s| s.text).collect::<Vec<_>>().join(" "), members.join(" "))
        };
        for id in ["bus", "name"] {
            assert_eq!(goes("/top", id), ("A[0..2] D[0..2]".into(), "A0: A1:J1.1+ A2:".into()), "{id}");
        }
        assert_eq!(goes("/top/in", "below"), ("D[0..2]".into(), "D0: D1:J1.1+ D2:".into()));
        assert_eq!(goes("/top", "group"), ("USB{DP DM}".into(), "USB.DP: USB.DM:".into()));
        assert_eq!(inside(&projects, &project, "/top", "other").unwrap_err(), NO_NAME);
        assert_eq!(inside(&projects, &project, "/top", "one").unwrap_err(), "That is no bus.");
        assert_eq!(inside(&projects, &project, "/top", "in").unwrap_err(), "That is no bus.", "a sheet can be at many");
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_bus_can_get_another_name_and_so_can_a_net_in_it() {
        let (projects, project) = with_bus("about");
        let bus = at(&projects, &project, "/top", "bus", None).unwrap();
        assert_eq!((&*bus.name, bus.is_bus, bus.members.join(" ")), ("A[0..2]", true, "A0 A1 A2".into()));
        assert_eq!(bus.buses.iter().map(|b| &*b.text).collect::<Vec<_>>(), ["A[0..2]", "D[0..2]"]);
        // Its net is the one that the new name goes in with.
        let said = preview(&projects, &project, &bus.net, Some("A[0..2]"), "B[0..2]").unwrap().renamed;
        assert_eq!((said.is_bus, said.nets.len()), (true, 3), "{said:?}");
        let one = at(&projects, &project, "/top", "one", None).unwrap();
        assert_eq!((&*one.name, one.is_bus, one.members.join(" "), one.pins), ("/A1", false, "A1 D1".into(), 1));
        assert_eq!(one.buses.iter().map(|b| &*b.text).collect::<Vec<_>>(), ["A[0..2]", "D[0..2]", "D[0..2]"]);
        assert_eq!(at(&projects, &project, "/top", "other", None).unwrap_err(), NO_NAME);
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn what_is_in_a_bus_is_offered_as_a_name() {
        let (projects, project) = with_bus("names");
        let all = names(&projects, &project).unwrap();
        let on = |sheet: &str| all.members.iter().filter(|(s, _)| s == sheet).map(|(_, n)| &**n).collect::<Vec<_>>().join(" ");
        assert_eq!([on("/top"), on("/top/in")], ["A0 A1 A2 USB.DM USB.DP", "D0 D1 D2"]);
        for text in ["A[0..2]", "USB{DP DM}"] {
            assert!(all.said.iter().any(|s| s.text == text), "the name of a bus is one that is taken: {text}");
        }
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn labels_are_as_high_as_the_project_says() {
        let (projects, project) = with_bus("letters");
        assert_eq!(letters(&projects, &project), Ok(1.27));
        for (mils, high) in [("39.37", 1.0), ("0", 1.27), ("60", 1.524)] {
            projects.read(&project, &project, Some(format!(r#"{{"schematic": {{"drawing": {{"default_text_size": {mils}}}}}}}"#).as_bytes()));
            assert_eq!(letters(&projects, &project), Ok(high), "{mils} mils");
        }
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_preview_says_what_changes_and_changes_nothing() {
        let (projects, project) = lamp("preview", "(rule a (condition \"A.NetName == '/VIN'\"))");
        let all = || projects.look(&project, |p| Ok(p.files().map(|(_, f)| f.to_string()).collect::<Vec<_>>())).unwrap();
        let before = all();
        let said = preview(&projects, &project, "/VIN", None, "12V").unwrap();
        assert_eq!((&*said.renamed.now, said.in_rules, said.renamed.on_board), ("/12V", true, 15));
        assert_eq!(all(), before);
        assert!(projects.changed(&project).is_empty());
        assert!(!preview(&projects, &project, "GND", None, "0V").unwrap().in_rules);
        assert!(preview(&projects, &project, "/VIN", None, "DIM").unwrap_err().contains("/DIM already"));
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_net_is_found_by_its_wire_its_label_or_its_name() {
        let (projects, project) = lamp("at", "");
        let vin = at(&projects, &project, "", "", Some("/VIN")).unwrap();
        assert!(vin.pins > 2 && vin.said.len() > 4);
        for s in vin.said.iter().filter(|s| s.kind != Says::SheetPin) {
            assert_eq!(at(&projects, &project, &s.place, &s.id, None).unwrap().name, "/VIN");
        }
        let wire =
            projects.look(&project, |p| Ok(kicad::nets(&project, p.files()).into_iter().find(|n| n.name == "/Left/DRAIN").unwrap().lines.into_iter().next().unwrap())).unwrap();
        assert_eq!(at(&projects, &project, &wire.0, &wire.1, None).unwrap().name, "/Left/DRAIN");
        assert!(at(&projects, &project, &wire.0, "gone", None).is_err());
        let all = names(&projects, &project).unwrap();
        assert!(all.said.len() > 8 && all.classes == ["Default"], "{:?}", all.classes);
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_class_for_all_other_nets_is_always_there() {
        let of = |text: &str| classes(&serde_json::from_str(text).unwrap());
        assert_eq!(of("{}"), ["Default"]);
        assert_eq!(of(r#"{"net_settings": {"classes": [{"name": "Power"}]}}"#), ["Default", "Power"]);
        assert_eq!(of(r#"{"net_settings": {"classes": [{"name": "Default"}, {"name": "Power"}]}}"#), ["Default", "Power"]);
    }
}
