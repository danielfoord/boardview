//! The files of a project that are open, and every change to them since.

use crate::file::{File, LookOnly};
use crate::text::Text;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Pieces of one file that took the place of others.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub file: PathBuf,
    /// The first of them.
    pub at: usize,
    pub was: Vec<Text>,
    pub now: Vec<Text>,
}

impl Edit {
    pub fn back(&self) -> Self {
        Edit { file: self.file.clone(), at: self.at, was: self.now.clone(), now: self.was.clone() }
    }
}

/// What the user did in one go. It is undone in one go too.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Such as "Value of R1".
    pub name: String,
    /// In the order they were made.
    pub edits: Vec<Edit>,
}

/// Why a change wasn't made.
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    /// The name of the file, and why.
    LookOnly(String, LookOnly),
    NotOpen(PathBuf),
    /// For one that names something that isn't there.
    Missing(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Refused::LookOnly(file, why) => write!(f, "{file} can't be edited. {why}"),
            Refused::NotOpen(file) => write!(f, "{} isn't open", file.display()),
            Refused::Missing(what) => f.write_str(what),
        }
    }
}
impl std::error::Error for Refused {}

struct Open {
    now: File,
    /// As it is on the disk. None if that is something else, which is to be written over.
    disk: Option<File>,
}

#[derive(Default)]
pub struct Project {
    files: BTreeMap<PathBuf, Open>,
    changes: Vec<Change>,
    /// How many of them are done. The others were undone.
    done: usize,
    /// How many were done when everything was saved last. None if there is no way back to that.
    saved: Option<usize>,
}

/// A change that is being made.
pub struct Work<'a> {
    files: &'a mut BTreeMap<PathBuf, Open>,
    edits: Vec<Edit>,
}

impl Work<'_> {
    pub fn files(&self) -> impl Iterator<Item = (&Path, &File)> {
        self.files.iter().map(|(path, open)| (path.as_path(), &open.now))
    }

    /// The files that this has changed so far.
    pub fn changed(&self) -> impl Iterator<Item = &Path> {
        self.edits.iter().map(|e| e.file.as_path())
    }

    /// Puts other pieces in the place of those in the range.
    pub fn replace(&mut self, file: &Path, at: Range<usize>, with: Vec<Text>) -> Result<(), Refused> {
        let open = self.files.get_mut(file).ok_or_else(|| Refused::NotOpen(file.into()))?;
        if let Some(why) = open.now.look_only() {
            return Err(Refused::LookOnly(file.file_name().unwrap_or_default().to_string_lossy().into(), why));
        }
        if open.now.pieces()[at.clone()] != *with {
            let start = at.start;
            let was = open.now.replace(at, with.iter().cloned());
            self.edits.push(Edit { file: file.into(), at: start, was, now: with });
        }
        Ok(())
    }
}

impl Project {
    /// Takes in a file as it is on the disk. If it was open with another text and there are changes to it, nothing can
    /// be undone any more: they are about pieces that may no longer be there.
    pub fn open(&mut self, path: &Path, file: File) {
        if let Some(open) = self.files.get_mut(path) {
            if open.disk.as_ref().is_some_and(|disk| disk.same(&file)) {
                return;
            }
            if open.now.same(&file) {
                open.disk = Some(file);
                return;
            }
        }
        if self.changes.iter().any(|c| c.edits.iter().any(|e| e.file == path)) {
            self.changes.clear();
            self.done = 0;
            self.saved = None;
        }
        self.files.insert(path.into(), Open { now: file.clone(), disk: Some(file) });
    }

    pub fn file(&self, path: &Path) -> Option<&File> {
        self.files.get(path).map(|open| &open.now)
    }

    pub fn files(&self) -> impl Iterator<Item = (&Path, &File)> {
        self.files.iter().map(|(path, open)| (path.as_path(), &open.now))
    }

    /// Makes a change completely, or not at all if `work` fails. Gives the edits that were made: none if everything
    /// is as it was.
    pub fn change<E>(&mut self, name: &str, work: impl FnOnce(&mut Work) -> Result<(), E>) -> Result<Vec<Edit>, E> {
        let mut making = Work { files: &mut self.files, edits: Vec::new() };
        let result = work(&mut making);
        let edits = making.edits;
        if let Err(why) = result {
            edits.iter().rev().for_each(|e| self.make(&e.back()));
            return Err(why);
        }
        if !edits.is_empty() {
            self.changes.truncate(self.done);
            self.saved = self.saved.filter(|n| *n <= self.done);
            self.changes.push(Change { name: name.into(), edits: edits.clone() });
            self.done += 1;
        }
        Ok(edits)
    }

    fn make(&mut self, edit: &Edit) {
        let open = self.files.get_mut(&edit.file).expect("a changed file stays open");
        open.now.replace(edit.at..edit.at + edit.was.len(), edit.now.iter().cloned());
    }

    /// Takes the last change back. Gives its name and the edits that did it.
    pub fn undo(&mut self) -> Option<(String, Vec<Edit>)> {
        let change = self.changes.get(self.done.checked_sub(1)?)?;
        let (name, edits) = (change.name.clone(), change.edits.iter().rev().map(Edit::back).collect::<Vec<_>>());
        edits.iter().for_each(|e| self.make(e));
        self.done -= 1;
        Some((name, edits))
    }

    /// Makes the change again that was undone last.
    pub fn redo(&mut self) -> Option<(String, Vec<Edit>)> {
        let change = self.changes.get(self.done)?.clone();
        change.edits.iter().for_each(|e| self.make(e));
        self.done += 1;
        Some((change.name, change.edits))
    }

    /// The names of the changes that undo and redo are about.
    pub fn next(&self) -> (Option<&str>, Option<&str>) {
        let name = |n: Option<usize>| Some(self.changes.get(n?)?.name.as_str());
        (name(self.done.checked_sub(1)), name(Some(self.done)))
    }

    /// The files that undo, or redo, would change.
    pub fn about(&self, redo: bool) -> Vec<&Path> {
        let change = if redo { self.changes.get(self.done) } else { self.done.checked_sub(1).and_then(|n| self.changes.get(n)) };
        change.map(|c| c.edits.iter().map(|e| e.file.as_path()).collect()).unwrap_or_default()
    }

    /// The files that aren't on the disk as they are here.
    pub fn unsaved(&self) -> Vec<&Path> {
        self.files.iter().filter(|(_, open)| open.disk.as_ref().is_none_or(|disk| !open.now.same(disk))).map(|(path, _)| path.as_path()).collect()
    }

    /// Call when a file was written with this text. What was done before can still be undone.
    pub fn saved(&mut self, path: &Path, file: File) {
        if let Some(open) = self.files.get_mut(path) {
            open.disk = Some(file);
        }
        if self.unsaved().is_empty() {
            self.saved = Some(self.done);
        }
    }

    /// What was done since everything was saved, as far as that is known.
    pub fn since(&self) -> Vec<String> {
        match self.saved {
            Some(saved) if saved > self.done => self.changes[self.done..saved].iter().rev().map(|c| format!("Undo {}", c.name)).collect(),
            saved => self.changes[saved.unwrap_or(0)..self.done].iter().map(|c| c.name.clone()).collect(),
        }
    }

    /// The disk has another version by now, and the one here is to take its place. It isn't saved until that is done.
    pub fn keep(&mut self, path: &Path) {
        if let Some(open) = self.files.get_mut(path) {
            open.disk = None;
        }
    }
}
