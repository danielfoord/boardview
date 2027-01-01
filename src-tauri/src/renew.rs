//! Parts of a design as their libraries have them now: what differs, bringing them up to date, and others in their place.

use crate::edit::{Done, Not, Projects, new_id};
use crate::index::What;
use crate::libraries::{Libraries, Listed, OpenFiles, listed, places};
use crate::parts::said;
use crate::places::Places;
use kicad::{Compared, File, Kind, New, Overlay, Set, Take};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

/// The parts of libraries that a design has, as they are now, or why they can't be had. By whether it is a symbol, and its name.
struct Shelf(HashMap<(bool, String), Result<String, String>>);

impl Shelf {
    fn get(&self, kind: Kind, name: &str) -> Result<String, String> {
        self.0.get(&(kind != Kind::Board, name.to_string())).cloned().unwrap_or_else(|| Err(format!("There is no {name}.")))
    }
}

impl Libraries {
    fn shelf(&self, places: &Places, project: &Path, open: &OpenFiles, wanted: Vec<(Kind, String)>) -> Shelf {
        let mut tables: HashMap<bool, Vec<Listed>> = HashMap::new();
        // Those of one library are next to each other, so its files are read once.
        let mut last: Option<(PathBuf, Result<Vec<File>, String>)> = None;
        let mut get = |symbol: bool, full: &str| -> Result<String, String> {
            let (library, name) = full
                .split_once(':')
                .ok_or_else(|| if full.is_empty() { "It doesn't say which library it is from.".into() } else { format!("{full} doesn't say which library it is from.") })?;
            let what = if symbol { What::Symbols } else { What::Footprints };
            let all = tables.entry(symbol).or_insert_with(|| listed(places, project, what, open));
            let it = all.iter().find(|l| l.name == library).ok_or_else(|| format!("There is no library {library} in this project's list."))?;
            let path = it.path.as_ref().ok_or_else(|| it.problems.join("\n"))?;
            if !symbol {
                return crate::footprints::text_of(path, library, name, open);
            }
            if last.as_ref().is_none_or(|(p, _)| p != path) {
                last = Some((path.clone(), self.symbol_files(path, open)));
            }
            let files = last.as_ref().expect("it was just read").1.as_ref().map_err(Clone::clone)?;
            kicad::whole_symbol(&files.iter().collect::<Vec<_>>(), name).map(|t| t.to_string()).map_err(said)
        };
        Shelf(
            wanted
                .into_iter()
                .map(|(kind, name)| {
                    let symbol = kind != Kind::Board;
                    let text = get(symbol, &name);
                    ((symbol, name), text)
                })
                .collect(),
        )
    }

    fn compare(&self, places: &Places, projects: &Projects, project: &Path, ids: Option<&HashSet<String>>) -> Result<Vec<Compared>, String> {
        let shelf = self.shelf_for(places, projects, project, ids)?;
        projects.look(project, |p| Ok(kicad::compare(p, &|kind, name| shelf.get(kind, name), ids)))
    }

    fn shelf_for(&self, places: &Places, projects: &Projects, project: &Path, ids: Option<&HashSet<String>>) -> Result<Shelf, String> {
        let wanted = projects.look(project, |p| Ok(kicad::names_used(p, ids)))?;
        Ok(self.shelf(places, project, &projects.libraries(project), wanted))
    }

    fn update(&self, places: &Places, projects: &Projects, project: &Path, name: &str, ids: &[String], take: &Take) -> Result<Done, Not> {
        let shelf = self.shelf_for(places, projects, project, Some(&ids.iter().cloned().collect()))?;
        let new = |kind: Kind, name: &str| shelf.get(kind, name).map(|text| New { name: name.into(), text, ..New::default() });
        projects.change(project, name, |work| kicad::update(work, ids, &new, take, &mut new_id).map(|_| ()))
    }

