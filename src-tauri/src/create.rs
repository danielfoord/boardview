//! Makes new projects: an empty one, or a copy of another under a new name. Nothing that is there is ever written over.

use crate::folder;
use kicad::Kind;
use serde::Serialize;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// A project that nobody has chosen on purpose, such as one with a home folder around it.
const MOST_FILES: usize = 5000;
const DEPTH: usize = 12;

/// Why it can't be the name of a project, which its files have too.
fn wrong_name(name: &str) -> Option<&'static str> {
    match name {
        "" => Some("A project has to have a name."),
        _ if name.trim() != name || name.starts_with('.') || name.ends_with('.') => Some("The name of a project can't begin or end with a space or a dot."),
        _ if name.contains(|c: char| c.is_control() || "/\\:*?\"<>|".contains(c)) => Some("The name of a project can't have one of / \\ : * ? \" < > | in it."),
        _ => None,
    }
}

/// What a copy of a project would have in it.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Template {
    files: usize,
    bytes: u64,
}

#[tauri::command(async)]
pub fn about_template(path: PathBuf) -> Result<Template, String> {
    let all = to_copy(&path)?;
    Ok(Template { files: all.len(), bytes: all.iter().filter_map(|f| fs::metadata(f).ok()).map(|m| m.len()).sum() })
}

/// The files of a project, without what is only of use where it is: versions before, locks, what KiCad remembers of its
/// windows, hidden files, and other projects.
fn to_copy(project: &Path) -> Result<Vec<PathBuf>, String> {
    if folder::extension(project) != Some("kicad_pro") || !project.is_file() {
        return Err(format!("{} is not a KiCad project.", project.display()));
    }
    let home = project.parent().ok_or("It is in no folder.")?;
    let mut all = Vec::new();
    walk(home, project, DEPTH, &mut all).map_err(|e| format!("{} can't be read: {e}", home.display()))?;
    if all.len() > MOST_FILES {
        return Err(format!("There are more than {MOST_FILES} files in {}. A project to start from needs a folder of its own.", home.display()));
    }
    all.sort();
    Ok(all)
}

fn walk(dir: &Path, project: &Path, depth: usize, all: &mut Vec<PathBuf>) -> io::Result<()> {
    let entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    let others: Vec<String> = entries.iter().map(|e| e.path()).filter(|p| folder::extension(p) == Some("kicad_pro") && p != project).map(|p| folder::name_of(&p)).collect();
    let root = project.parent() == Some(dir);
    if !root && !others.is_empty() {
        return Ok(());
    }
    for entry in entries {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        let left = name.starts_with(['.', '~', '#']) || name.starts_with("_autosave-") || name == "fp-info-cache" || name.ends_with("-backups");
        if left || all.len() > MOST_FILES {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            // That of a template of KiCad's has its description.
            let skip = matches!(name.as_str(), "node_modules" | "target") || (root && name == "meta" && path.join("info.html").is_file());
            if depth > 0 && !skip {
                walk(&path, project, depth - 1, all)?;
            }
        } else if path.is_file() {
            let of_another = root && folder::extension(&path).is_some_and(|e| OWN.contains(&e)) && others.contains(&folder::name_of(&path));
            if !of_another && !matches!(folder::extension(&path), Some("kicad_prl" | "lck")) {
                all.push(path);
            }
        }
    }
    Ok(())
}

/// The files that have the project's name.
const OWN: [&str; 4] = ["kicad_pro", "kicad_sch", "kicad_pcb", "kicad_dru"];

/// Removes what was made, if it isn't all made.
#[derive(Default)]
struct Made {
    files: Vec<PathBuf>,
    folders: Vec<PathBuf>,
    whole: bool,
}

impl Drop for Made {
    fn drop(&mut self) {
        if !self.whole {
            self.files.iter().for_each(|f| drop(fs::remove_file(f)));
            // Only one that is empty goes.
            self.folders.iter().rev().for_each(|f| drop(fs::remove_dir(f)));
        }
    }
}

impl Made {
    fn folder(&mut self, folder: &Path) -> io::Result<()> {
        if folder.is_dir() {
            return Ok(());
        }
        if let Some(above) = folder.parent() {
            self.folder(above)?;
        }
        fs::create_dir(folder)?;
        self.folders.push(folder.into());
        Ok(())
    }

    /// Fails if there is such a file.
    fn file(&mut self, path: &Path, write: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            self.folder(folder)?;
        }
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
        self.files.push(path.into());
        write(&mut file)?;
        file.sync_all()
    }
}

