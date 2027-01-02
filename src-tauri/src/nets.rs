//! Labels, and what the nets of a project are called.

use crate::edit::{Done, Not, Projects, new_id};
use kicad::{Kind, Label, Named, Net, Renamed, Says};
use serde::Serialize;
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
        let said = kicad::nets(project, p.files()).into_iter().flat_map(|n| n.said).collect();
        Ok(Names { said, classes: classes(&settings(p, project)) })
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

/// A net, for the user to give it another name.
#[derive(Debug, PartialEq, Serialize)]
pub struct About {
    name: String,
    said: Vec<Named>,
    pins: usize,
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
        let mut all = kicad::nets(project, p.files());
        let found = all.iter().position(is_here).or_else(|| all.iter().position(has_name)).ok_or("That is on no net that has a name or a pin.")?;
        let Net { name, said, pins, .. } = all.swap_remove(found);
        Ok(About { name, said: said.into_iter().collect(), pins: pins.len() })
    })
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
    let size = projects.look(&project, |p| Ok(settings(p, &project)["schematic"]["drawing"]["default_text_size"].as_f64()))?;
    // As exact as KiCad's own.
    let size = size.filter(|s| *s > 0.0).map_or(SIZE, |mils| (mils * MIL * 1e4).round() / 1e4);
    kicad::new_label(&label, size, &new_id()).map_err(|e| e.to_string())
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
