//! What the app remembers: the folder and the project that were open last, and the folders before that. Kept in `settings.json`, in the folder
//! with the app's data, never next to the KiCad files.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// Folders that are remembered. The start card has room for them.
const RECENT: usize = 6;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folder: Option<PathBuf>,
    pub project: Option<PathBuf>,
    /// Folders with projects, the last one first.
    pub recent: Vec<PathBuf>,
    /// Nothing can be edited.
    pub only_look: bool,
    /// None until the user has chosen.
    pub keys: Option<Keys>,
    /// The parts that were placed last, the last one first.
    pub parts: Vec<Part>,
}

/// A symbol with its footprint, or a footprint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub symbol: bool,
    pub library: String,
    pub name: String,
    pub footprint: String,
}

/// Parts that are remembered, of each kind.
const PARTS: usize = 12;

pub fn parts(app: &AppHandle) -> Vec<Part> {
    dir(app).map(|d| Settings::read(&d).parts).unwrap_or_default()
}

pub fn used(app: &AppHandle, part: Part) -> Result<(), String> {
    let Some(dir) = dir(app) else { return Ok(()) };
    Settings::change(&dir, |s| s.place(part)).map_err(|e| format!("Can't remember the part for the next time: {e}"))
}

/// The shortcuts: BoardView's own or KiCad's, and the commands that were given others. The page knows what they mean.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    set: String,
    changed: BTreeMap<String, Vec<String>>,
}

#[tauri::command(async)]
pub fn keys(app: AppHandle) -> Option<Keys> {
    dir(&app).and_then(|d| Settings::read(&d).keys)
}

#[tauri::command(async)]
pub fn set_keys(app: AppHandle, keys: Keys) -> Result<(), String> {
    let Some(dir) = dir(&app) else { return Ok(()) };
    Settings::change(&dir, |s| s.keys = Some(keys)).map_err(|e| format!("Can't remember the shortcuts for the next time: {e}"))
}

/// A folder that was open before, as the page gets it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Recent {
    path: PathBuf,
    name: String,
    /// The folder that it is in.
    within: String,
}

#[tauri::command(async)]
pub fn recent_folders(app: AppHandle) -> Vec<Recent> {
    dir(&app).map(|d| Settings::read(&d).recent()).unwrap_or_default()
}

#[tauri::command(async)]
pub fn clear_recent_folders(app: AppHandle) -> Result<(), String> {
    let Some(dir) = dir(&app) else { return Ok(()) };
    Settings::change(&dir, |s| s.recent.clear()).map_err(|e| format!("Can't clear the recent folders: {e}"))
}

/// The folder with the app's data. The smoke test sets one of its own.
pub fn dir(app: &AppHandle) -> Option<PathBuf> {
    std::env::var_os("BOARDVIEW_DATA").map(PathBuf::from).or_else(|| app.path().app_config_dir().ok())
}

/// Where the app keeps what is large or only for this computer, such as the versions before a save.
pub fn store(app: &AppHandle) -> Option<PathBuf> {
    std::env::var_os("BOARDVIEW_DATA").map(PathBuf::from).or_else(|| app.path().app_local_data_dir().ok())
}

impl Settings {
    /// Remembers that a part was placed.
    fn place(&mut self, part: Part) {
        self.parts.retain(|p| (p.symbol, &p.library, &p.name) != (part.symbol, &part.library, &part.name));
        self.parts.insert(0, part);
        let mut left = [PARTS; 2];
        self.parts.retain(|p| {
            let left = &mut left[usize::from(p.symbol)];
            let keep = *left > 0;
            *left = left.saturating_sub(1);
            keep
        });
    }

    pub fn remember(&mut self, folder: &Path) {
        self.recent.retain(|f| f != folder);
        self.recent.insert(0, folder.to_path_buf());
        self.recent.truncate(RECENT);
    }

    /// Those that are there now. The others stay remembered: they can be on a disk that is plugged in again.
    fn recent(&self) -> Vec<Recent> {
        let text = |p: Option<&Path>| p.map(|p| p.display().to_string()).unwrap_or_default();
        let there = self.recent.iter().filter(|f| f.is_dir());
        there.map(|f| Recent { path: f.clone(), name: text(f.file_name().map_or(Some(f), |n| Some(Path::new(n)))), within: text(f.parent()) }).collect()
    }

