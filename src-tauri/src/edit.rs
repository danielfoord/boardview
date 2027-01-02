//! Changes to the open projects, as the page asks for them, and saving them. The changes are made by the library `kicad`.
//!
//! With the switch to only look, no project is opened here, and nothing here does anything.

use crate::fills::Fills;
use crate::save::{self, Changed, Digest, Stopped};
use crate::unsaved::{self, Record, Unsaved};
use crate::watch::Watch;
use crate::{lock, settings};
use kicad::{Act, Edit, Fields, File, Kind, Project, Refused, Set, Target, Work};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

/// A project with what is known of its files on the disk.
#[derive(Default)]
struct Open {
    project: Project,
    /// What each file was when it was read or written. Only that is written over.
    disk: HashMap<PathBuf, Digest>,
    /// The boards as they were when their zones were filled. None if that is longer ago than they were read.
    filled: HashMap<PathBuf, Option<File>>,
    /// Files with changes here that somebody else has changed too, and what they are now. The user has to choose.
    other: BTreeMap<PathBuf, Digest>,
    /// Files with a lock of BoardView.
    locks: BTreeSet<PathBuf>,
    /// The user wants to edit although somebody else has a file open.
    anyway: bool,
    /// Counts its states, for what is kept in case of a crash.
    state: u64,
    /// What the changes were called that came back after a crash.
    restored: Vec<String>,
}

#[derive(Default)]
pub struct Projects {
    open: Mutex<HashMap<PathBuf, Open>>,
    only_look: AtomicBool,
    fills: Fills,
}

#[tauri::command]
pub fn only_look(projects: State<Projects>) -> bool {
    projects.only_look.load(Ordering::Relaxed)
}

/// Turns editing off or on, also for the next start. The page reads its projects again after that.
#[tauri::command(async)]
pub fn set_only_look(app: AppHandle, projects: State<Projects>, only_look: bool) -> Result<(), String> {
    projects.set_only_look(only_look)?;
    let Some(dir) = settings::dir(&app) else { return Ok(()) };
    settings::Settings::change(&dir, |s| s.only_look = only_look).map_err(|e| format!("Can't remember that for the next time: {e}"))
}

/// Why something wasn't done, for the page.
#[derive(Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Not {
    /// The page shows it.
    Why(String),
    /// Somebody else has a file open. The page asks, and calls `edit_anyway` if that is what the user wants.
    Held { held: String },
}

impl From<Refused> for Not {
    fn from(why: Refused) -> Self {
        Not::Why(why.to_string())
    }
}

/// The file whose lock says that `file` is open. KiCad locks the board, and of the sheets only the first.
fn locked_by(project: &Path, file: &Path) -> PathBuf {
    let first = project.with_extension("kicad_sch");
    if file.extension() == first.extension() && first.exists() { first } else { file.into() }
}

/// Whether somebody else has one of the files open.
fn others<'a>(project: &Path, files: impl Iterator<Item = &'a Path>) -> Result<(), Not> {
    let locks: BTreeSet<_> = files.map(|f| locked_by(project, f)).collect();
    let held = locks.iter().filter_map(|f| lock::held(f).map(|who| format!("{} is open: {who}", f.file_name().unwrap_or_default().to_string_lossy())));
    let held = held.collect::<Vec<_>>().join("\n");
    if held.is_empty() { Ok(()) } else { Err(Not::Held { held }) }
}

impl Open {
    fn file(kind: Option<Kind>, bytes: &[u8]) -> Option<File> {
        File::read(kind?, String::from_utf8(bytes.to_vec()).ok()?).ok()
    }

    fn unsaved(&self, path: &Path) -> bool {
        self.project.unsaved().contains(&path)
    }

    /// Takes in what is on the disk now, and gives the text to go on with if that is another: the one with the changes
    /// that aren't saved.
    fn read(&mut self, path: &Path, bytes: Option<&[u8]>, fills: &Fills) -> Option<String> {
        let now = bytes.map(save::digest);
        let file = bytes.and_then(|b| Self::file(Kind::at(path), b));
        if self.unsaved(path) {
            let mine = self.project.file(path)?;
            // Somebody else can have made the same change.
            if !file.as_ref().is_some_and(|f| f.to_string() == mine.to_string()) {
                if self.disk.get(path) == Some(&now) {
                    self.other.remove(path);
                } else {
                    self.other.insert(path.into(), now);
                }
                return Some(mine.to_string());
            }
        }
        self.other.remove(path);
        self.disk.insert(path.into(), now);
        // One that can't be read here can't be edited, but the page says that itself.
        if let Some(file) = file {
            if file.kind() == Kind::Board {
                self.filled.insert(path.into(), (!fills.out_of_date(&now)).then(|| file.clone()));
            }
            self.project.open(path, file);
        }
        None
    }