    /// The part that goes where one called `was` is.
    fn other(
        &self,
        places: &Places,
        projects: &Projects,
        project: &Path,
        what: What,
        name: &str,
        was: HashSet<String>,
    ) -> Result<impl Fn(Kind, &str) -> Result<New, String> + use<>, String> {
        let kind = if what == What::Symbols { Kind::Sheet } else { Kind::Board };
        let wanted = was.into_iter().chain([name.to_string()]).map(|n| (kind, n)).collect();
        let shelf = self.shelf(places, project, &projects.libraries(project), wanted);
        let (name, text) = (name.to_string(), shelf.get(kind, name)?);
        Ok(move |kind: Kind, was: &str| Ok(New { name: name.clone(), text: text.clone(), swap: true, was: shelf.get(kind, was).ok() }))
    }

    #[allow(clippy::too_many_arguments)]
    fn swap(&self, places: &Places, projects: &Projects, project: &Path, ids: &[String], what: What, name: &str, called: &str, symbols: Vec<String>) -> Result<Done, Not> {
        let was = projects.look(project, |p| Ok(kicad::names_used(p, Some(&ids.iter().cloned().collect())).into_iter().map(|(_, n)| n).collect()))?;
        let new = self.other(places, projects, project, what, name, was)?;
        projects.change(project, called, |work| {
            kicad::update(work, ids, &new, &Take::default(), &mut new_id)?;
            // The schematic says the same as the board then.
            if what == What::Footprints && !symbols.is_empty() {
                kicad::set_fields(work, &[Set { ids: symbols, field: "Footprint".into(), value: name.into() }], &mut new_id)?;
            }
            Ok(())
        })
    }
}

/// What there is between the parts of a design and their libraries. Without ids it is about all of them.
#[tauri::command(async)]
pub fn compare_parts(app: AppHandle, libraries: State<Libraries>, projects: State<Projects>, project: PathBuf, ids: Option<HashSet<String>>) -> Result<Vec<Compared>, String> {
    libraries.compare(&places(&app), &projects, &project, ids.as_ref())
}

/// A part over the one in its library, for the page to draw.
#[tauri::command(async)]
pub fn draw_difference(app: AppHandle, libraries: State<Libraries>, projects: State<Projects>, project: PathBuf, id: String, unit: Option<usize>) -> Result<Overlay, String> {
    let shelf = libraries.shelf_for(&places(&app), &projects, &project, Some(&HashSet::from([id.clone()])))?;
    projects.look(&project, |p| kicad::overlay(p, &id, &|kind, name| shelf.get(kind, name), unit).map_err(said))
}

/// `name` is what the change is called.
#[tauri::command(async)]
pub fn update_parts(app: AppHandle, libraries: State<Libraries>, projects: State<Projects>, project: PathBuf, name: String, ids: Vec<String>, take: Take) -> Result<Done, Not> {
    libraries.update(&places(&app), &projects, &project, &name, &ids, &take)
}

/// What wouldn't be connected any more with another part in the place of some.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn swap_loses(
    app: AppHandle,
    libraries: State<Libraries>,
    projects: State<Projects>,
    project: PathBuf,
    ids: Vec<String>,
    what: What,
    library: String,
    name: String,
) -> Result<Vec<String>, String> {
    let kind = if what == What::Symbols { Kind::Sheet } else { Kind::Board };
    let new = libraries.other(&places(&app), &projects, &project, what, &format!("{library}:{name}"), HashSet::new())?(kind, "")?;
    projects.look(&project, |p| kicad::loses(p, &ids, &new).map_err(said))
}

