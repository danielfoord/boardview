//! Changes that aren't saved, kept in the app's own folder in case it ends without a chance to save them.
//!
//! Each running BoardView has a folder of its own there, and holds a lock on a file in it. A folder that nobody holds
//! is what one left behind that crashed. What is in it is offered when its project is opened again.

use crate::save;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// How much of the work can be lost.
pub const EVERY: Duration = Duration::from_secs(3);
/// What nobody has come back for goes in the end.
const LONG: Duration = Duration::from_secs(90 * 86400);
const ALIVE: &str = "alive";

/// The changes to a project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub project: PathBuf,
    /// In milliseconds since 1970.
    pub when: u64,
    /// What the changes are called.
    pub names: Vec<String>,
    pub files: Vec<Changed>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Changed {
    pub path: PathBuf,
    /// Tells the version that was changed. None if there was no file.
    pub base: save::Digest,
    /// The whole file, with the changes.
    pub text: String,
}

/// Of the running app.
#[derive(Default)]
pub struct Unsaved(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    /// The folder, and the file in it that is locked as long as the app runs. Made once there is something to keep.
    home: Option<(PathBuf, fs::File)>,
    /// Which state of each project was kept last.
    kept: HashMap<PathBuf, u64>,
}

impl Inner {
    fn home(&mut self, all: &Path) -> io::Result<&Path> {
        if self.home.is_none() {
            let home = new_folder(all, millis(SystemTime::now()))?;
            let alive = fs::File::create(home.join(ALIVE))?;
            alive.lock()?;
            self.home = Some((home, alive));
        }
        Ok(&self.home.as_ref().expect("it was just made").0)
    }

    fn forget(&mut self, project: &Path) {
        self.kept.remove(project);
        if let Some((home, _)) = &self.home {
            let _ = fs::remove_file(home.join(name(project)));
        }
    }
}

/// A folder that nobody has yet, also if two begin in the same millisecond.
fn new_folder(all: &Path, now: u64) -> io::Result<PathBuf> {
    fs::create_dir_all(all)?;
    let mut at = now;
    loop {
        let home = all.join(format!("{}-{at}", std::process::id()));
        match fs::create_dir(&home) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => at += 1,
            made => return made.map(|()| home),
        }
    }
}

pub fn millis(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn name(project: &Path) -> String {
    format!("{}.json", save::name_of(project))
}

impl Unsaved {
    /// Writes what has changed since the last time. `ask` gets the state of each project that was kept, and gives those that
    /// are in another state now: without a record if everything is saved. Nobody can close a project meanwhile.
    pub fn keep(&self, all: &Path, ask: impl FnOnce(&HashMap<PathBuf, u64>) -> Vec<(PathBuf, u64, Option<Record>)>) -> io::Result<()> {
        let mut inner = self.0.lock().unwrap();
        for (project, state, record) in ask(&inner.kept) {
            match record {
                None => inner.forget(&project),
                Some(record) => {
                    let to = inner.home(all)?.join(name(&project));
                    let new = to.with_extension("new");
                    let mut out = io::BufWriter::new(fs::File::create(&new)?);
                    serde_json::to_writer(&mut out, &record)?;
                    out.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
                    fs::rename(new, to)?;
                }
            }
            inner.kept.insert(project, state);
        }
        Ok(())
    }

    /// Call when the changes to a project were saved, or the user doesn't want them. `after` is done before anything is kept again.
    pub fn forget<T>(&self, project: &Path, after: impl FnOnce() -> T) -> T {
        let mut inner = self.0.lock().unwrap();
        inner.forget(project);
        after()
    }

    /// Whether something of the project is kept now.
    pub fn has(&self, project: &Path) -> bool {
        self.0.lock().unwrap().home.as_ref().is_some_and(|(home, _)| home.join(name(project)).exists())
    }

    /// Call when the app ends as the user wants it to.
    pub fn end(&self) {
        if let Some((home, alive)) = self.0.lock().unwrap().home.take() {
            // Windows doesn't remove a file that is open.
            drop(alive);
            let _ = fs::remove_dir_all(home);
        }
    }

    /// The records that others left behind, the last one first, and where they are. What another BoardView keeps that is still running
    /// isn't among them.
    pub fn left(&self, all: &Path) -> Vec<(PathBuf, Record)> {
        let mine = self.0.lock().unwrap().home.as_ref().map(|(home, _)| home.clone());
        let mut found = Vec::new();
        for home in fs::read_dir(all).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| Some(p) != mine.as_ref()) {
            let Ok(alive) = fs::OpenOptions::new().write(true).open(home.join(ALIVE)) else { continue };
            if matches!(alive.try_lock(), Err(fs::TryLockError::WouldBlock)) {
                continue;
            }
            let files: Vec<_> = fs::read_dir(&home).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
            let long_ago = |p: &PathBuf| fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|at| at < SystemTime::now() - LONG);
            let (old, new): (Vec<_>, Vec<_>) = files.into_iter().partition(long_ago);
            old.iter().for_each(|p| remove(p));
            if new.is_empty() {
                drop(alive);
                let _ = fs::remove_dir_all(&home);
            }
            // One that can't be read stays: it can be from another version of BoardView.
            found.extend(new.into_iter().filter_map(|p| Some((serde_json::from_slice(&fs::read(&p).ok()?).ok()?, p))).map(|(r, p)| (p, r)));
        }
        found.sort_by_key(|(_, r): &(PathBuf, Record)| std::cmp::Reverse(r.when));
        found
    }
}