/// Makes a project in `folder`, or in a new folder of its own in that. `like` is another project, which is copied. Gives
/// the new project's file.
fn create(folder: &Path, name: &str, own_folder: bool, like: Option<&Path>, id: &str) -> Result<PathBuf, String> {
    if let Some(why) = wrong_name(name) {
        return Err(why.into());
    }
    if !folder.is_dir() {
        return Err(format!("There is no folder {}.", folder.display()));
    }
    let home = if own_folder { folder.join(name) } else { folder.to_path_buf() };
    if own_folder && fs::read_dir(&home).is_ok_and(|mut all| all.next().is_some()) {
        return Err(format!("There is a folder {} already, with something in it.", home.display()));
    }
    // Before anything is made: the new folder can be inside the old one.
    let copied = like.map(to_copy).transpose()?;
    let mut made = Made::default();
    let failed = |path: &Path, e: io::Error| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            format!("There is a {} already. Nothing was made.", path.display())
        } else {
            format!("{} can't be made: {e}. Nothing was made.", path.display())
        }
    };
    let (Some(like), Some(copied)) = (like, copied) else {
        for (ending, text) in kicad::new_project(name, id) {
            let path = home.join(format!("{name}.{ending}"));
            made.file(&path, |f| f.write_all(text.as_bytes())).map_err(|e| failed(&path, e))?;
        }
        made.whole = true;
        return Ok(home.join(format!("{name}.kicad_pro")));
    };
    let (from, old) = (like.parent().unwrap_or(like), folder::name_of(like));
    for path in copied {
        let (within, ending) = (path.strip_prefix(from).unwrap_or(&path), folder::extension(&path).unwrap_or_default());
        let own = path.parent() == Some(from) && OWN.contains(&ending) && folder::name_of(&path) == old;
        let to = if own { home.join(format!("{name}.{ending}")) } else { home.join(within) };
        let text = match Kind::of(ending).filter(|k| matches!(k, Kind::Sheet) || (own && *k == Kind::Project)) {
            Some(kind) => {
                let text = fs::read_to_string(&path).map_err(|e| format!("{} can't be read: {e}. Nothing was made.", path.display()))?;
                kicad::renamed(kind, &text, &old, name).map_err(|e| format!("{} can't be read: {e}. Nothing was made.", path.display()))?
            }
            None => None,
        };
        let done = made.file(&to, |f| match &text {
            Some(text) => f.write_all(text.as_bytes()),
            None => io::copy(&mut fs::File::open(&path)?, f).map(drop),
        });
        done.map_err(|e| failed(&to, e))?;
    }
    made.whole = true;
    Ok(home.join(format!("{name}.kicad_pro")))
}

#[tauri::command(async)]
pub fn new_project(folder: PathBuf, name: String, own_folder: bool, like: Option<PathBuf>) -> Result<PathBuf, String> {
    create(&folder, &name, own_folder, like.as_deref(), &crate::edit::new_id())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boardview-create-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// All files in a folder, from there.
    fn all(dir: &Path) -> Vec<String> {
        fn into(dir: &Path, root: &Path, found: &mut Vec<String>) {
            for path in fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
                if path.is_dir() { into(&path, root, found) } else { found.push(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")) }
            }
        }
        let mut found = Vec::new();
        into(dir, dir, &mut found);
        found.sort();
        found
    }

    #[test]
    fn a_new_project_is_in_a_folder_of_its_own_and_never_takes_the_place_of_anything() {
        let dir = desk("new");
        assert_eq!(create(&dir, "lamp", true, None, "1").unwrap(), dir.join("lamp/lamp.kicad_pro"));
        assert_eq!(all(&dir), ["lamp/lamp.kicad_pcb", "lamp/lamp.kicad_pro", "lamp/lamp.kicad_sch"]);
        assert!(create(&dir, "lamp", true, None, "1").unwrap_err().contains("something in it"));
        // One file with the name is enough, and then none of the others is made.
        fs::write(dir.join("torch.kicad_pcb"), "mine").unwrap();
        assert!(create(&dir, "torch", false, None, "1").unwrap_err().contains("Nothing was made"));
        assert_eq!(all(&dir).iter().filter(|f| f.starts_with("torch")).collect::<Vec<_>>(), ["torch.kicad_pcb"]);
        assert_eq!(fs::read_to_string(dir.join("torch.kicad_pcb")).unwrap(), "mine");
        create(&dir, "beside", false, None, "1").unwrap();
        assert!(dir.join("beside.kicad_sch").is_file());
        for wrong in ["", " a", "a.", ".a", "a/b", "a:b", "a\nb"] {
            assert!(create(&dir, wrong, true, None, "1").is_err(), "{wrong}");
        }
        assert!(create(&dir.join("gone"), "lamp", true, None, "1").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_copy_has_everything_but_what_is_only_of_use_there() {
        let dir = desk("copy");
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/night-light");
        let home = dir.join("old");
        for file in all(&example) {
            let to = home.join(&file);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(example.join(&file), to).unwrap();
        }
        let before = all(&home);
        for more in [
            ".git/config",
            "night-light.kicad_prl",
            "~night-light.kicad_sch.lck",
            "night-light-backups/a.zip",
            "fp-info-cache",
            "_autosave-night-light.kicad_pcb",
            "other.kicad_pro",
            "other.kicad_pcb",
            "inner/x.kicad_pro",
            "inner/x.kicad_sch",
        ] {
            let path = home.join(more);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "{}").unwrap();
        }
        let old = home.join("night-light.kicad_pro");
        assert_eq!(about_template(old.clone()).unwrap().files, before.len());
        // Also into the folder that it is copied from.
        let new = create(&home, "torch", true, Some(&old), "1").unwrap();
        let named = |f: &String| if f.starts_with("night-light.") { f.replace("night-light", "torch") } else { f.clone() };
        let mut wanted: Vec<_> = before.iter().map(named).collect();
        wanted.sort();
        assert_eq!(all(new.parent().unwrap()), wanted);
        let read = |f: &str| fs::read_to_string(new.with_file_name(f)).unwrap();
        for sheet in ["torch.kicad_sch", "channel.kicad_sch"] {
            assert!(read(sheet).contains("(project \"torch\"") && !read(sheet).contains("night-light"), "{sheet}");
        }
        assert!(read("torch.kicad_pro").contains("\"filename\": \"torch.kicad_pro\""));
        assert!(read("sym-lib-table") == fs::read_to_string(home.join("sym-lib-table")).unwrap());
        // One that can't be read stops it, and nothing is left behind.
        fs::write(home.join("channel.kicad_sch"), "(kicad_sch").unwrap();
        assert!(create(&dir, "third", true, Some(&old), "1").unwrap_err().contains("channel.kicad_sch"));
        assert!(!dir.join("third").exists());
        assert!(about_template(home.join("night-light.kicad_sch")).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