/// Puts another part in the place of some. `symbols` are those of a footprint, which say what it is too.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn swap_part(
    app: AppHandle,
    libraries: State<Libraries>,
    projects: State<Projects>,
    project: PathBuf,
    called: String,
    ids: Vec<String>,
    what: What,
    library: String,
    name: String,
    symbols: Vec<String>,
) -> Result<Done, Not> {
    libraries.swap(&places(&app), &projects, &project, &ids, what, &format!("{library}:{name}"), &called, symbols)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Desk {
        dir: PathBuf,
        places: Places,
        project: PathBuf,
        projects: Projects,
        libraries: Libraries,
    }

    /// The example, opened for editing.
    fn desk(name: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("boardview-renew-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/night-light");
        for folder in ["", "lamp.pretty"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            for file in std::fs::read_dir(example.join(folder)).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
                std::fs::copy(&file, dir.join(folder).join(file.file_name().unwrap())).unwrap();
            }
        }
        let (project, projects) = (dir.join("night-light.kicad_pro"), Projects::default());
        projects.open(&project);
        for file in ["night-light.kicad_sch", "channel.kicad_sch", "night-light.kicad_pcb"].map(|f| dir.join(f)) {
            projects.read(&project, &file, Some(&std::fs::read(&file).unwrap()));
        }
        Desk { places: Places::of(Some(dir.join("config")), None), dir, project, projects, libraries: Libraries::default() }
    }

    impl Desk {
        fn compare(&self, ids: Option<&HashSet<String>>) -> Vec<Compared> {
            self.libraries.compare(&self.places, &self.projects, &self.project, ids).unwrap()
        }

        fn differing(&self) -> Vec<(String, usize, Vec<String>)> {
            self.compare(None).into_iter().filter(|c| !c.differs.changes.is_empty()).map(|c| (c.name, c.ids.len(), c.differs.changes)).collect()
        }

        fn ids(&self, kind: Kind, name: &str) -> Vec<String> {
            self.projects.look(&self.project, |p| Ok(kicad::those_called(p.files(), kind, name))).unwrap()
        }

        fn correct(&self, file: &str, old: &str, new: &str) {
            let path = self.dir.join(file);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(old));
            std::fs::write(path, text.replace(old, new)).unwrap();
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn what_was_corrected_in_a_library_is_found_and_brought_to_the_board_and_the_sheets() {
        let desk = desk("update");
        assert_eq!(desk.differing(), []);
        desk.correct("lamp.pretty/R_1206.kicad_mod", "(size 1.2 1.8)", "(size 1.3 1.8)");
        desk.correct("lamp.kicad_sym", "(type none)", "(type outline)");
        let found = desk.differing();
        assert!(found.contains(&("lamp:R_1206".into(), 2, vec!["Pads 1 and 2 have another size.".into()])), "{found:?}");
        assert!(found.iter().any(|(n, count, _)| n == "lamp:GND" && *count == 4), "{found:?}");
        let ids: Vec<String> = desk.compare(None).into_iter().filter(|c| !c.differs.changes.is_empty()).flat_map(|c| c.ids).collect();
        desk.libraries.update(&desk.places, &desk.projects, &desk.project, "Update", &ids, &Take::default()).map_err(|e| serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(desk.differing(), []);
    }

    #[test]
    fn a_library_or_a_part_that_is_missing_is_said_for_each() {
        let desk = desk("missing");
        std::fs::remove_file(desk.dir.join("lamp.pretty/R_1206.kicad_mod")).unwrap();
        std::fs::remove_file(desk.dir.join("sym-lib-table")).unwrap();
        let all = desk.compare(None);
        let problem = |name: &str| all.iter().find(|c| c.name == name).unwrap().problem.clone().unwrap_or_default();
        assert_eq!(problem("lamp:R_1206"), "There is no R_1206 in lamp.");
        assert_eq!(problem("lamp:GND"), "There is no library lamp in this project's list.");
        assert_eq!(problem("lamp:Q_Tab"), "");
    }

    #[test]
    fn another_footprint_is_in_the_schematic_too() {
        let desk = desk("swap");
        let (r1, was) = (desk.ids(Kind::Board, "lamp:R_1206")[0].clone(), desk.ids(Kind::Board, "lamp:LED_Trapezoid").len());
        let symbols = desk.ids(Kind::Sheet, "lamp:R");
        let swap = |ids: &[String], name: &str| desk.libraries.swap(&desk.places, &desk.projects, &desk.project, ids, What::Footprints, name, "Swap R1", symbols.clone());
        swap(std::slice::from_ref(&r1), "lamp:LED_Trapezoid").map_err(|e| serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(desk.ids(Kind::Board, "lamp:LED_Trapezoid").len(), was + 1);
        let fields = desk.projects.look(&desk.project, |p| Ok(kicad::fields_of(p, Some(&symbols.iter().cloned().collect())))).unwrap();
        assert!(!fields.is_empty() && fields.iter().all(|(_, f)| f.iter().any(|(n, v)| n == "Footprint" && v == "lamp:LED_Trapezoid")), "{fields:?}");
        assert!(serde_json::to_string(&swap(&[r1], "lamp:Nothing").unwrap_err()).unwrap().contains("There is no Nothing in lamp."));
    }
}
