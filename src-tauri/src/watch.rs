//! Notices when a file of an open project changes on disk.
//!
//! Looks at the files once a second rather than using the system's change
//! events: those don't arrive for most network drives, and many programs save by
//! replacing the file, which ends a watch on the old one. From StepView.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

const INTERVAL: Duration = Duration::from_secs(1);

/// The files of each open project. Two can use the same sheet, and each has read its own version of it.
#[derive(Default)]
pub struct Watch(Mutex<HashMap<PathBuf, HashMap<PathBuf, Seen>>>);

/// Tells versions of a file apart without reading it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stamp {
    modified: SystemTime,
    len: u64,
}

struct Seen {
    /// The version that is shown, or was last reported.
    known: Option<Stamp>,
    /// What the last look found.
    last: Option<Stamp>,
}

impl Seen {
    fn new(now: Option<Stamp>) -> Self {
        Seen { known: now, last: now }
    }

    /// Whether there is a new version, complete as far as one can tell: it has to
    /// look the same twice, so a file that is still being written is left alone.
    fn look(&mut self, now: Option<Stamp>) -> bool {
        let settled = now.is_some_and(|s| s.len > 0) && now == self.last;
        self.last = now;
        let new = settled && now != self.known;
        if new {
            self.known = now;
        }
        new
    }
}

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    Some(Stamp { modified: meta.modified().ok()?, len: meta.len() })
}

impl Watch {
    /// Call before reading the files of a project, also when they are read again: only those that are read from here on count.
    pub fn open(&self, project: &Path) {
        self.0.lock().unwrap().insert(project.into(), HashMap::new());
    }

    /// Call just before reading the file, so that a change while reading counts. Nothing happens if the project was closed.
    pub fn read(&self, project: &Path, file: &Path) {
        let seen = Seen::new(stamp(file));
        if let Some(files) = self.0.lock().unwrap().get_mut(project) {
            files.insert(file.into(), seen);
        }
    }

    /// Call just before BoardView's own new version, written to `new`, takes the place of a file: the project has that one already.
    pub fn wrote(&self, project: &Path, file: &Path, new: &Path) {
        let seen = Seen::new(stamp(new));
        if let Some(files) = self.0.lock().unwrap().get_mut(project) {
            files.insert(file.into(), seen);
        }
    }

    pub fn close(&self, project: &Path) {
        self.0.lock().unwrap().remove(project);
    }

    /// The projects with a file that has a new version.
    fn changes(&self) -> Vec<PathBuf> {
        // Not locked while looking: a network drive can take long to answer.
        let files: HashSet<PathBuf> = self.0.lock().unwrap().values().flat_map(HashMap::keys).cloned().collect();
        let now: HashMap<_, _> = files.into_iter().map(|f| (stamp(&f), f)).map(|(s, f)| (f, s)).collect();
        let mut projects = self.0.lock().unwrap();
        // Every file is looked at, also after one that has changed.
        let changed = |files: &mut HashMap<PathBuf, Seen>| files.iter_mut().filter_map(|(f, seen)| now.get(f).map(|s| seen.look(*s))).fold(false, |any, new| any | new);
        projects.iter_mut().filter_map(|(project, files)| changed(files).then(|| project.clone())).collect()
    }
}

