//! What is in each library, read once and kept for the next start. KiCad's libraries are more than 15,000 files of 400 MB.

use crate::find::Words;
use kicad::{File, Footprint, Kind, Symbol};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// Goes up when something else is read from the files. What an older BoardView has kept is read anew then.
const VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Symbols,
    Footprints,
}

impl What {
    pub fn table(self) -> (&'static str, Kind) {
        match self {
            What::Symbols => ("sym-lib-table", Kind::SymbolTable),
            What::Footprints => ("fp-lib-table", Kind::FootprintTable),
        }
    }

    fn extension(self) -> &'static str {
        match self {
            What::Symbols => "kicad_sym",
            What::Footprints => "kicad_mod",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Contents {
    Symbols(Vec<Symbol>),
    Footprints(Vec<Footprint>),
}

impl Contents {
    pub fn len(&self) -> usize {
        match self {
            Contents::Symbols(all) => all.len(),
            Contents::Footprints(all) => all.len(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Library {
    /// Another one when a file of it has changed.
    stamp: u64,
    pub contents: Contents,
    /// What of it can't be read, and why.
    pub problems: Vec<String>,
    /// Made when something is searched for the first time.
    #[serde(skip)]
    words: OnceLock<Vec<Words>>,
}

impl Library {
    /// One that isn't kept.
    pub fn of(contents: Contents) -> Self {
        Library { stamp: 0, contents, problems: vec![], words: OnceLock::new() }
    }

    pub fn words(&self) -> &[Words] {
        self.words.get_or_init(|| Words::of(&self.contents))
    }
}

type All = HashMap<PathBuf, Arc<Library>>;

#[derive(Serialize, Deserialize)]
struct Kept {
    version: u32,
    libraries: HashMap<PathBuf, Library>,
}

#[derive(Default)]
pub struct Index {
    all: Mutex<All>,
    /// Only one reads at a time.
    reading: Mutex<()>,
}

/// The files of a library with what tells their versions apart: one, or those in a folder.
pub fn files(path: &Path, what: What) -> std::io::Result<Vec<(PathBuf, u64, Option<SystemTime>)>> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_dir() {
        return Ok(vec![(path.into(), meta.len(), meta.modified().ok())]);
    }
    let mut all = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let file = entry.path();
        let hidden = entry.file_name().as_encoded_bytes().first() == Some(&b'.');
        if !hidden && crate::folder::extension(&file) == Some(what.extension()) {
            // A link can lead nowhere.
            let Ok(meta) = std::fs::metadata(&file) else { continue };
            all.push((file, meta.len(), meta.modified().ok()));
        }
    }
    all.sort();
    Ok(all)
}

pub fn stamp(files: &[(PathBuf, u64, Option<SystemTime>)]) -> u64 {
    let mut hash = DefaultHasher::new();
    files.hash(&mut hash);
    hash.finish()
}

/// Does something for each, on as many threads as there are, in the order of the list.
fn each<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let (next, threads) = (AtomicUsize::new(0), std::thread::available_parallelism().map_or(4, |n| n.get()).min(all.len().max(1)));
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let run = || {
            let mut mine = Vec::new();
            while let Some((n, it)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|n| Some((n, all.get(n)?))) {
                mine.push((n, work(it)));
            }
            mine
        };
        let running: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
        running.into_iter().flat_map(|t| t.join().expect("reading a library doesn't panic")).collect()
    });
    done.sort_by_key(|(n, _)| *n);
    done.into_iter().map(|(_, r)| r).collect()
}

enum Part {
    Symbols(Vec<Symbol>),
    Footprint(Footprint),
}

fn read(path: &Path, what: What) -> Result<Part, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "it isn't text".to_string())?;
    match what {
        What::Symbols => File::read(Kind::Symbols, text).map(|f| Part::Symbols(kicad::symbols([&f]))),
        What::Footprints => kicad::footprint(&crate::folder::name_of(path), &text).map(Part::Footprint),
    }
    .map_err(|e| e.to_string())
}

/// Why a library can't be read at all.
pub fn unreadable(path: &Path, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound { format!("There is no {}", path.display()) } else { format!("{} can't be read: {e}", path.display()) }
}

impl Index {
    pub fn get(&self, path: &Path) -> Option<Arc<Library>> {
        self.all.lock().unwrap().get(path).cloned()
    }

    /// Those that were never read, or have changed since. What is no longer there is forgotten.
    pub fn old(&self, libraries: &[(PathBuf, What)]) -> Vec<(PathBuf, What)> {
        let stamps = each(libraries, |(path, what)| files(path, *what).map(|f| stamp(&f)));
        let mut all = self.all.lock().unwrap();
        let mut old = Vec::new();
        for (library, stamp) in libraries.iter().zip(stamps) {
            match stamp {
                Ok(stamp) if all.get(&library.0).is_some_and(|l| l.stamp == stamp) => {}
                Ok(_) => old.push(library.clone()),
                Err(_) => drop(all.remove(&library.0)),
            }
        }
        old
    }

