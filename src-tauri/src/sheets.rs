//! The sheets of a project, their pages, and how the border around them is drawn.

use crate::edit::{Done, Not, Projects, new_id};
use crate::watch::Watch;
use kicad::{File, Kind, Page, Said};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;

/// Adds a sheet that is on no other one. `file` is one that is there already, such as that of a sheet that was removed.
/// Otherwise it gets a new file, named like the sheet.
#[tauri::command(async)]
pub fn add_sheet(watch: State<Watch>, projects: State<Projects>, project: PathBuf, title: String, file: Option<PathBuf>) -> Result<Done, Not> {
    add(&watch, &projects, &project, &title, file)
}

fn add(watch: &Watch, projects: &Projects, project: &Path, title: &str, file: Option<PathBuf>) -> Result<Done, Not> {
    let title = title.trim();
    if let Some(file) = &file
        && (Kind::at(file) != Some(Kind::Sheet) || !file.is_file())
    {
        return Err(format!("{} isn't a sheet of KiCad's.", file.display()).into());
    }
    // One that was taken out can still be open here, and isn't on the disk if it was never saved.
    let open = projects.look(project, |p| Ok(p.files().filter(|(_, f)| !f.pieces().is_empty()).map(|(p, _)| p.to_path_buf()).collect::<Vec<_>>()))?;
    let file = file.unwrap_or_else(|| {
        // The first one has the name of the project: KiCad starts with that.
        let own = project.with_extension("kicad_sch");
        if own.exists() || open.contains(&own) { kicad::file_for(project, title, |p| p.exists() || open.iter().any(|o| o == p)) } else { own }
    });
    projects.change_files(project, watch, std::slice::from_ref(&file), &format!("New Sheet {title}"), |work| kicad::add_sheet(work, project, title, &file, &mut new_id))
}

#[tauri::command(async)]
pub fn rename_sheet(projects: State<Projects>, project: PathBuf, path: String, title: String) -> Result<Done, Not> {
    projects.change(&project, "Name of a Sheet", |work| kicad::rename_sheet(work, &project, &path, title.trim()))
}

/// `to` is its place among those beside it, from 0.
#[tauri::command(async)]
pub fn move_sheet(projects: State<Projects>, project: PathBuf, path: String, to: usize) -> Result<Done, Not> {
    projects.change(&project, "Order of the Sheets", |work| kicad::move_sheet(work, &project, &path, to))
}

/// Takes a sheet out of the project. Its file stays, unless the user wants that to go as well.
#[tauri::command(async)]
pub fn remove_sheet(projects: State<Projects>, project: PathBuf, path: String, with_file: bool) -> Result<Done, Not> {
    projects.change(&project, "Remove a Sheet", |work| kicad::remove_sheet(work, &project, &path, with_file))
}

/// What the page with a sheet's or a board's paper and title shows.
#[derive(Debug, PartialEq, Serialize)]
pub struct About {
    #[serde(flatten)]
    said: Said,
    /// The drawing sheet that the settings name. Empty for KiCad's own.
    drawing: String,
    /// Those in the project's folder.
    drawings: Vec<String>,
}

#[tauri::command(async)]
pub fn page_settings(projects: State<Projects>, project: PathBuf, file: PathBuf) -> Result<About, String> {
    about(&projects, &project, &file)
}

fn about(projects: &Projects, project: &Path, file: &Path) -> Result<About, String> {
    projects.look(project, |p| {
        let said = kicad::page(p.file(file).ok_or_else(|| format!("{} can't be edited.", file.display()))?);
        let home = project.parent().unwrap_or(Path::new(""));
        let there = std::fs::read_dir(home).into_iter().flatten().flatten().map(|e| e.path());
        let mut drawings: Vec<_> = there.chain(p.files().filter(|(_, f)| !f.pieces().is_empty()).map(|(p, _)| p.to_path_buf())).collect();
        drawings.retain(|d| Kind::at(d) == Some(Kind::DrawingSheet) && d.parent() == Some(home));
        let mut drawings: Vec<_> = drawings.iter().filter_map(|d| Some(d.file_name()?.to_string_lossy().into_owned())).collect();
        drawings.sort();
        drawings.dedup();
        Ok(About { said, drawing: p.file(project).map(kicad::drawing_sheet).unwrap_or_default(), drawings })
    })
}

/// Changes the paper and the titles of sheets and boards. `drawing` is the drawing sheet for all of them: one in the
/// project's folder by its name, a file from elsewhere, which is copied into that, or nothing for KiCad's own.
#[tauri::command(async)]
pub fn set_pages(watch: State<Watch>, projects: State<Projects>, project: PathBuf, pages: Vec<Page>, drawing: Option<String>) -> Result<Done, Not> {
    set(&watch, &projects, &project, &pages, drawing.as_deref())
}

