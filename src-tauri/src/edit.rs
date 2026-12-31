//! Changes to the open projects, as the page asks for them. The work is in the library `kicad`.
//!
//! Until BoardView can save (https://github.com/danielfoord/boardview/issues/24), only a start with BOARDVIEW_EDIT set
//! can edit. Without it nothing here does anything, and BoardView only reads.

use kicad::{Edit, File, Kind, Project, Refused};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Projects(Mutex<HashMap<PathBuf, Project>>);

#[tauri::command]
pub fn can_edit() -> bool {
    std::env::var_os("BOARDVIEW_EDIT").is_some()
}

impl Projects {
    pub fn open(&self, project: &Path) {
        if can_edit() {
            self.0.lock().unwrap().entry(project.into()).or_default();
        }
    }

    pub fn close(&self, project: &Path) {
        self.0.lock().unwrap().remove(project);
    }

    /// The text of a file with changes that aren't saved. The page reads that one instead of the one on the disk.
    pub fn changed(&self, project: &Path, path: &Path) -> Option<String> {
        let projects = self.0.lock().unwrap();
        let project = projects.get(project)?;
        project.unsaved().contains(&path).then(|| project.file(path).map(File::to_string))?
    }

    /// Takes in a file that the page has read. One that can't be read here can't be edited, but the page says that itself.
    pub fn read(&self, project: &Path, path: &Path, bytes: &[u8]) {
        let Some(kind) = crate::folder::extension(path).and_then(Kind::of).filter(|_| self.0.lock().unwrap().contains_key(project)) else { return };
        let Some(file) = String::from_utf8(bytes.to_vec()).ok().and_then(|text| File::read(kind, text).ok()) else { return };
        if let Some(project) = self.0.lock().unwrap().get_mut(project) {
            project.open(path, file);
        }
    }

    fn with<T>(&self, project: &Path, work: impl FnOnce(&mut Project) -> Result<T, Refused>) -> Result<T, String> {
        let mut projects = self.0.lock().unwrap();
        work(projects.get_mut(project).ok_or("The project isn't open for editing.")?).map_err(|e| e.to_string())
    }

    pub fn any_unsaved(&self) -> bool {
        self.0.lock().unwrap().values().any(|p| !p.unsaved().is_empty())
    }
}

/// What can be undone, and what isn't saved.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Status {
    undo: Option<String>,
    redo: Option<String>,
    unsaved: Vec<PathBuf>,
}

impl Status {
    fn of(project: &Project) -> Self {
        let (undo, redo) = project.next();
        Status { undo: undo.map(Into::into), redo: redo.map(Into::into), unsaved: project.unsaved().into_iter().map(Into::into).collect() }
    }
}

/// Pieces of a file that take the place of others, for the page to do the same.
#[derive(Debug, PartialEq, Serialize)]
struct Patch {
    file: PathBuf,
    at: usize,
    remove: usize,
    insert: Vec<String>,
}

/// What has changed, never the whole file.
#[derive(Debug, PartialEq, Serialize)]
pub struct Done {
    edits: Vec<Patch>,
    /// How many pieces each of the files has now. If the page has another number, it reads the file again.
    pieces: Vec<(PathBuf, usize)>,
    status: Status,
}

impl Done {
    fn new(project: &Project, edits: Vec<Edit>) -> Self {
        let mut files: Vec<_> = edits.iter().map(|e| e.file.clone()).collect();
        files.sort();
        files.dedup();
        let pieces = files.into_iter().filter_map(|f| project.file(&f).map(|open| open.pieces().len()).map(|n| (f, n))).collect();
        let patch = |e: Edit| Patch { at: e.at, remove: e.was.len(), insert: e.now.iter().map(|t| t.to_string()).collect(), file: e.file };
        Done { pieces, edits: edits.into_iter().map(patch).collect(), status: Status::of(project) }
    }
}

#[tauri::command(async)]
pub fn edit_status(projects: State<Projects>, project: PathBuf) -> Status {
    projects.0.lock().unwrap().get(&project).map(Status::of).unwrap_or_default()
}

