//! Editing the footprints of libraries. As with symbols the page changes a draft, and nothing else knows of it before it is saved.

use crate::edit::{Done, Not, Projects, new_id};
use crate::index::What;
use crate::libraries::{OpenFiles, places};
use crate::parts::{own, said};
use crate::places::Places;
use crate::watch::Watch;
use kicad::{Complaint, File, Kind, Mark, Measures, Pattern, Repeat};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

fn open(places: &Places, project: &Path, open: &OpenFiles, library: &str, name: &str) -> Result<Pattern, String> {
    let missing = || format!("There is no {name} in {library}.");
    let it = own(places, project, What::Footprints, open, library)?;
    let folder = it.path.ok_or_else(|| it.problems.join("\n"))?;
    // The name is that of a file, and only that.
    if name.contains(['/', '\\']) {
        return Err(missing());
    }
    let path = kicad::footprint_file(&folder, name);
    let text = match open.get(&path) {
        Some(file) if file.pieces().is_empty() => return Err(missing()),
        Some(file) => file.to_string(),
        None => std::fs::read_to_string(&path).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { missing() } else { crate::index::unreadable(&path, &e) })?,
    };
    let file = File::read(Kind::Footprint, text).map_err(|e| format!("{} can't be read: {e}", path.display()))?;
    if file.look_only().is_some() {
        return Err(format!("{name} was saved by another version of KiCad. Open it in KiCad 10 and save it there to edit it here."));
    }
    Pattern::read(name, &file.to_string()).map_err(said)
}

/// The folder of a library of the user's.
fn folder(places: &Places, project: &Path, open: &OpenFiles, library: &str) -> Result<PathBuf, String> {
    let it = own(places, project, What::Footprints, open, library)?;
    if !it.own {
        return Err(format!("{} came with KiCad, and is replaced when KiCad is updated. Save it to a library of your own.", it.name));
    }
    it.path.ok_or_else(|| it.problems.join("\n"))
}

/// A draft as it looks now.
#[derive(Debug, Serialize)]
pub struct Drawn {
    /// For the page to draw.
    text: String,
    complaints: Vec<Complaint>,
}

/// A footprint from measurements, and what KiCad's librarians would call one like that.
#[derive(Debug, Serialize)]
pub struct Packaged {
    draft: Pattern,
    name: String,
}

/// Where it is saved, and what it is called there now, if it takes the place of that one.
#[derive(Debug, Deserialize)]
pub struct Goal {
    library: String,
    was: Option<String>,
}

fn save(places: &Places, watch: &Watch, projects: &Projects, project: &Path, draft: &Pattern, goal: &Goal) -> Result<Done, Not> {
    let folder = folder(places, project, &projects.libraries(project), &goal.library)?;
    let names = [Some(&draft.name), goal.was.as_ref().filter(|w| **w != draft.name)];
    let files: Vec<_> = names.into_iter().flatten().filter(|n| !n.contains(['/', '\\'])).map(|n| kicad::footprint_file(&folder, n)).collect();
    projects.change_libraries(project, watch, &files, &format!("Footprint {}", draft.name), |work| kicad::put_footprint(work, &folder, goal.was.as_deref(), draft, &mut new_id))
}

fn delete(places: &Places, watch: &Watch, projects: &Projects, project: &Path, library: &str, name: &str) -> Result<Done, Not> {
    let folder = folder(places, project, &projects.libraries(project), library)?;
    projects.change_libraries(project, watch, &[kicad::footprint_file(&folder, name)], &format!("Delete {name}"), |work| kicad::remove_footprint(work, &folder, name))
}

#[tauri::command(async)]
pub fn open_footprint(app: AppHandle, projects: State<Projects>, project: PathBuf, library: String, name: String) -> Result<Pattern, String> {
    open(&places(&app), &project, &projects.libraries(&project), &library, &name)
}

/// A footprint with nothing in it but the fields that each has.
#[tauri::command]
pub fn new_footprint(name: String) -> Pattern {
    Pattern::new(&name)
}

#[tauri::command(async)]
pub fn draw_footprint(draft: Pattern) -> Result<Drawn, String> {
    Ok(Drawn { text: draft.text().map_err(said)?, complaints: kicad::faults(&draft) })
}

/// Pads and all that is drawn from the measurements in a datasheet.
#[tauri::command(async)]
pub fn measured_footprint(draft: Pattern, measures: Measures) -> Packaged {
    Packaged { draft: kicad::package(&draft, &measures), name: kicad::proposed_name(&measures) }
}

/// Several pads like one, in a row, a grid or around a circle.
#[tauri::command]
pub fn repeat_pad(pad: Mark, how: Repeat) -> Vec<Mark> {
    kicad::repeated(&pad, &how)
}

/// A courtyard so far around everything, in the place of the one that it has.
#[tauri::command]
pub fn draw_courtyard(draft: Pattern, more: f64) -> Pattern {
    kicad::with_courtyard(&draft, more)
}

#[tauri::command(async)]
pub fn save_footprint(app: AppHandle, watch: State<Watch>, projects: State<Projects>, project: PathBuf, draft: Pattern, goal: Goal) -> Result<Done, Not> {
    save(&places(&app), &watch, &projects, &project, &draft, &goal)
}