    /// Has a file ready to be changed that the page doesn't read, as it is on the disk now. One that isn't there yet has
    /// nothing in it.
    fn open_file(&mut self, path: &Path, fills: &Fills) -> Result<(), String> {
        let kind = Kind::at(path).filter(|k| k.can_begin()).ok_or_else(|| format!("{} isn't a library or a sheet", path.display()))?;
        let bytes = match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{} can't be read: {e}", path.display())),
        };
        if let Some(bytes) = &bytes {
            let text = std::str::from_utf8(bytes).map_err(|_| format!("{} isn't text", path.display()))?;
            File::read(kind, text.into()).map_err(|e| format!("{} can't be read: {e}", path.display()))?;
        }
        self.read(path, bytes.as_deref(), fills);
        if bytes.is_none() && !self.unsaved(path) {
            self.project.open(path, kicad::nothing(kind));
        }
        Ok(())
    }

    /// What was kept of libraries, and of sheets that weren't saved once, can only be compared with them once they are open.
    fn open_recorded(&mut self, record: &Record, fills: &Fills) {
        for f in &record.files {
            if !Kind::at(&f.path).is_some_and(Kind::can_begin) || self.project.file(&f.path).is_some() {
                continue;
            }
            let _ = self.open_file(&f.path, fills);
        }
    }

    /// Call after anything has changed. Has a lock for what isn't saved, and for nothing else.
    fn settle(&mut self, project: &Path) {
        self.state += 1;
        // KiCad has no locks for libraries.
        let own = |f: &&Path| !Kind::at(f).is_some_and(Kind::is_library);
        let wanted: BTreeSet<_> = self.project.unsaved().into_iter().filter(own).map(|f| locked_by(project, f)).collect();
        self.locks.iter().filter(|f| !wanted.contains(*f)).for_each(|f| lock::release(f));
        self.locks = wanted.into_iter().filter(|f| self.locks.contains(f) || lock::take(f)).collect();
    }

    fn change(&mut self, project: &Path, name: &str, work: impl FnOnce(&mut Work) -> Result<(), Refused>) -> Result<Done, Not> {
        let (anyway, before): (_, BTreeSet<PathBuf>) = (self.anyway, self.project.unsaved().into_iter().map(Into::into).collect());
        // Only once it is made does it say which files it is about. It is taken back if one of them is open elsewhere.
        let edits = self.project.change(name, |w| {
            work(w)?;
            if anyway { Ok(()) } else { others(project, w.changed().filter(|f| !before.contains(*f))) }
        })?;
        self.settle(project);
        Ok(Done::new(self, edits))
    }

    fn step(&mut self, project: &Path, redo: bool) -> Result<Done, Not> {
        if !self.anyway {
            others(project, self.project.about(redo).into_iter().filter(|f| !self.unsaved(f)))?;
        }
        let step = if redo { self.project.redo() } else { self.project.undo() };
        self.settle(project);
        Ok(Done::new(self, step.map(|(_, edits)| edits).unwrap_or_default()))
    }

    /// The boards with zones whose copper no longer fits what is around it.
    fn unfilled(&self) -> Vec<PathBuf> {
        let old = self.filled.iter().filter(|(path, then)| self.project.file(path).is_some_and(|now| then.as_ref().is_none_or(|then| kicad::out_of_date(then, now))));
        old.map(|(path, _)| path.clone()).collect()
    }

    /// What there is to save.
    fn changed(&self) -> Vec<Changed> {
        let of = |path: &Path| Some(Changed { path: path.into(), file: self.project.file(path)?.clone(), expected: self.disk.get(path).copied()? });
        self.project.unsaved().into_iter().filter_map(of).collect()
    }

    /// What to keep in case of a crash. None if everything is saved.
    fn record(&self, project: &Path) -> Option<Record> {
        let files: Vec<_> = self.changed().into_iter().map(|c| unsaved::Changed { path: c.path, base: c.expected, text: c.file.to_string() }).collect();
        let names = self.project.since().into_iter().flat_map(|n| if n == RESTORED { self.restored.clone() } else { vec![n] }).collect();
        (!files.is_empty()).then(|| Record { project: project.into(), when: unsaved::millis(SystemTime::now()), names, files })
    }

    /// Whether the files here are already what the record would make of them.
    fn has(&self, record: &Record) -> bool {
        record.files.iter().all(|f| self.project.file(&f.path).is_some_and(|open| open.to_string() == f.text))
    }

    /// The files that are no longer what the changes in the record were made to.
    fn moved_on(&self, record: &Record) -> Vec<PathBuf> {
        record.files.iter().filter(|f| self.disk.get(&f.path) != Some(&f.base)).map(|f| f.path.clone()).collect()
    }

    /// Makes the changes in the record again, as one that can be undone. For files that somebody else has changed since,
    /// the user has to choose.
    fn restore(&mut self, project: &Path, record: &Record) -> Result<Done, Not> {
        if !self.project.unsaved().is_empty() {
            return Err("There are other changes by now. Save or undo them first.".to_string().into());
        }
        let moved_on = self.moved_on(record);
        self.change(project, RESTORED, |work| {
            for f in &record.files {
                let file = Self::file(Kind::at(&f.path), f.text.as_bytes());
                kicad::set_file(work, &f.path, &file.ok_or_else(|| Refused::NotOpen(f.path.clone()))?)?;
            }
            Ok(())
        })
        .map(|mut done| {
            self.restored = record.names.clone();
            let unsaved: Vec<_> = self.project.unsaved().into_iter().map(PathBuf::from).collect();
            self.other = moved_on.into_iter().filter(|f| unsaved.contains(f)).map(|f| (f.clone(), self.disk.get(&f).copied().flatten())).collect();
            done.status = Status::of(self);
            done
        })
    }
}