fn set(watch: &Watch, projects: &Projects, project: &Path, pages: &[Page], drawing: Option<&str>) -> Result<Done, Not> {
    let home = project.parent().unwrap_or(Path::new(""));
    let (mut named, mut copied) = (drawing.map(str::to_string), None);
    if let Some(from) = drawing.map(Path::new).filter(|d| d.is_absolute()) {
        let text = std::fs::read_to_string(from).map_err(|e| format!("{} can't be read: {e}", from.display()))?;
        let file = Kind::at(from).filter(|k| *k == Kind::DrawingSheet).ok_or_else(|| format!("{} isn't a drawing sheet.", from.display()))?;
        let file = File::read(file, text).map_err(|e| format!("{} can't be read: {e}", from.display()))?;
        let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if from.parent() != Some(home) {
            let (path, there) = free_name(projects, project, &home.join(&name), &file)?;
            named = path.file_name().map(|n| n.to_string_lossy().into_owned());
            copied = (!there).then_some((path, file));
        } else {
            named = Some(name);
        }
    }
    if let Some((path, file)) = &copied {
        let mut nothing = file.clone();
        nothing.replace(0..file.pieces().len(), []);
        projects.begin(project, watch, path, nothing)?;
    }
    projects.change(project, "Page and Title", |work| {
        kicad::set_pages(work, pages)?;
        if let Some((path, file)) = &copied {
            work.replace(path, 0..0, file.pieces().to_vec())?;
        }
        named.as_ref().map_or(Ok(()), |d| kicad::set_drawing_sheet(work, project, d))
    })
}