/// The fields of a part as they are in the files: what the page shows has variables filled in.
#[tauri::command(async)]
pub fn part_fields(projects: State<Projects>, project: PathBuf, ids: Vec<String>) -> Result<Vec<(String, String)>, String> {
    projects.with(&project, |p| kicad::part_fields(p, &ids))
}

/// `name` is what the change is called.
#[tauri::command(async)]
pub fn set_part_field(projects: State<Projects>, project: PathBuf, name: String, ids: Vec<String>, field: String, value: String) -> Result<Done, String> {
    projects.with(&project, |p| {
        let edits = p.change(&name, |work| kicad::set_part_field(work, &ids, &field, &value))?;
        Ok(Done::new(p, edits))
    })
}

#[tauri::command(async)]
pub fn undo(projects: State<Projects>, project: PathBuf) -> Result<Done, String> {
    projects.with(&project, |p| {
        let edits = p.undo().map(|(_, edits)| edits).unwrap_or_default();
        Ok(Done::new(p, edits))
    })
}

#[tauri::command(async)]
pub fn redo(projects: State<Projects>, project: PathBuf) -> Result<Done, String> {
    projects.with(&project, |p| {
        let edits = p.redo().map(|(_, edits)| edits).unwrap_or_default();
        Ok(Done::new(p, edits))
    })
}

/// Whether the app may end now. If something isn't saved, the page asks the user, and calls `close_anyway` if that is
/// what they want.
pub fn may_close(app: &AppHandle) -> bool {
    let may = !app.state::<Projects>().any_unsaved();
    if !may {
        let _ = app.emit("asked-to-close", ());
    }
    may
}

#[tauri::command]
pub fn close_anyway(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAMP: &str = "/lamp/lamp.kicad_pro";

    fn lamp() -> (Projects, PathBuf, PathBuf) {
        let (projects, project, board) = (Projects::default(), PathBuf::from(LAMP), PathBuf::from("/lamp/lamp.kicad_pcb"));
        projects.0.lock().unwrap().insert(project.clone(), Project::default());
        let text = "(kicad_pcb (version 20260206)\n\t(footprint \"R\" (uuid \"1\") (property \"Value\" \"10k\"))\n)\n";
        projects.read(&project, &board, text.as_bytes());
        (projects, project, board)
    }

    #[test]
    fn the_page_gets_what_changed_and_what_can_be_undone() {
        let (projects, project, board) = lamp();
        let ids = ["1".to_string()];
        let done = projects.with(&project, |p| p.change("Value of R1", |w| kicad::set_part_field(w, &ids, "Value", "22k")).map(|e| Done::new(p, e))).unwrap();
        let expected = serde_json::json!({
            "edits": [{"file": "/lamp/lamp.kicad_pcb", "at": 1, "remove": 1, "insert": ["\n\t(footprint \"R\" (uuid \"1\") (property \"Value\" \"22k\"))"]}],
            "pieces": [["/lamp/lamp.kicad_pcb", 2]],
            "status": {"undo": "Value of R1", "redo": null, "unsaved": ["/lamp/lamp.kicad_pcb"]},
        });
        assert_eq!(serde_json::to_value(done).unwrap(), expected);
        assert!(projects.changed(&project, &board).unwrap().contains("22k"));
        assert!(projects.any_unsaved());
        projects.with(&project, |p| Ok(p.undo().map(|_| ()))).unwrap();
        assert_eq!((projects.changed(&project, &board), projects.any_unsaved()), (None, false));
    }

    #[test]
    fn a_file_that_isnt_text_or_whose_project_was_closed_isnt_taken_in() {
        let (projects, project, _) = lamp();
        projects.read(&project, Path::new("/lamp/other.kicad_sch"), b"(kicad_sch \xff)");
        projects.close(&project);
        projects.read(&project, Path::new("/lamp/lamp.kicad_sch"), b"(kicad_sch)");
        assert_eq!(projects.with(&project, |_| Ok(())).unwrap_err(), "The project isn't open for editing.");
        assert!(projects.0.lock().unwrap().is_empty());
    }
}