    /// Without a file, or with one that can't be read, nothing is set.
    pub fn read(data: &Path) -> Self {
        std::fs::read(data.join("settings.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
    }

    /// Reads, changes and writes them, one at a time: the page can ask for several things at once.
    pub fn change(data: &Path, change: impl FnOnce(&mut Self)) -> std::io::Result<()> {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap();
        let mut settings = Settings::read(data);
        change(&mut settings);
        settings.write(data)
    }

    fn write(&self, data: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(data)?;
        let new = data.join("settings.json.new");
        std::fs::write(&new, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(new, data.join("settings.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_read_back_and_a_damaged_file_counts_as_none() {
        let dir = std::env::temp_dir().join(format!("boardview-settings-{}", std::process::id()));
        assert_eq!(Settings::read(&dir), Settings::default());
        let settings = Settings {
            folder: Some("/a".into()),
            project: Some("/a/b.kicad_pro".into()),
            recent: vec!["/a".into()],
            only_look: true,
            keys: Some(Keys { set: "kicad".into(), changed: [("move".to_string(), vec!["Shift+M".to_string()])].into() }),
            parts: vec![Part { symbol: true, library: "Device".into(), name: "R".into(), footprint: "R_0805".into() }],
        };
        settings.write(&dir).unwrap();
        assert_eq!(Settings::read(&dir), settings);
        std::fs::write(dir.join("settings.json"), "{").unwrap();
        assert_eq!(Settings::read(&dir), Settings::default());
        // As it was written before there was a list.
        std::fs::write(dir.join("settings.json"), r#"{"folder": "/a", "project": null}"#).unwrap();
        assert_eq!(Settings::read(&dir), Settings { folder: Some("/a".into()), ..Default::default() });
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn changes_at_the_same_time_are_all_kept() {
        let dir = std::env::temp_dir().join(format!("boardview-change-{}", std::process::id()));
        std::thread::scope(|s| {
            for n in 0..RECENT {
                let dir = &dir;
                s.spawn(move || Settings::change(dir, |s| s.remember(Path::new(&format!("/{n}")))).unwrap());
            }
            s.spawn(|| Settings::change(&dir, |s| s.project = Some("/a.kicad_pro".into())).unwrap());
        });
        let settings = Settings::read(&dir);
        assert_eq!((settings.recent.len(), settings.project), (RECENT, Some("/a.kicad_pro".into())));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_part_is_remembered_once_and_symbols_dont_push_out_footprints() {
        let mut settings = Settings::default();
        let part = |symbol, name: &str| Part { symbol, library: "Device".into(), name: name.into(), ..Part::default() };
        settings.place(part(false, "R_0805"));
        (0..20).for_each(|n| settings.place(part(true, &format!("R{n}"))));
        settings.place(Part { footprint: "R_0805".into(), ..part(true, "R15") });
        let names: Vec<_> = settings.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!((names.len(), &names[..3], names.last()), (PARTS + 1, &["R15", "R19", "R18"][..], Some(&"R_0805")));
        assert_eq!(settings.parts[0].footprint, "R_0805");
    }

    #[test]
    fn recent_folders_are_there_once_the_last_first_and_only_a_few() {
        let mut settings = Settings::default();
        for n in 0..RECENT + 2 {
            settings.remember(Path::new(&format!("/{n}")));
        }
        settings.remember(Path::new("/3"));
        settings.remember(Path::new("/3/"));
        assert_eq!(settings.recent, ["/3", "/7", "/6", "/5", "/4", "/2"].map(PathBuf::from));
    }

    #[test]
    fn a_recent_folder_that_is_gone_is_not_listed_until_it_is_back() {
        let root = std::env::temp_dir().join(format!("boardview-recent-{}", std::process::id()));
        let (stays, goes) = (root.join("stays"), root.join("goes"));
        std::fs::create_dir_all(&stays).unwrap();
        std::fs::create_dir_all(&goes).unwrap();
        let mut settings = Settings::default();
        settings.remember(&stays);
        settings.remember(&goes);
        let names = |s: &Settings| s.recent().into_iter().map(|r| r.name).collect::<Vec<_>>();
        assert_eq!(names(&settings), ["goes", "stays"]);
        std::fs::remove_dir(&goes).unwrap();
        assert_eq!(settings.recent(), [Recent { path: stays, name: "stays".into(), within: root.display().to_string() }]);
        std::fs::create_dir(&goes).unwrap();
        assert_eq!(names(&settings), ["goes", "stays"]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
