//! Editing the symbols of libraries, and those that a schematic has of its own. The page changes a draft, which the library draws
//! and checks. Nothing else knows of it before it is saved, and then it is one change of the project, to undo like any other.

use crate::edit::{Done, Not, Projects, new_id};
use crate::index::What;
use crate::libraries::{Libraries, Listed, OpenFiles, listed, places};
use crate::places::Places;
use crate::watch::Watch;
use kicad::{Complaint, Draft, File, PinRow, PinTable, Refused, Text};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

/// Where a symbol comes from.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase", tag = "from")]
pub enum Source {
    Library {
        library: String,
        name: String,
    },
    /// The copy of a symbol on a sheet, by the sheet's file and the symbol's id.
    Sheet {
        file: PathBuf,
        id: String,
    },
}

#[derive(Debug, Serialize)]
pub struct Opened {
    draft: Draft,
    /// The one that it is from, or that the sheet says it is from.
    library: String,
    /// What it is called there.
    name: String,
    /// As the sheets have it, if it was opened from one.
    copy: Option<String>,
    /// How many symbols in the schematic are drawn as that copy.
    used: usize,
}

/// A draft as it looks now.
#[derive(Debug, Serialize)]
pub struct Drawn {
    /// For the page to draw.
    text: String,
    complaints: Vec<Complaint>,
    /// The symbol that it is drawn as.
    base: Option<Draft>,
}

pub fn said(e: Refused) -> String {
    e.to_string()
}

impl Libraries {
    fn files_of(&self, places: &Places, project: &Path, open: &OpenFiles, library: &str) -> Result<Vec<File>, String> {
        let all = listed(places, project, What::Symbols, open);
        let it = all.iter().find(|l| l.name == library).ok_or_else(|| format!("There is no library {library} in this project's list."))?;
        self.symbol_files(it.path.as_ref().ok_or_else(|| it.problems.join("\n"))?, open)
    }

