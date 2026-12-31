//! Finds the KiCad projects in a folder, and reads their files. Nothing here writes: `save.rs` does.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Deep enough for a repository with a folder per module, and an end to it for a home folder.
const DEPTH: usize = 8;

#[derive(Debug, PartialEq, Serialize)]
pub struct Project {
    /// The `.kicad_pro` file.
    pub path: PathBuf,
    pub name: String,
    /// The project's folder, from the opened one.
    pub folder: String,
}

/// The projects, in order of their path. Links to folders are not followed.
pub fn projects(root: &Path) -> Result<Vec<Project>, String> {
    let mut found = Vec::new();
    std::fs::read_dir(root).map_err(|e| format!("Can't read {}: {e}", root.display()))?;
    walk(root, root, DEPTH, &mut found);
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

fn walk(root: &Path, dir: &Path, depth: usize, found: &mut Vec<Project>) {
    // A folder inside that can't be read is passed over.
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        let Ok(kind) = entry.file_type() else { continue };
        if name.starts_with('.') || name.starts_with("_autosave-") {
            continue;
        }
        if kind.is_dir() {
            let skip = name.ends_with("-backups") || matches!(name.as_str(), "node_modules" | "target" | "Library");
            if depth > 0 && !skip {
                walk(root, &path, depth - 1, found);
            }
        } else if extension(&path) == Some("kicad_pro") {
            found.push(Project { name: name_of(&path), folder: dir.strip_prefix(root).unwrap_or(dir).to_string_lossy().replace('\\', "/"), path });
        }
    }
}

pub fn extension(path: &Path) -> Option<&str> {
    path.extension()?.to_str()
}

/// The project of a board or a sheet: the one with its name, or else the only one in its folder. A sheet inside
/// another has a name of its own.
pub fn project_of(file: &Path) -> PathBuf {
    let own = file.with_extension("kicad_pro");
    if own.is_file() {
        return own;
    }
    let folder = file.parent().unwrap_or(file);
    let mut others = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    let mut others = others.by_ref().filter(|p| extension(p) == Some("kicad_pro") && p.is_file());
    match (others.next(), others.next()) {
        (Some(only), None) => only,
        _ => own,
    }
}

/// The name of a project's file, without its ending.
pub fn name_of(project: &Path) -> String {
    project.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Only files of KiCad, so that the page can't ask for anything else.
pub fn check(path: &Path) -> Result<(), String> {
    match extension(path) {
        Some("kicad_pro" | "kicad_pcb" | "kicad_sch" | "kicad_wks") => Ok(()),
        _ => Err(format!("{} is not a KiCad file", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_projects_in_folders_and_passes_over_backups() {
        let root = std::env::temp_dir().join(format!("boardview-folder-{}", std::process::id()));
        for file in ["b/board/main/two.kicad_pro", "a/one.kicad_pro", "a/one.kicad_pcb", "a/one-backups/one.kicad_pro", ".git/x.kicad_pro", "a/_autosave-one.kicad_pro"] {
            let file = root.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "{}").unwrap();
        }
        let found = projects(&root).unwrap();
        let names: Vec<_> = found.iter().map(|p| (p.name.as_str(), p.folder.as_str())).collect();
        assert_eq!(names, [("one", "a"), ("two", "b/board/main")]);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(projects(&root).is_err());
    }

    #[test]
    fn a_sheet_belongs_to_the_only_project_beside_it() {
        let root = std::env::temp_dir().join(format!("boardview-project-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = |name: &str| root.join(name);
        std::fs::write(file("main.kicad_pro"), "{}").unwrap();
        assert_eq!(project_of(&file("main.kicad_pcb")), file("main.kicad_pro"));
        assert_eq!(project_of(&file("power.kicad_sch")), file("main.kicad_pro"));
        std::fs::write(file("other.kicad_pro"), "{}").unwrap();
        assert_eq!(project_of(&file("other.kicad_pcb")), file("other.kicad_pro"));
        assert_eq!(project_of(&file("power.kicad_sch")), file("power.kicad_pro"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_kicad_files_can_be_read() {
        assert!(check(Path::new("/a/b.kicad_sch")).is_ok());
        for other in ["/a/id_rsa", "/a/.env", "/a/b.kicad_sch.txt", "/a/kicad_sch"] {
            assert!(check(Path::new(other)).is_err(), "{other}");
        }
    }
}