/// Emits `project-changed` with the path of each project that has a new version of a file.
pub fn run(app: AppHandle) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(INTERVAL);
            for project in app.state::<Watch>().changes() {
                let _ = app.emit("project-changed", project.to_string_lossy());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save;

    fn at(secs: u64, len: u64) -> Option<Stamp> {
        Some(Stamp { modified: SystemTime::UNIX_EPOCH + Duration::from_secs(secs), len })
    }

    fn looks(seen: &mut Seen, stamps: &[Option<Stamp>]) -> Vec<bool> {
        stamps.iter().map(|s| seen.look(*s)).collect()
    }

    #[test]
    fn unchanged_file_is_not_reported() {
        assert_eq!(looks(&mut Seen::new(at(1, 10)), &[at(1, 10), at(1, 10)]), [false, false]);
    }

    #[test]
    fn file_being_written_is_reported_once_when_it_settles() {
        let mut seen = Seen::new(at(1, 10));
        let writing = [at(2, 0), at(2, 0), at(3, 4), at(4, 8), at(5, 12), at(5, 12), at(5, 12)];
        assert_eq!(looks(&mut seen, &writing), [false, false, false, false, false, true, false]);
    }

    #[test]
    fn replaced_file_is_reported_after_it_was_missing() {
        let mut seen = Seen::new(at(1, 10));
        assert_eq!(looks(&mut seen, &[None, None, at(2, 10), at(2, 10)]), [false, false, false, true]);
        // Back as it was: nothing new to load.
        assert_eq!(looks(&mut seen, &[None, at(2, 10), at(2, 10)]), [false, false, false]);
    }

    #[test]
    fn older_version_put_back_is_a_change() {
        assert_eq!(looks(&mut Seen::new(at(5, 10)), &[at(1, 10), at(1, 10)]), [false, true]);
    }

    #[test]
    fn reports_the_projects_of_a_real_file_until_they_are_closed() {
        let file = std::env::temp_dir().join(format!("boardview-watch-{}.kicad_sch", std::process::id()));
        std::fs::write(&file, "one").unwrap();
        let (lamp, clock) = (Path::new("/lamp.kicad_pro"), Path::new("/clock.kicad_pro"));
        let watch = Watch::default();
        let changes = |watch: &Watch| {
            let mut found = watch.changes();
            found.sort();
            found
        };
        watch.open(lamp);
        watch.read(lamp, &file);
        assert!(changes(&watch).is_empty());
        // Saved the way many programs do: a new file takes the old one's place.
        let new = file.with_extension("tmp");
        std::fs::write(&new, "three").unwrap();
        std::fs::rename(&new, &file).unwrap();
        assert!(changes(&watch).is_empty());
        // Another project that uses it is opened now. It has the new version, and the first one is still told.
        watch.open(clock);
        watch.read(clock, &file);
        assert_eq!(changes(&watch), [lamp]);
        assert!(changes(&watch).is_empty());
        std::fs::write(&file, "seven!!").unwrap();
        assert!(changes(&watch).is_empty());
        assert_eq!(changes(&watch), [clock, lamp]);
        watch.close(lamp);
        // It was still loading.
        watch.read(lamp, &file);
        std::fs::write(&file, "nine by now").unwrap();
        assert!(changes(&watch).is_empty());
        assert_eq!(changes(&watch), [clock]);
        // Read again, and it no longer uses the sheet.
        watch.open(clock);
        std::fs::write(&file, "and eleven at last").unwrap();
        assert!(changes(&watch).is_empty() && changes(&watch).is_empty());
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn what_boardview_saves_itself_is_not_reported() {
        let dir = std::env::temp_dir().join(format!("boardview-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (project, board) = (dir.join("lamp.kicad_pro"), dir.join("lamp.kicad_pcb"));
        std::fs::write(&board, "(kicad_pcb)").unwrap();
        let watch = Watch::default();
        watch.open(&project);
        watch.read(&project, &board);
        let file = kicad::File::read(kicad::Kind::Board, "(kicad_pcb (general))".into()).unwrap();
        let changed = save::Changed { path: board.clone(), file, expected: Some(save::digest(b"(kicad_pcb)")) };
        let (_, result) = save::save(&project, &[changed], &dir.join("backups"), SystemTime::now(), |path, new| watch.wrote(&project, path, new));
        assert_eq!(result, Ok(()));
        assert!(watch.changes().is_empty() && watch.changes().is_empty());
        std::fs::write(&board, "(kicad_pcb (theirs))").unwrap();
        assert_eq!([watch.changes(), watch.changes()], [vec![], vec![project]]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