/// Where a file can be copied to, and whether it is there already.
fn free_name(projects: &Projects, project: &Path, path: &Path, file: &File) -> Result<(PathBuf, bool), String> {
    let text = file.to_string();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    for n in 1.. {
        let to = if n == 1 { path.to_path_buf() } else { path.with_file_name(format!("{stem}-{n}.kicad_wks")) };
        let open = projects.look(project, |p| Ok(p.file(&to).filter(|f| !f.pieces().is_empty()).map(|f| f.to_string())))?;
        match open.or_else(|| std::fs::read_to_string(&to).ok()) {
            Some(there) if there == text => return Ok((to, true)),
            None if !to.exists() => return Ok((to, false)),
            _ => {}
        }
    }
    unreachable!("there is always another name")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save;
    use std::fs;
    use std::time::SystemTime;

    struct Lamp {
        dir: PathBuf,
        project: PathBuf,
        projects: Projects,
        watch: Watch,
    }

    /// A new project, open with its files.
    fn lamp(name: &str) -> Lamp {
        let dir = std::env::temp_dir().join(format!("boardview-sheets-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("lamp")).unwrap();
        let lamp = Lamp { project: dir.join("lamp/lamp.kicad_pro"), dir, projects: Projects::default(), watch: Watch::default() };
        lamp.projects.open(&lamp.project);
        for (ending, text) in kicad::new_project("lamp", "first") {
            let path = lamp.project.with_extension(ending);
            fs::write(&path, &text).unwrap();
            lamp.projects.read(&lamp.project, &path, Some(text.as_bytes()));
        }
        lamp
    }

    impl Lamp {
        fn names(&self) -> Vec<String> {
            self.projects
                .look(&self.project, |p| {
                    Ok(kicad::tree(&self.project, p.files()).into_iter().map(|s| format!("{} {}", s.name, s.file.file_name().unwrap().to_string_lossy())).collect())
                })
                .unwrap()
        }
        fn save(&self) {
            let changed = self.projects.changed(&self.project);
            let (_, result) = save::save(&self.project, &changed, &self.dir.join("backups"), SystemTime::now(), |_, _| ());
            assert_eq!(result, Ok(()));
            for c in changed {
                let bytes = fs::read(&c.path).ok();
                self.projects.read(&self.project, &c.path, bytes.as_deref());
            }
        }
        fn there(&self) -> Vec<String> {
            let mut all: Vec<_> =
                fs::read_dir(self.dir.join("lamp")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| !n.ends_with(".lck")).collect();
            all.sort();
            all
        }
    }

    #[test]
    fn a_sheet_is_a_file_once_it_is_saved_and_goes_again_when_that_is_undone() {
        let lamp = lamp("add");
        add(&lamp.watch, &lamp.projects, &lamp.project, " Power supply ", None).unwrap();
        assert_eq!(lamp.names(), ["Root lamp.kicad_sch", "Power supply power-supply.kicad_sch"]);
        assert_eq!(lamp.there(), ["lamp.kicad_pcb", "lamp.kicad_pro", "lamp.kicad_sch"]);
        lamp.save();
        assert_eq!(lamp.there(), ["lamp.kicad_pcb", "lamp.kicad_pro", "lamp.kicad_sch", "power-supply.kicad_sch"]);
        // A name that is taken by a file that the project doesn't have.
        fs::write(lamp.dir.join("lamp/notes.kicad_sch"), "(kicad_sch (version 20260306))").unwrap();
        add(&lamp.watch, &lamp.projects, &lamp.project, "Notes", None).unwrap();
        assert_eq!(lamp.names()[2], "Notes notes-2.kicad_sch");
        // The one that is there can be taken in itself.
        add(&lamp.watch, &lamp.projects, &lamp.project, "Old notes", Some(lamp.dir.join("lamp/notes.kicad_sch"))).unwrap();
        assert!(add(&lamp.watch, &lamp.projects, &lamp.project, "Board", Some(lamp.dir.join("lamp/lamp.kicad_pcb"))).is_err());
        (0..3).for_each(|_| drop(lamp.projects.step(&lamp.project, false).unwrap()));
        assert_eq!(lamp.names(), ["Root lamp.kicad_sch"]);
        lamp.save();
        assert_eq!(lamp.there(), ["lamp.kicad_pcb", "lamp.kicad_pro", "lamp.kicad_sch", "notes.kicad_sch"]);
        fs::remove_dir_all(&lamp.dir).unwrap();
    }

    #[test]
    fn a_file_goes_only_when_it_is_wanted_and_a_copy_is_kept() {
        let lamp = lamp("remove");
        add(&lamp.watch, &lamp.projects, &lamp.project, "Power", None).unwrap();
        lamp.save();
        let path = lamp.projects.look(&lamp.project, |p| Ok(kicad::tree(&lamp.project, p.files())[1].path.clone())).unwrap();
        let remove = |file| lamp.projects.change(&lamp.project, "Remove", |w| kicad::remove_sheet(w, &lamp.project, &path, file)).map(drop);
        remove(false).unwrap();
        lamp.save();
        assert!(lamp.there().contains(&"power.kicad_sch".into()));
        lamp.projects.step(&lamp.project, false).unwrap();
        remove(true).unwrap();
        assert!(lamp.there().contains(&"power.kicad_sch".into()), "not before it is saved");
        lamp.save();
        assert!(!lamp.there().contains(&"power.kicad_sch".into()));
        let kept = fs::read_dir(lamp.dir.join("backups"))
            .unwrap()
            .flat_map(|e| fs::read_dir(e.unwrap().path()).unwrap())
            .filter(|e| e.as_ref().unwrap().path().join("power.kicad_sch").is_file());
        assert_eq!(kept.count(), 1);
        fs::remove_dir_all(&lamp.dir).unwrap();
    }

    #[test]
    fn a_drawing_sheet_from_elsewhere_is_copied_into_the_project() {
        let lamp = lamp("drawing");
        let sheet = lamp.project.with_extension("kicad_sch");
        let (own, other) = ("( page_layout\n  (line (start 0 0) (end 5 5)) )\n", "(kicad_wks (version 20231118))\n");
        fs::create_dir_all(lamp.dir.join("more")).unwrap();
        for (path, text) in [("firm.kicad_wks", own), ("more/firm.kicad_wks", other), ("more/bad.kicad_wks", "(kicad_sch)")] {
            fs::write(lamp.dir.join(path), text).unwrap();
        }
        let from = |path: &str| lamp.dir.join(path).to_string_lossy().into_owned();
        let choose = |d: &str| set(&lamp.watch, &lamp.projects, &lamp.project, &[], Some(d)).map(drop);
        let says = || about(&lamp.projects, &lamp.project, &sheet).map(|a| (a.drawing, a.drawings)).unwrap();
        assert_eq!(says(), (String::new(), vec![]));
        choose(&from("firm.kicad_wks")).unwrap();
        assert_eq!(says(), ("firm.kicad_wks".into(), vec!["firm.kicad_wks".into()]));
        lamp.save();
        assert_eq!(fs::read_to_string(lamp.dir.join("lamp/firm.kicad_wks")).unwrap(), own);
        // Another one with the same name gets its own, and the same one isn't copied again.
        choose(&from("more/firm.kicad_wks")).unwrap();
        assert_eq!(says().0, "firm-2.kicad_wks");
        choose(&from("firm.kicad_wks")).unwrap();
        assert_eq!(says().0, "firm.kicad_wks");
        choose(&from("lamp/firm.kicad_wks")).unwrap();
        choose("").unwrap();
        assert_eq!(says().0, "");
        for wrong in ["more/bad.kicad_wks", "more/gone.kicad_wks", "lamp/lamp.kicad_sch"] {
            assert!(choose(&from(wrong)).is_err(), "{wrong}");
        }
        fs::remove_dir_all(&lamp.dir).unwrap();
    }
}