/// What the changes are called that come back after a crash.
const RESTORED: &str = "Restored Changes";

impl Projects {
    pub fn open(&self, project: &Path) {
        let mut open = self.open.lock().unwrap();
        if !self.only_look.load(Ordering::Relaxed) {
            open.entry(project.into()).or_default();
        }
    }

    pub fn close(&self, project: &Path) {
        if let Some(open) = self.open.lock().unwrap().remove(project) {
            open.locks.iter().for_each(|f| lock::release(f));
        }
    }

    /// Call before the app ends: nobody has the files open then.
    pub fn close_all(&self) {
        self.open.lock().unwrap().drain().for_each(|(_, open)| open.locks.iter().for_each(|f| lock::release(f)));
    }

    /// Takes in a file that the page reads, or that it is gone. Gives the text with the changes that aren't saved, if there are any.
    pub fn read(&self, project: &Path, path: &Path, bytes: Option<&[u8]>) -> Option<String> {
        let mut projects = self.open.lock().unwrap();
        let open = projects.get_mut(project)?;
        let unsaved = open.unsaved(path);
        let text = open.read(path, bytes, &self.fills);
        if open.unsaved(path) != unsaved {
            open.settle(project);
        }
        text
    }

    /// The tables and libraries that are open, with the changes that aren't saved.
    pub fn libraries(&self, project: &Path) -> crate::libraries::OpenFiles {
        let projects = self.open.lock().unwrap();
        let files = projects.get(project).into_iter().flat_map(|p| p.project.files());
        files.filter(|(_, f)| f.kind().is_library()).map(|(p, f)| (p.to_path_buf(), f.clone())).collect()
    }

    #[cfg(test)]
    pub fn changed(&self, project: &Path) -> Vec<Changed> {
        self.with(project, |p| Ok::<_, String>(p.changed())).unwrap()
    }

    /// Reads what a project has open.
    pub fn look<T>(&self, project: &Path, work: impl FnOnce(&Project) -> Result<T, String>) -> Result<T, String> {
        self.with(project, |p| work(&p.project))
    }

    /// Looks at the libraries again that are open. Call when the page reads a project's files again.
    pub fn read_libraries(&self, project: &Path, watch: &Watch) {
        for path in self.libraries(project).into_keys() {
            watch.read(project, &path);
            let read = self.with(project, |p| {
                p.open_file(&path, &self.fills)?;
                p.settle(project);
                Ok::<_, String>(())
            });
            if let Err(why) = read {
                eprintln!("[boardview] error: {why}");
            }
        }
    }

    /// Opens a file that is to be made, with nothing in it yet.
    pub fn begin(&self, project: &Path, watch: &Watch, path: &Path, nothing: File) -> Result<(), String> {
        watch.read(project, path);
        self.with(project, |p| {
            p.read(path, None, &self.fills);
            p.project.open(path, nothing);
            Ok(())
        })
    }

    /// Changes libraries, tables or sheets. They don't have to be open, or there.
    pub fn change_files(&self, project: &Path, watch: &Watch, files: &[PathBuf], name: &str, work: impl FnOnce(&mut Work) -> Result<(), Refused>) -> Result<Done, Not> {
        self.with(project, |p| {
            for file in files {
                watch.read(project, file);
                p.open_file(file, &self.fills)?;
            }
            p.change(project, name, work)
        })
    }

    /// Undoes the last change, or makes the next one again.
    pub fn step(&self, project: &Path, again: bool) -> Result<Done, Not> {
        self.with(project, |p| p.step(project, again))
    }

    pub fn change(&self, project: &Path, name: &str, work: impl FnOnce(&mut Work) -> Result<(), Refused>) -> Result<Done, Not> {
        self.with(project, |p| p.change(project, name, work))
    }

    /// What would come of a change. Nothing is changed.
    pub fn try_out<T>(&self, project: &Path, work: impl FnOnce(&mut Work) -> Result<T, Refused>) -> Result<T, String> {
        self.with(project, |p| match p.project.change("", |w| Err(work(w))) {
            Ok(_) => unreachable!("it always says what came of it"),
            Err(said) => said.map_err(|e| e.to_string()),
        })
    }

    fn with<T, E: From<String>>(&self, project: &Path, work: impl FnOnce(&mut Open) -> Result<T, E>) -> Result<T, E> {
        let mut projects = self.open.lock().unwrap();
        work(projects.get_mut(project).ok_or_else(|| "The project isn't open for editing.".to_string())?)
    }

    /// Of the projects whose state isn't one of those in `kept`.
    fn records(&self, kept: &HashMap<PathBuf, u64>) -> Vec<(PathBuf, u64, Option<Record>)> {
        let projects = self.open.lock().unwrap();
        projects.iter().filter(|(path, p)| kept.get(*path).copied().unwrap_or(0) != p.state).map(|(path, p)| (path.clone(), p.state, p.record(path))).collect()
    }

    pub fn any_unsaved(&self) -> bool {
        self.open.lock().unwrap().values().any(|p| !p.project.unsaved().is_empty())
    }