#[tauri::command(async)]
pub fn delete_footprint(app: AppHandle, watch: State<Watch>, projects: State<Projects>, project: PathBuf, library: String, name: String) -> Result<Done, Not> {
    delete(&places(&app), &watch, &projects, &project, &library, &name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libraries::listed;

    struct Desk {
        dir: PathBuf,
        places: Places,
        project: PathBuf,
        projects: Projects,
        watch: Watch,
    }

    /// The example, and a KiCad with a copy of its library.
    fn desk(name: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("boardview-footprints-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/night-light");
        for (from, to) in [
            (example.clone(), dir.join("lamp")),
            (example.join("lamp.pretty"), dir.join("lamp/lamp.pretty")),
            (example.join("lamp.pretty"), dir.join("kicad/footprints/Device.pretty")),
        ] {
            std::fs::create_dir_all(&to).unwrap();
            for file in std::fs::read_dir(&from).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
                std::fs::copy(&file, to.join(file.file_name().unwrap())).unwrap();
            }
        }
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let uri = dir.join("kicad/footprints/Device.pretty").display().to_string().replace('\\', "/");
        std::fs::write(dir.join("config/fp-lib-table"), format!("(fp_lib_table (version 7) (lib (name \"Device\") (type \"KiCad\") (uri \"{uri}\")))")).unwrap();
        let (places, project, projects) = (Places::of(Some(dir.join("config")), Some(dir.join("kicad"))), dir.join("lamp/night-light.kicad_pro"), Projects::default());
        projects.open(&project);
        Desk { dir, places, project, projects, watch: Watch::default() }
    }

    impl Desk {
        fn open(&self, library: &str, name: &str) -> Result<Pattern, String> {
            open(&self.places, &self.project, &self.projects.libraries(&self.project), library, name)
        }

        fn save(&self, draft: &Pattern, library: &str, was: Option<&str>) -> Result<(), String> {
            let goal = Goal { library: library.into(), was: was.map(Into::into) };
            save(&self.places, &self.watch, &self.projects, &self.project, draft, &goal).map(|_| ()).map_err(|e| serde_json::to_string(&e).unwrap())
        }

        fn names(&self) -> Vec<String> {
            let open = self.projects.libraries(&self.project);
            let all = listed(&self.places, &self.project, What::Footprints, &open);
            let folder = all.iter().find(|l| l.name == "lamp").unwrap().path.clone().unwrap();
            let mut names: Vec<_> = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned()).collect();
            names.extend(open.iter().filter(|(_, f)| f.kind() == Kind::Footprint).map(|(p, _)| p.file_stem().unwrap().to_string_lossy().into_owned()));
            names.sort();
            names.dedup();
            names.retain(|n| self.open("lamp", n).is_ok());
            names
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn kicads_own_libraries_stay_as_they_are_and_a_changed_footprint_goes_into_one_of_the_users() {
        let desk = desk("kicads");
        let (before, first) = (desk.names(), desk.names()[0].clone());
        let mut draft = desk.open("Device", &first).unwrap();
        assert!(desk.save(&draft, "Device", Some(&first)).unwrap_err().contains("Save it to a library of your own"));
        assert!(desk.save(&draft, "lamp", None).unwrap_err().contains("already"));
        draft.name = "Mine".into();
        draft.items.retain(|i| i.kind == "pad");
        desk.save(&draft, "lamp", None).unwrap();
        let saved = desk.open("lamp", "Mine").unwrap();
        assert_eq!(saved.items.len(), draft.items.len());
        assert!(saved.items.iter().all(|i| i.text.contains("(uuid ")), "everything has an id");
        assert!(!desk.dir.join("lamp/lamp.pretty/Mine.kicad_mod").exists(), "not before the project is saved");
        assert_eq!(desk.names().len(), before.len() + 1);
    }

    #[test]
    fn a_footprint_gets_another_name_or_goes_out_of_its_library() {
        let desk = desk("names");
        let (before, first) = (desk.names(), desk.names()[0].clone());
        let mut draft = desk.open("lamp", &first).unwrap();
        for wrong in ["", "a/b", "a:b"] {
            draft.name = wrong.into();
            assert!(desk.save(&draft, "lamp", Some(&first)).is_err(), "{wrong:?} can't be its name");
        }
        draft.name = "Renamed".into();
        desk.save(&draft, "lamp", Some(&first)).unwrap();
        assert!(desk.open("lamp", &first).unwrap_err().contains("There is no"));
        assert!(desk.open("lamp", "Renamed").unwrap().text.starts_with("(footprint \"Renamed\""));
        assert_eq!(desk.names().len(), before.len());
        delete(&desk.places, &desk.watch, &desk.projects, &desk.project, "lamp", "Renamed").map(|_| ()).map_err(|e| serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(desk.names().len(), before.len() - 1);
    }

    #[test]
    fn a_footprint_from_measurements_is_saved_without_a_complaint() {
        let desk = desk("measured");
        let measures: Measures =
            serde_json::from_str(r#"{"kind":"sides","pins":16,"pitch":0.5,"body":[[2.9,3.1],[2.9,3.1]],"lead":[[0.18,0.3],[0.3,0.5]],"thermal":[1.7,1.7],"vias":[2,2]}"#).unwrap();
        let Packaged { mut draft, name } = measured_footprint(new_footprint(String::new()), measures);
        draft.name = name;
        desk.save(&draft, "lamp", None).unwrap();
        let drawn = draw_footprint(desk.open("lamp", "QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm_ThermalVias").unwrap()).unwrap();
        assert_eq!(drawn.complaints, []);
        assert_eq!(drawn.text.matches("(pad \"17\" thru_hole").count(), 4);
    }
}