/// Removes a record that was left behind.
pub fn remove(record: &Path) {
    let _ = fs::remove_file(record);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boardview-unsaved-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn record(project: &str, when: SystemTime, text: &str) -> Record {
        let files = vec![Changed { path: "/lamp/lamp.kicad_pcb".into(), base: Some(save::digest(b"before")), text: text.into() }];
        Record { project: project.into(), when: millis(when), names: vec!["Value of R1".into()], files }
    }

    fn keep(unsaved: &Unsaved, all: &Path, state: u64, record: Option<Record>) {
        unsaved.keep(all, |_| vec![("/lamp/lamp.kicad_pro".into(), state, record)]).unwrap();
    }

    /// What is left behind, once it is as much as expected. A program that another test starts has a copy of every lock for a
    /// moment, until it runs, so a folder can look used although nobody has it any more.
    fn left(unsaved: &Unsaved, all: &Path, many: usize) -> Vec<(PathBuf, Record)> {
        let until = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let found = unsaved.left(all);
            if found.len() == many || std::time::Instant::now() > until {
                return found;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn gone(all: &Path) -> bool {
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while fs::read_dir(all).unwrap().count() > 0 && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
            assert!(Unsaved::default().left(all).is_empty());
        }
        fs::read_dir(all).unwrap().count() == 0
    }

    #[test]
    fn what_a_crash_leaves_behind_is_found_but_not_what_is_still_in_use() {
        let (all, now) = (all("crash"), SystemTime::now());
        let (one, two) = (Unsaved::default(), Unsaved::default());
        assert!(one.left(&all).is_empty());
        let first = record("/lamp/lamp.kicad_pro", now, "after");
        keep(&one, &all, 1, Some(first.clone()));
        assert_eq!((one.left(&all), two.left(&all)), (vec![], vec![]));
        // It ends without a chance to do anything: the system lets go of the lock.
        drop(one);
        let found = left(&two, &all, 1);
        assert_eq!(found.iter().map(|(_, r)| r).collect::<Vec<_>>(), [&first]);
        // The next one has changes too, and crashes later.
        let second = record("/lamp/lamp.kicad_pro", now + Duration::from_secs(5), "later");
        keep(&two, &all, 1, Some(second.clone()));
        drop(two);
        let three = Unsaved::default();
        assert_eq!(left(&three, &all, 2).into_iter().map(|(_, r)| r).collect::<Vec<_>>(), [second, first]);
        for (path, _) in left(&three, &all, 2) {
            remove(&path);
        }
        assert!(three.left(&all).is_empty());
        assert!(gone(&all), "the empty folders go too");
        fs::remove_dir_all(all).unwrap();
    }

    #[test]
    fn two_that_begin_in_the_same_millisecond_have_a_folder_each() {
        let all = all("same");
        let [one, two] = [(); 2].map(|()| new_folder(&all, 7).unwrap());
        assert!(one != two && one.is_dir() && two.is_dir());
        fs::remove_dir_all(all).unwrap();
    }

    #[test]
    fn nothing_is_left_once_it_is_saved_or_the_app_ends_well() {
        let (all, now) = (all("end"), SystemTime::now());
        let count = |many| left(&Unsaved::default(), &all, many).len();
        for well in [|u: &Unsaved, all: &Path| keep(u, all, 2, None), |u: &Unsaved, _: &Path| u.forget(Path::new("/lamp/lamp.kicad_pro"), || ()), |u: &Unsaved, _: &Path| u.end()] {
            let app = Unsaved::default();
            keep(&app, &all, 1, Some(record("/lamp/lamp.kicad_pro", now, "after")));
            well(&app, &all);
            drop(app);
            assert_eq!(count(0), 0);
        }
        // It is asked only about what has changed since.
        let app = Unsaved::default();
        keep(&app, &all, 7, Some(record("/lamp/lamp.kicad_pro", now, "after")));
        app.keep(&all, |kept| {
            assert_eq!(kept[Path::new("/lamp/lamp.kicad_pro")], 7);
            vec![]
        })
        .unwrap();
        drop(app);
        assert_eq!(count(1), 1);
        fs::remove_dir_all(all).unwrap();
    }

    #[test]
    fn a_record_that_cant_be_read_stays_and_one_from_long_ago_goes() {
        let all = all("old");
        let app = Unsaved::default();
        keep(&app, &all, 1, Some(record("/lamp/lamp.kicad_pro", SystemTime::now(), "after")));
        let home = app.0.lock().unwrap().home.as_ref().unwrap().0.clone();
        let (good, strange) = (home.join(name(Path::new("/lamp/lamp.kicad_pro"))), home.join("strange.json"));
        fs::write(&strange, "{\"project\": 12}").unwrap();
        drop(app);
        let age = |path: &Path| fs::OpenOptions::new().write(true).open(path).unwrap().set_modified(SystemTime::now() - LONG - EVERY).unwrap();
        assert_eq!(left(&Unsaved::default(), &all, 1).len(), 1);
        age(&good);
        assert!(left(&Unsaved::default(), &all, 0).is_empty());
        assert!(!good.exists() && strange.exists());
        age(&strange);
        assert!(gone(&all));
        fs::remove_dir_all(all).unwrap();
    }
}