    fn open_symbol(&self, places: &Places, project: &Path, open: &OpenFiles, library: &str, name: &str) -> Result<Draft, String> {
        let files = self.files_of(places, project, open, library)?;
        if files.iter().any(|f| f.look_only().is_some()) {
            return Err(format!("{library} was saved by another version of KiCad. Open it in KiCad 10 and save it there to edit it here."));
        }
        let pieces = files.iter().flat_map(|f| f.pieces());
        let found = pieces.filter(|p| p.contains(name)).filter(|p| p.trim_start().starts_with("(symbol")).find_map(|p| Draft::read(p).ok().filter(|d| d.name == name));
        found.ok_or_else(|| format!("There is no {name} in {library}."))
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(&self, places: &Places, project: &Path, open: &OpenFiles, library: &str, draft: &Draft, unit: usize, style: usize) -> Result<Drawn, String> {
        let own = draft.text().map_err(said)?;
        let (whole, base): (Text, Option<Draft>) = match &draft.like {
            None => (own, None),
            Some(like) => {
                let files = self.files_of(places, project, open, library)?;
                let base = kicad::whole_symbol(&files.iter().collect::<Vec<_>>(), like).map_err(said)?;
                (kicad::on_base(&base, &own).map_err(said)?, Some(Draft::read(&base).map_err(said)?))
            }
        };
        Ok(Drawn { text: kicad::symbol_to_draw(&whole, unit, style).map_err(said)?, complaints: kicad::complaints(draft), base })
    }
}

/// The file for a symbol: that of its library, or one of its own in a folder of them, where it can be anywhere.
fn file_for(library: &Listed, name: &str, open: &OpenFiles) -> Result<PathBuf, String> {
    let path = library.path.clone().ok_or_else(|| library.problems.join("\n"))?;
    if !library.own {
        return Err(format!("{} came with KiCad, and is replaced when KiCad is updated. Save it to a library of your own.", library.name));
    }
    if !path.is_dir() {
        return Ok(path);
    }
    let on_disk = |f: &PathBuf| std::fs::read_to_string(f).ok().and_then(|text| File::read(kicad::Kind::Symbols, text).ok());
    let has = |f: &PathBuf| open.get(f).cloned().or_else(|| on_disk(f)).is_some_and(|f| kicad::symbols([&f]).iter().any(|s| s.name == name));
    let all = crate::index::files(&path, What::Symbols).map_err(|e| crate::index::unreadable(&path, &e))?;
    let new = open.keys().filter(|f| f.parent() == Some(&path)).cloned();
    Ok(all.into_iter().map(|(f, ..)| f).chain(new).find(has).unwrap_or_else(|| path.join(format!("{name}.kicad_sym"))))
}

/// A library in the list of a project.
pub fn own(places: &Places, project: &Path, what: What, open: &OpenFiles, library: &str) -> Result<Listed, String> {
    listed(places, project, what, open).into_iter().find(|l| l.name == library).ok_or_else(|| format!("There is no library {library} in this project's list."))
}

#[tauri::command(async)]
pub fn open_symbol(app: AppHandle, libraries: State<Libraries>, projects: State<Projects>, project: PathBuf, source: Source) -> Result<Opened, String> {
    let (places, open) = (places(&app), projects.libraries(&project));
    match source {
        Source::Library { library, name } => Ok(Opened { draft: libraries.open_symbol(&places, &project, &open, &library, &name)?, library, name, copy: None, used: 0 }),
        Source::Sheet { file, id } => projects.look(&project, |p| {
            let (_, copy) = kicad::copy_of(p, &file, &id).ok_or("The symbol is no longer there.")?;
            let id = kicad::library_of(p, &file, &id).unwrap_or_default();
            let (library, name) = id.split_once(':').unwrap_or(("", &id));
            let mut draft = Draft::read(&copy).map_err(said)?;
            draft.name = name.into();
            Ok(Opened { draft, library: library.into(), name: name.into(), used: kicad::count_of(p, &copy), copy: Some(copy) })
        }),
    }
}

/// A symbol with nothing in it, or with nothing of its own but its fields.
#[tauri::command]
pub fn new_symbol(name: String) -> Draft {
    Draft::new(&name)
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn draw_symbol(
    app: AppHandle,
    libraries: State<Libraries>,
    projects: State<Projects>,
    project: PathBuf,
    library: String,
    draft: Draft,
    unit: usize,
    style: usize,
) -> Result<Drawn, String> {
    libraries.draw(&places(&app), &project, &projects.libraries(&project), &library, &draft, unit, style)
}

/// A symbol of its own, with what it had from the one that it was drawn as.
#[tauri::command(async)]
pub fn own_symbol(app: AppHandle, libraries: State<Libraries>, projects: State<Projects>, project: PathBuf, library: String, draft: Draft) -> Result<Draft, String> {
    let Some(like) = &draft.like else { return Ok(draft) };
    let files = libraries.files_of(&places(&app), &project, &projects.libraries(&project), &library)?;
    let base = kicad::whole_symbol(&files.iter().collect::<Vec<_>>(), like).map_err(said)?;
    let whole = kicad::on_base(&base, &draft.text().map_err(said)?).map_err(said)?;
    Draft::read(&whole).map_err(said)
}

/// What was copied from a datasheet or a CSV file, as pins.
#[tauri::command]
pub fn pins_in(text: String) -> PinTable {
    kicad::pins_in(&text)
}

/// A rectangle with these pins around it.
#[tauri::command]
pub fn box_symbol(draft: Draft, rows: Vec<PinRow>) -> Draft {
    kicad::boxed(&draft, &rows)
}

/// Where a part is saved.
#[derive(Debug, Deserialize)]
pub struct Goal {
    /// None for only in this schematic.
    library: Option<String>,
    /// What it is called there now, if it takes the place of that one.
    was: Option<String>,
    /// The copy in the sheets that is to be drawn as it too.
    copy: Option<String>,
}

/// With nothing for a symbol that isn't in a library.
fn save(places: &Places, watch: &Watch, projects: &Projects, project: &Path, draft: &Draft, goal: &Goal) -> Result<Done, Not> {
    let open = projects.libraries(project);
    let file = match &goal.library {
        Some(name) => Some(file_for(&own(places, project, What::Symbols, &open, name)?, goal.was.as_deref().unwrap_or(&draft.name), &open)?),
        None => None,
    };
    // In a sheet it has to be there by itself.
    if draft.like.is_some() && goal.copy.is_some() {
        return Err("A symbol that is drawn as another can't be put on the sheets like this. Give it a drawing of its own first.".to_string().into());
    }
    projects.change_libraries(project, watch, file.as_slice(), &format!("Symbol {}", draft.name), |work| {
        if let Some(file) = &file {
            kicad::put_symbol(work, file, goal.was.as_deref(), draft)?;
        }
        if let Some(copy) = &goal.copy {
            kicad::redraw(work, copy, draft, goal.library.as_deref(), &mut new_id)?;
        }
        Ok(())
    })
}

fn delete(places: &Places, watch: &Watch, projects: &Projects, project: &Path, library: &str, name: &str) -> Result<Done, Not> {
    let open = projects.libraries(project);
    let file = file_for(&own(places, project, What::Symbols, &open, library)?, name, &open)?;
    projects.change_libraries(project, watch, std::slice::from_ref(&file), &format!("Delete {name}"), |work| kicad::remove_symbol(work, &file, name))
}

#[tauri::command(async)]
pub fn save_symbol(app: AppHandle, watch: State<Watch>, projects: State<Projects>, project: PathBuf, draft: Draft, goal: Goal) -> Result<Done, Not> {
    save(&places(&app), &watch, &projects, &project, &draft, &goal)
}

#[tauri::command(async)]
pub fn delete_symbol(app: AppHandle, watch: State<Watch>, projects: State<Projects>, project: PathBuf, library: String, name: String) -> Result<Done, Not> {
    delete(&places(&app), &watch, &projects, &project, &library, &name)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Desk {
        dir: PathBuf,
        places: Places,
        project: PathBuf,
        projects: Projects,
        watch: Watch,
        libraries: Libraries,
    }

    /// The example, a KiCad with one library, and one of the user's that is a folder with a file for each symbol.
    fn desk(name: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("boardview-parts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["lamp", "config", "mine", "kicad/template", "kicad/symbols"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/night-light");
        for file in std::fs::read_dir(&example).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
            std::fs::copy(&file, dir.join("lamp").join(file.file_name().unwrap())).unwrap();
        }
        std::fs::copy(example.join("lamp.kicad_sym"), dir.join("kicad/symbols/Device.kicad_sym")).unwrap();
        let uri = |path: &str| dir.join(path).display().to_string().replace('\\', "/");
        let (kicads, mine) = (uri("kicad/symbols/Device.kicad_sym"), uri("mine"));
        std::fs::write(
            dir.join("config/sym-lib-table"),
            format!("(sym_lib_table (version 7) (lib (name \"Device\") (type \"KiCad\") (uri \"{kicads}\")) (lib (name \"mine\") (type \"KiCad\") (uri \"{mine}\")))"),
        )
        .unwrap();
        let (places, project, projects) = (Places::of(Some(dir.join("config")), Some(dir.join("kicad"))), dir.join("lamp/night-light.kicad_pro"), Projects::default());
        projects.open(&project);
        for sheet in ["night-light.kicad_sch", "channel.kicad_sch"].map(|f| dir.join("lamp").join(f)) {
            projects.read(&project, &sheet, Some(&std::fs::read(&sheet).unwrap()));
        }
        Desk { dir, places, project, projects, watch: Watch::default(), libraries: Libraries::default() }
    }

    impl Desk {
        fn open(&self, library: &str, name: &str) -> Result<Draft, String> {
            self.libraries.open_symbol(&self.places, &self.project, &self.projects.libraries(&self.project), library, name)
        }

        fn save(&self, draft: &Draft, library: Option<&str>, was: Option<&str>, copy: Option<&str>) -> Result<(), String> {
            let goal = Goal { library: library.map(Into::into), was: was.map(Into::into), copy: copy.map(Into::into) };
            save(&self.places, &self.watch, &self.projects, &self.project, draft, &goal).map(|_| ()).map_err(|e| serde_json::to_string(&e).unwrap())
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn kicads_own_libraries_stay_as_they_are_and_a_changed_symbol_goes_into_one_of_the_users() {
        let desk = desk("kicads");
        let mut draft = desk.open("Device", "R").unwrap();
        draft.name = "R_Mine".into();
        assert!(desk.save(&draft, Some("Device"), None, None).unwrap_err().contains("Save it to a library of your own"));
        // In a folder each has a file of its own, which isn't on the disk before the project is saved.
        desk.save(&draft, Some("mine"), None, None).unwrap();
        assert_eq!(desk.open("mine", "R_Mine").unwrap().name, "R_Mine");
        draft.numbers_hidden = false;
        desk.save(&draft, Some("mine"), Some("R_Mine"), None).unwrap();
        assert!(!desk.open("mine", "R_Mine").unwrap().numbers_hidden, "it is changed in its own file");
        assert!(!desk.dir.join("mine/R_Mine.kicad_sym").exists());
        desk.save(&draft, Some("lamp"), None, None).unwrap();
        assert_eq!(desk.open("lamp", "R_Mine").unwrap().items.len(), draft.items.len());
        assert!(desk.save(&draft, Some("lamp"), None, None).unwrap_err().contains("already"));
    }

    #[test]
    fn a_symbol_goes_out_of_its_library_unless_another_is_drawn_as_it() {
        let desk = desk("out");
        let mut child = Draft::new("R_Small");
        child.like = Some("R".into());
        desk.save(&child, Some("lamp"), None, None).unwrap();
        let drawn = desk.libraries.draw(&desk.places, &desk.project, &desk.projects.libraries(&desk.project), "lamp", &child, 1, 1).unwrap();
        assert!(drawn.text.contains("(pin passive line") && drawn.base.is_some_and(|b| b.name == "R"), "it looks like the other one");
        let out = |name: &str| delete(&desk.places, &desk.watch, &desk.projects, &desk.project, "lamp", name).map(|_| ()).map_err(|e| serde_json::to_string(&e).unwrap());
        assert!(out("R").unwrap_err().contains("R_Small is drawn as it"));
        out("R_Small").unwrap();
        out("R").unwrap();
        assert!(desk.open("lamp", "R").is_err() && desk.open("lamp", "C").is_ok());
    }

    #[test]
    fn a_symbol_of_the_schematic_is_changed_there_or_with_its_library() {
        for library in [None, Some("lamp")] {
            let desk = desk(if library.is_some() { "both" } else { "sheet" });
            let sheet = desk.dir.join("lamp/night-light.kicad_sch");
            let look = |p: &kicad::Project| {
                let piece = p.file(&sheet).unwrap().pieces().iter().find(|t| t.contains("(lib_id \"lamp:BUF2\")")).unwrap();
                let id = &piece.split("(uuid \"").nth(1).unwrap()[..36];
                let copy = kicad::copy_of(p, &sheet, id).unwrap().1;
                Ok((kicad::count_of(p, &copy), copy))
            };
            let (used, copy) = desk.projects.look(&desk.project, look).unwrap();
            assert_eq!(used, 3, "three units of one part");
            let mut draft = Draft::read(&copy).unwrap();
            (draft.name, draft.numbers_hidden) = ("BUF2".into(), true);
            desk.save(&draft, library, library.map(|_| "BUF2"), Some(&copy)).unwrap();
            let now = desk.projects.look(&desk.project, look).unwrap();
            assert!(now.0 == 3 && Draft::read(&now.1).unwrap().numbers_hidden, "all of them look like it");
            assert_eq!(desk.open("lamp", "BUF2").unwrap().numbers_hidden, library.is_some());
        }
    }
}