    /// Fails if there is something to save.
    fn set_only_look(&self, only_look: bool) -> Result<(), String> {
        let mut open = self.open.lock().unwrap();
        if only_look {
            if open.values().any(|p| !p.project.unsaved().is_empty()) {
                return Err("There are changes that aren't saved. Save or undo them first.".into());
            }
            open.clear();
        }
        self.only_look.store(only_look, Ordering::Relaxed);
        Ok(())
    }
}

impl From<String> for Not {
    fn from(why: String) -> Self {
        Not::Why(why)
    }
}

/// What can be undone, and what isn't saved.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Status {
    undo: Option<String>,
    redo: Option<String>,
    unsaved: Vec<PathBuf>,
    /// Those of them that somebody else has changed since they were read.
    changed: Vec<PathBuf>,
    /// The boards with zones whose copper no longer fits what is around it. Nothing may be made from them.
    unfilled: Vec<PathBuf>,
}

impl Status {
    fn of(open: &Open) -> Self {
        let (undo, redo) = open.project.next();
        let unsaved = open.project.unsaved().into_iter().map(Into::into).collect();
        Status { undo: undo.map(Into::into), redo: redo.map(Into::into), unsaved, changed: open.other.keys().cloned().collect(), unfilled: open.unfilled() }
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
    fn new(open: &Open, edits: Vec<Edit>) -> Self {
        let project = &open.project;
        let mut files: Vec<_> = edits.iter().map(|e| e.file.clone()).collect();
        files.sort();
        files.dedup();
        let pieces = files.into_iter().filter_map(|f| project.file(&f).map(|file| file.pieces().len()).map(|n| (f, n))).collect();
        let patch = |e: Edit| Patch { at: e.at, remove: e.was.len(), insert: e.now.iter().map(|t| t.to_string()).collect(), file: e.file };
        Done { pieces, edits: edits.into_iter().map(patch).collect(), status: Status::of(open) }
    }
}

#[tauri::command(async)]
pub fn edit_status(projects: State<Projects>, project: PathBuf) -> Status {
    projects.open.lock().unwrap().get(&project).map(Status::of).unwrap_or_default()
}

/// The fields of symbols and footprints by their ids, or of all of them, as they are in the files: what the page shows
/// has variables filled in.
#[tauri::command(async)]
pub fn fields(projects: State<Projects>, project: PathBuf, ids: Option<HashSet<String>>) -> Result<Vec<(String, Fields)>, String> {
    projects.with(&project, |p| Ok(kicad::fields_of(&p.project, ids.as_ref())))
}

/// `name` is what the change is called.
#[tauri::command(async)]
pub fn set_fields(projects: State<Projects>, project: PathBuf, name: String, sets: Vec<Set>) -> Result<Done, Not> {
    projects.with(&project, |p| p.change(&project, &name, |work| kicad::set_fields(work, &sets, &mut new_id)))
}

/// `id` is the footprint that is meant, if there are several with that reference.
#[tauri::command(async)]
pub fn set_reference(projects: State<Projects>, project: PathBuf, name: String, was: String, now: String, id: Option<String>) -> Result<Done, Not> {
    projects.with(&project, |p| p.change(&project, &name, |work| kicad::set_reference(work, &was, &now, id.as_deref())))
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Moves, turns, removes or adds things in one file.
#[tauri::command(async)]
pub fn act(projects: State<Projects>, project: PathBuf, name: String, file: PathBuf, acts: Vec<Act>) -> Result<Done, Not> {
    projects.with(&project, |p| p.change(&project, &name, |work| kicad::act(work, &file, &acts)))
}

/// Things in a file as text for the clipboard. `sheet` are the ids down to the sheet that shows.
#[tauri::command(async)]
pub fn copy(projects: State<Projects>, project: PathBuf, file: PathBuf, ids: Vec<String>, sheet: String) -> Result<String, String> {
    projects.with(&project, |p| kicad::copy(&p.project, &file, &ids, &sheet).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
pub fn set_clipboard(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard().write_text(text).map_err(|e| format!("It could not be put on the clipboard: {e}"))
}

/// More than this is a slip of the finger.
const MOST_COPIES: usize = 1000;

/// What is on the clipboard, with new ids and free references for each of several copies. `sheets` are the places where
/// the sheet is used, the one that shows first.
#[tauri::command(async)]
pub fn prepare_paste(projects: State<Projects>, project: PathBuf, file: PathBuf, text: String, sheets: Vec<String>, keep: bool, times: usize) -> Result<Vec<String>, String> {
    let name = project.file_stem().unwrap_or_default().to_string_lossy();
    let to = Target { file: &file, project: &name, sheets: &sheets, keep };
    projects.with(&project, |p| kicad::prepare(&p.project, &text, &to, times.min(MOST_COPIES), &mut new_id).map_err(|e| e.to_string()))
}

/// Another unit of a part that is on a sheet already, as text to paste.
#[tauri::command(async)]
pub fn unit_to_place(projects: State<Projects>, project: PathBuf, file: PathBuf, sheets: Vec<String>, reference: String, unit: usize) -> Result<String, String> {
    let name = project.file_stem().unwrap_or_default().to_string_lossy();
    let to = Target { file: &file, project: &name, sheets: &sheets, keep: false };
    projects.with(&project, |p| kicad::unit_to_place(&p.project, &to, &reference, unit).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
pub fn undo(projects: State<Projects>, project: PathBuf) -> Result<Done, Not> {
    projects.step(&project, false)
}

#[tauri::command(async)]
pub fn redo(projects: State<Projects>, project: PathBuf) -> Result<Done, Not> {
    projects.step(&project, true)
}

/// Until the project is closed, nobody asks again whether somebody else has it open.
#[tauri::command(async)]
pub fn edit_anyway(projects: State<Projects>, project: PathBuf) -> Result<(), String> {
    projects.with(&project, |p| {
        p.anyway = true;
        Ok(())
    })
}

/// How saving went. If `why` is there it didn't, or not for every file.
#[derive(Serialize)]
pub struct Saved {
    status: Status,
    why: Option<String>,
}

/// Where the changes that aren't saved are kept.
fn unsaved_in(app: &AppHandle) -> Option<PathBuf> {
    settings::store(app).map(|d| d.join("unsaved"))
}

fn keep_unsaved(app: &AppHandle) {
    let Some(all) = unsaved_in(app) else { return };
    let projects = app.state::<Projects>();
    if let Err(e) = app.state::<Unsaved>().keep(&all, |kept| projects.records(kept)) {
        // The user can still save. It is tried again after the next change.
        eprintln!("[boardview] error: can't keep the changes that aren't saved: {e}");
    }
}

/// Keeps what isn't saved every few seconds.
pub fn run(app: AppHandle) {
    let only_look = settings::dir(&app).is_some_and(|d| settings::Settings::read(&d).only_look);
    app.state::<Projects>().only_look.store(only_look, Ordering::Relaxed);
    if let Some(data) = settings::store(&app) {
        app.state::<Projects>().fills.read(&data);
    }
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(unsaved::EVERY);
            keep_unsaved(&app);
        }
    });
}

/// Changes that BoardView couldn't save before it ended.
#[derive(Serialize)]
pub struct Offer {
    record: PathBuf,
    when: u64,
    names: Vec<String>,
    /// The files that have changed since.
    changed: Vec<PathBuf>,
}

/// Those to an open project, whose files the page has read.
#[tauri::command(async)]
pub fn unsaved_before(app: AppHandle, projects: State<Projects>, unsaved: State<Unsaved>, project: PathBuf) -> Option<Offer> {
    let left = unsaved.left(&unsaved_in(&app)?).into_iter().filter(|(_, r)| r.project == project);
    let fills = &projects.fills;
    let mut projects = projects.open.lock().unwrap();
    let open = projects.get_mut(&project)?;
    for (path, r) in left {
        open.open_recorded(&r, fills);
        // It crashed just after it was saved.
        if !open.has(&r) {
            return Some(Offer { changed: open.moved_on(&r), record: path, when: r.when, names: r.names });
        }
        unsaved::remove(&path);
    }
    None
}

/// The other projects that have some, for the page to say so.
#[tauri::command(async)]
pub fn unsaved_elsewhere(app: AppHandle, projects: State<Projects>, unsaved: State<Unsaved>, project: Option<PathBuf>) -> Vec<PathBuf> {
    let left = unsaved_in(&app).filter(|_| !projects.only_look.load(Ordering::Relaxed)).map(|all| unsaved.left(&all)).unwrap_or_default();
    let others: BTreeSet<_> = left.into_iter().map(|(_, r)| r.project).filter(|p| Some(p) != project.as_ref() && p.exists()).collect();
    others.into_iter().collect()
}

#[tauri::command(async)]
pub fn restore(app: AppHandle, projects: State<Projects>, unsaved: State<Unsaved>, project: PathBuf, record: PathBuf) -> Result<Done, Not> {
    let left = unsaved_in(&app).map(|all| unsaved.left(&all)).unwrap_or_default();
    let (path, found) = left.into_iter().find(|(p, r)| *p == record && r.project == project).ok_or_else(|| "The changes are no longer there.".to_string())?;
    let done = projects.with(&project, |p| {
        p.open_recorded(&found, &projects.fills);
        p.restore(&project, &found)
    })?;
    // It goes only once it is among those of this BoardView.
    keep_unsaved(&app);
    if unsaved.has(&project) {
        unsaved::remove(&path);
    }
    Ok(done)
}

fn backups(app: &AppHandle) -> Result<PathBuf, String> {
    settings::store(app).map(|d| d.join("backups")).ok_or_else(|| "There is no folder to keep the versions before in.".into())
}

/// Writes what isn't saved. Nothing is written if somebody else has changed one of the files: `status.changed` has those then.
#[tauri::command(async)]
pub fn save_project(app: AppHandle, watch: State<Watch>, projects: State<Projects>, unsaved: State<Unsaved>, project: PathBuf) -> Result<Saved, String> {
    let files = projects.with(&project, |p| Ok::<_, String>(p.changed()))?;
    // Not locked while it writes, which can take long. The page waits with other changes to this project.
    let backups = backups(&app)?;
    let folders: Vec<PathBuf> = files.iter().flat_map(|f| crate::libraries::new_folders(&project, &f.path, &f.file)).collect();
    save::make_folders(&folders)?;
    let (written, result) = save::save(&project, &files, &backups, SystemTime::now(), |path, new| watch.wrote(&project, path, new));
    projects
        .with(&project, |p| {
            let unfilled = p.unfilled();
            for w in written {
                if let Some(digest) = w.digest.filter(|_| unfilled.contains(&w.path))
                    && let Err(e) = projects.fills.add(settings::store(&app).as_deref(), &digest)
                {
                    eprintln!("[boardview] error: can't remember that the zones of {} have to be filled: {e}", w.path.display());
                }
                if let Some(f) = files.iter().find(|f| f.path == w.path) {
                    p.project.saved(&w.path, f.file.clone());
                }
                p.disk.insert(w.path, w.digest);
            }
            let why = match result {
                Ok(()) => None,
                Err(Stopped::Changed(files)) => {
                    p.other = files.into_iter().collect();
                    None
                }
                Err(Stopped::Failed(why)) => Some(why),
            };
            p.settle(&project);
            Ok(Saved { status: Status::of(p), why })
        })
        .inspect(|saved| {
            if saved.status.unsaved.is_empty() {
                unsaved.forget(&project, || ());
                // The user went on without what an earlier BoardView couldn't save. A copy stays with those of the versions before.
                for (path, r) in unsaved_in(&app).map(|all| unsaved.left(&all)).unwrap_or_default().into_iter().filter(|(_, r)| r.project == project) {
                    if save::keep_texts(&project, r.files.iter().map(|f| (f.path.as_path(), f.text.as_str())), &backups, SystemTime::now()).is_ok() {
                        unsaved::remove(&path);
                    }
                }
            }
        })
}

/// Of files that somebody else has changed, those here are the ones to go on with. The next time it is saved they take
/// the place of the others, of which a copy is kept.
#[tauri::command(async)]
pub fn keep_mine(projects: State<Projects>, project: PathBuf) -> Result<Status, String> {
    projects.with(&project, |p| {
        for (path, now) in std::mem::take(&mut p.other) {
            p.project.keep(&path);
            p.disk.insert(path, now);
        }
        p.settle(&project);
        Ok(Status::of(p))
    })
}

/// Lets go of all changes that aren't saved. A copy of the files with them is kept. The page reads the project again.
#[tauri::command(async)]
pub fn take_theirs(app: AppHandle, projects: State<Projects>, unsaved: State<Unsaved>, project: PathBuf) -> Result<(), String> {
    let backups = backups(&app)?;
    let take = |p: &mut Open| {
        let changed = p.changed();
        let mine: Vec<_> = changed.iter().map(|c| (c.path.as_path(), c.file.to_string())).collect();
        save::keep_texts(&project, mine.iter().map(|(p, t)| (*p, t.as_str())), &backups, SystemTime::now())
            .map_err(|e| format!("Your version can't be kept in {}: {e}. Nothing has changed.", backups.display()))?;
        let anyway = p.anyway;
        p.locks.iter().for_each(|f| lock::release(f));
        *p = Open { anyway, ..Open::default() };
        Ok(())
    };
    unsaved.forget(&project, || projects.with(&project, take))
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

    const BOARD: &str = "(kicad_pcb (version 20260206)\n\t(footprint \"R\" (uuid \"1\") (property \"Value\" \"10k\"))\n)\n";

    /// A project in a folder of its own, open with its board.
    fn lamp(name: &str) -> (Projects, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("boardview-edit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (projects, project, board) = (Projects::default(), dir.join("lamp.kicad_pro"), dir.join("lamp.kicad_pcb"));
        projects.open.lock().unwrap().insert(project.clone(), Open::default());
        std::fs::write(&board, BOARD).unwrap();
        assert_eq!(projects.read(&project, &board, Some(BOARD.as_bytes())), None);
        (projects, project, board)
    }

    fn set(projects: &Projects, project: &Path, value: &str) -> Result<Done, Not> {
        projects.with(project, |p| {
            p.change(project, "Value of R1", |w| kicad::set_fields(w, &[Set { ids: vec!["1".into()], field: "Value".into(), value: value.into() }], &mut new_id))
        })
    }

    fn status(projects: &Projects, project: &Path) -> Status {
        projects.with(project, |p| Ok::<_, String>(Status::of(p))).unwrap()
    }

    #[test]
    fn the_page_gets_what_changed_and_what_can_be_undone() {
        let (projects, project, board) = lamp("page");
        let done = set(&projects, &project, "22k").unwrap();
        let expected = serde_json::json!({
            "edits": [{"file": board, "at": 1, "remove": 1, "insert": ["\n\t(footprint \"R\" (uuid \"1\") (property \"Value\" \"22k\"))"]}],
            "pieces": [[board, 2]],
            "status": {"undo": "Value of R1", "redo": null, "unsaved": [board], "changed": [], "unfilled": []},
        });
        assert_eq!(serde_json::to_value(done).unwrap(), expected);
        assert!(projects.read(&project, &board, Some(BOARD.as_bytes())).unwrap().contains("22k"));
        assert!(projects.any_unsaved());
        projects.with(&project, |p| p.step(&project, false)).unwrap();
        assert_eq!((projects.read(&project, &board, Some(BOARD.as_bytes())), projects.any_unsaved()), (None, false));
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_keeps_the_name_that_the_page_gave_it() {
        let (projects, project, board) = lamp("name");
        projects.open.lock().unwrap().insert(project.clone(), Open::default());
        // The page writes names with slashes, also on Windows. They are the same file to Rust, spelled in another way.
        let named = format!("{}/./lamp.kicad_pcb", board.parent().unwrap().display()).replace('\\', "/");
        assert!(Path::new(&named) == board && named != board.to_string_lossy());
        for path in [Path::new(&named), &board] {
            projects.read(&project, path, Some(BOARD.as_bytes()));
        }
        let done = serde_json::to_value(set(&projects, &project, "22k").unwrap()).unwrap();
        assert_eq!([&done["edits"][0]["file"], &done["pieces"][0][0], &done["status"]["unsaved"][0]], [&named; 3]);
        projects.close_all();
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn there_is_a_lock_as_long_as_something_isnt_saved() {
        let (projects, project, board) = lamp("lock");
        let lock = board.with_file_name("~lamp.kicad_pcb.lck");
        set(&projects, &project, "22k").unwrap();
        assert!(lock.exists());
        projects.with(&project, |p| p.step(&project, false)).unwrap();
        assert!(!lock.exists());
        projects.with(&project, |p| p.step(&project, true)).unwrap();
        assert!(lock.exists());
        projects.close_all();
        assert!(!lock.exists());
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn it_asks_before_the_first_change_to_a_file_that_kicad_has_open() {
        let (projects, project, board) = lamp("held");
        let lock = board.with_file_name("~lamp.kicad_pcb.lck");
        std::fs::write(&lock, r#"{"hostname":"desk","username":"ann"}"#).unwrap();
        let held = serde_json::to_value(set(&projects, &project, "22k").unwrap_err()).unwrap();
        assert_eq!(held, serde_json::json!({"held": "lamp.kicad_pcb is open: ann on desk"}));
        assert_eq!(status(&projects, &project), Status::default());
        projects.open.lock().unwrap().get_mut(&project).unwrap().anyway = true;
        set(&projects, &project, "22k").unwrap();
        // Undone, saved in between or not, it doesn't ask again, and the lock stays KiCad's.
        projects.with(&project, |p| p.step(&project, false)).unwrap();
        projects.close(&project);
        assert!(std::fs::read_to_string(&lock).unwrap().contains("ann"));
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_lock_of_a_sheet_is_that_of_the_first() {
        let (_, project, board) = lamp("first");
        let (first, second) = (project.with_extension("kicad_sch"), project.with_file_name("channel.kicad_sch"));
        assert_eq!([locked_by(&project, &second), locked_by(&project, &board)], [second.clone(), board.clone()]);
        std::fs::write(&first, "").unwrap();
        assert_eq!([locked_by(&project, &second), locked_by(&project, &board)], [first, board]);
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_that_somebody_else_changed_waits_for_the_users_choice() {
        let (projects, project, board) = lamp("other");
        set(&projects, &project, "22k").unwrap();
        let theirs = BOARD.replace("10k", "47k");
        let read = |text: Option<&str>| projects.read(&project, &board, text.map(str::as_bytes));
        assert!(read(Some(&theirs)).unwrap().contains("22k"));
        assert_eq!(status(&projects, &project).changed, std::slice::from_ref(&board));
        // They took it back.
        assert!(read(Some(BOARD)).unwrap().contains("22k"));
        assert!(status(&projects, &project).changed.is_empty());
        // It is gone.
        assert!(read(None).unwrap().contains("22k"));
        assert_eq!(status(&projects, &project).changed, std::slice::from_ref(&board));
        // They made the same change.
        assert_eq!(read(Some(&BOARD.replace("10k", "22k"))), None);
        assert_eq!(status(&projects, &project), Status { undo: Some("Value of R1".into()), ..Status::default() });
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_that_isnt_text_or_whose_project_was_closed_isnt_taken_in() {
        let (projects, project, _) = lamp("closed");
        assert_eq!(projects.read(&project, Path::new("/lamp/other.kicad_sch"), Some(b"(kicad_sch \xff)")), None);
        projects.close(&project);
        assert_eq!(projects.read(&project, Path::new("/lamp/lamp.kicad_sch"), Some(b"(kicad_sch)")), None);
        assert_eq!(projects.with(&project, |_| Ok::<_, String>(())).unwrap_err(), "The project isn't open for editing.");
        assert!(projects.open.lock().unwrap().is_empty());
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    /// As if the app had crashed: what it kept is given to another that has read the project, with `now` as its board.
    fn after_a_crash(name: &str, now: &str) -> (Projects, PathBuf, PathBuf, Record) {
        let (projects, project, board) = lamp(name);
        set(&projects, &project, "22k").unwrap();
        set(&projects, &project, "33k").unwrap();
        let mut records = projects.records(&HashMap::new());
        let (_, state, record) = records.remove(0);
        assert!(projects.records(&HashMap::from([(project.clone(), state)])).is_empty(), "it is kept once");
        let next = Projects::default();
        next.open.lock().unwrap().insert(project.clone(), Open::default());
        next.read(&project, &board, Some(now.as_bytes()));
        (next, project, board, record.unwrap())
    }

    #[test]
    fn changes_come_back_after_a_crash_as_one_that_can_be_undone() {
        let (projects, project, board, record) = after_a_crash("back", BOARD);
        assert_eq!((record.names.len(), record.files.len()), (2, 1));
        let done = projects.with(&project, |p| p.restore(&project, &record)).unwrap();
        assert_eq!(done.edits.len(), 1);
        assert_eq!(done.status, Status { undo: Some(RESTORED.into()), redo: None, unsaved: vec![board.clone()], changed: vec![], unfilled: vec![] });
        assert!(projects.read(&project, &board, Some(BOARD.as_bytes())).unwrap().contains("33k"));
        // It crashes once more, and still knows what they were.
        assert_eq!(projects.records(&HashMap::new())[0].2.as_ref().unwrap().names, record.names);
        let again = projects.with(&project, |p| p.restore(&project, &record)).unwrap_err();
        assert_eq!(again, Not::Why("There are other changes by now. Save or undo them first.".into()));
        projects.with(&project, |p| p.step(&project, false)).unwrap();
        assert!(!projects.any_unsaved());
        projects.close_all();
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn if_the_file_has_changed_since_the_crash_the_user_chooses() {
        let (projects, project, board, record) = after_a_crash("since", &BOARD.replace("10k", "47k"));
        assert_eq!(projects.open.lock().unwrap()[&project].moved_on(&record), std::slice::from_ref(&board));
        let done = projects.with(&project, |p| p.restore(&project, &record)).unwrap();
        assert_eq!((done.status.unsaved, done.status.changed), (vec![board.clone()], vec![board]));
        projects.close_all();
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn what_was_saved_just_before_the_crash_isnt_offered() {
        let (projects, project, _, record) = after_a_crash("saved", &BOARD.replace("10k", "33k"));
        assert!(projects.open.lock().unwrap()[&project].has(&record));
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn with_the_switch_to_only_look_nothing_can_be_edited() {
        let (projects, project, board) = lamp("look");
        set(&projects, &project, "22k").unwrap();
        assert!(projects.set_only_look(true).unwrap_err().starts_with("There are changes that aren't saved."));
        projects.with(&project, |p| p.step(&project, false)).unwrap();
        projects.set_only_look(true).unwrap();
        for _ in 0..2 {
            assert_eq!(set(&projects, &project, "22k").unwrap_err(), Not::Why("The project isn't open for editing.".into()));
            assert_eq!(std::fs::read_dir(project.parent().unwrap()).unwrap().count(), 1, "there is no lock");
            // Opening it again changes nothing.
            projects.open(&project);
            projects.read(&project, &board, Some(BOARD.as_bytes()));
        }
        projects.set_only_look(false).unwrap();
        projects.open(&project);
        projects.read(&project, &board, Some(BOARD.as_bytes()));
        set(&projects, &project, "22k").unwrap();
        projects.close_all();
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn zones_no_longer_fit_when_something_has_moved_also_after_the_next_start() {
        let (projects, project, board) = lamp("fills");
        let text = BOARD.replace("\n)\n", "\n\t(segment (start 1 1) (end 2 1) (width 0.2) (layer \"F.Cu\") (uuid \"2\"))\n\t(zone (uuid \"3\") (filled_polygon (layer \"F.Cu\") (pts (xy 0 0) (xy 9 0) (xy 9 9))))\n)\n");
        projects.read(&project, &board, Some(text.as_bytes()));
        set(&projects, &project, "22k").unwrap();
        assert_eq!(status(&projects, &project).unfilled, Vec::<PathBuf>::new(), "a value is nothing to the zones");
        let acts: Vec<Act> = serde_json::from_value(serde_json::json!([{"place": {"ids": ["2"], "steps": [{"move": [0, 1]}]}}])).unwrap();
        let done = projects.with(&project, |p| p.change(&project, "Move Track", |w| kicad::act(w, &board, &acts))).unwrap();
        assert_eq!(done.status.unfilled, std::slice::from_ref(&board));
        let saved = projects.with(&project, |p| Ok::<_, String>(p.project.file(&board).unwrap().to_string())).unwrap();
        projects.with(&project, |p| p.step(&project, false)).unwrap();
        assert_eq!(status(&projects, &project).unfilled, Vec::<PathBuf>::new());
        projects.close_all();
        // The next BoardView, where the file was saved with the track in its new place.
        let next = Projects::default();
        next.fills.add(None, &save::digest(saved.as_bytes())).unwrap();
        for (text, unfilled) in [(&saved, vec![board.clone()]), (&text, vec![])] {
            next.open(&project);
            next.read(&project, &board, Some(text.as_bytes()));
            assert_eq!(status(&next, &project).unfilled, unfilled);
            next.close(&project);
        }
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_lock_goes_when_somebody_else_has_made_the_same_change() {
        let (projects, project, board) = lamp("same-change");
        let files = || std::fs::read_dir(project.parent().unwrap()).unwrap().count();
        let without = files();
        set(&projects, &project, "22k").unwrap();
        assert_eq!(files(), without + 1, "there is a lock");
        let mine = projects.with(&project, |p| Ok::<_, String>(p.project.file(&board).unwrap().to_string())).unwrap();
        assert_eq!(projects.read(&project, &board, Some(mine.as_bytes())), None);
        assert!(!projects.any_unsaved());
        assert_eq!(files(), without, "the lock is gone");
        projects.close_all();
        std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }
}