    /// Reads those that are new or have changed. Returns once all are read, by this or by another thread, and says how many this did.
    pub fn read(&self, libraries: &[(PathBuf, What)]) -> usize {
        let _one = self.reading.lock().unwrap();
        let old = self.old(libraries);
        let found: Vec<_> = old.iter().filter_map(|(path, what)| Some((path, *what, files(path, *what).ok()?))).collect();
        let mut work: Vec<(usize, &Path, What, u64)> =
            found.iter().enumerate().flat_map(|(n, (_, what, files))| files.iter().map(move |(f, len, _)| (n, f.as_path(), *what, *len))).collect();
        // So that the largest isn't begun last. Within a library the order stays.
        work.sort_by_key(|(.., len)| std::cmp::Reverse(*len / 1_000_000));
        let parts = each(&work, |(_, path, what, _)| read(path, *what));
        let mut libraries: Vec<Library> = found
            .iter()
            .map(|(_, what, files)| Library { stamp: stamp(files), ..Library::of(if *what == What::Symbols { Contents::Symbols(vec![]) } else { Contents::Footprints(vec![]) }) })
            .collect();
        for ((n, path, ..), part) in work.iter().zip(parts) {
            let library = &mut libraries[*n];
            match (part, &mut library.contents) {
                (Ok(Part::Symbols(new)), Contents::Symbols(all)) => all.extend(new),
                (Ok(Part::Footprint(new)), Contents::Footprints(all)) => all.push(new),
                (Ok(_), _) => unreachable!("it was read as what it is"),
                (Err(why), _) => library.problems.push(format!("{}: {why}", path.file_name().unwrap_or_default().to_string_lossy())),
            }
        }
        for library in &mut libraries {
            if let Contents::Symbols(all) = &mut library.contents {
                // In a folder each can be in a file of its own.
                kicad::inherit(all);
            }
        }
        let count = found.len();
        self.all.lock().unwrap().extend(found.iter().map(|(path, ..)| path.to_path_buf()).zip(libraries.into_iter().map(Arc::new)));
        count
    }

    fn file(data: &Path) -> PathBuf {
        data.join("libraries.json")
    }

    /// Takes in what was kept the last time.
    pub fn load(&self, data: &Path) {
        let Some(kept) = std::fs::read(Self::file(data)).ok().and_then(|t| serde_json::from_slice::<Kept>(&t).ok()).filter(|k| k.version == VERSION) else { return };
        let mut all = self.all.lock().unwrap();
        for (path, library) in kept.libraries {
            all.entry(path).or_insert_with(|| Arc::new(library));
        }
    }

    pub fn keep(&self, data: &Path) -> std::io::Result<()> {
        let libraries = self.all.lock().unwrap().iter().map(|(p, l)| (p.clone(), Library::clone(l))).collect();
        std::fs::create_dir_all(data)?;
        let new = data.join("libraries.json.new");
        std::fs::write(&new, serde_json::to_vec(&Kept { version: VERSION, libraries })?)?;
        std::fs::rename(new, Self::file(data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(index: &Index, path: &Path) -> Vec<String> {
        match &index.get(path).unwrap().contents {
            Contents::Symbols(all) => all.iter().map(|s| s.name.clone()).collect(),
            Contents::Footprints(all) => all.iter().map(|f| f.name.clone()).collect(),
        }
    }

    #[test]
    fn libraries_are_read_once_and_again_when_they_change() {
        let dir = std::env::temp_dir().join(format!("boardview-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (one, many, prints) = (dir.join("one.kicad_sym"), dir.join("many.kicad_symdir"), dir.join("r.pretty"));
        for folder in [&many, &prints] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let symbols = |names: &[&str]| format!("(kicad_symbol_lib (version 20251024){})", names.iter().map(|n| format!(" (symbol \"{n}\")")).collect::<String>());
        std::fs::write(&one, symbols(&["R", "C"])).unwrap();
        // The one that it is drawn as is in another file.
        std::fs::write(many.join("b.kicad_sym"), "(kicad_symbol_lib (symbol \"B\" (extends \"A\")))").unwrap();
        std::fs::write(many.join("a.kicad_sym"), "(kicad_symbol_lib (symbol \"A\" (symbol \"A_1_1\" (pin input line (number \"1\")))))").unwrap();
        std::fs::write(prints.join("R_0805.kicad_mod"), "(footprint \"R_0805\" (pad \"1\" smd))").unwrap();
        std::fs::write(prints.join("broken.kicad_mod"), "(footprint \"R").unwrap();
        std::fs::write(prints.join("notes.txt"), "no").unwrap();
        let all = [(one.clone(), What::Symbols), (many.clone(), What::Symbols), (prints.clone(), What::Footprints), (dir.join("gone.pretty"), What::Footprints)];
        let index = Index::default();
        assert_eq!(index.old(&all).len(), 3);
        index.read(&all);
        assert!(index.old(&all).is_empty() && index.get(&dir.join("gone.pretty")).is_none());
        assert_eq!([names(&index, &one), names(&index, &many), names(&index, &prints)], [vec!["R", "C"], vec!["A", "B"], vec!["R_0805"]]);
        assert!(matches!(&index.get(&many).unwrap().contents, Contents::Symbols(all) if all[1].pins == 1));
        assert_eq!(index.get(&prints).unwrap().problems, ["broken.kicad_mod: line 1: a text has no end"]);
        // The next start has it all, and only what has changed since is read.
        index.keep(&dir).unwrap();
        let next = Index::default();
        next.load(&dir);
        assert!(next.old(&all).is_empty());
        std::fs::write(prints.join("R_1206.kicad_mod"), "(footprint \"R_1206\")").unwrap();
        std::fs::remove_file(prints.join("broken.kicad_mod")).unwrap();
        assert_eq!(next.old(&all), [(prints.clone(), What::Footprints)]);
        next.read(&all);
        assert_eq!((names(&next, &prints), next.get(&prints).unwrap().problems.len()), (vec!["R_0805".to_string(), "R_1206".into()], 0));
        std::fs::write(dir.join("libraries.json"), "{\"version\": 0").unwrap();
        Index::default().load(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
