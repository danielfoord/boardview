//! What the app remembers: the folder and the project that were open last. Kept in `settings.json`, in the folder
//! with the app's data. Nothing is ever written next to the KiCad files.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folder: Option<PathBuf>,
    pub project: Option<PathBuf>,
}

/// The folder with the app's data. The smoke test sets one of its own.
pub fn dir(app: &AppHandle) -> Option<PathBuf> {
    std::env::var_os("BOARDVIEW_DATA").map(PathBuf::from).or_else(|| app.path().app_config_dir().ok())
}

impl Settings {
    /// Without a file, or with one that can't be read, nothing is set.
    pub fn read(data: &Path) -> Self {
        std::fs::read(data.join("settings.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
    }

    pub fn write(&self, data: &Path) -> std::io::Result<()> {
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
        let settings = Settings { folder: Some("/a".into()), project: Some("/a/b.kicad_pro".into()) };
        settings.write(&dir).unwrap();
        assert_eq!(Settings::read(&dir), settings);
        std::fs::write(dir.join("settings.json"), "{").unwrap();
        assert_eq!(Settings::read(&dir), Settings::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
