//! KiCad's lock files. Its editors put one beside the board, or the first sheet, that they have open, and warn if
//! there is one already: `~lamp.kicad_pcb.lck` with who has it open. BoardView does the same as long as it has changes
//! that aren't saved. Found out by watching KiCad 10.0.9.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Holder {
    hostname: String,
    username: String,
}

/// KiCad shows the name: "already open by 'ann (BoardView)' at 'desk'". With only the name it would take the lock for
/// one that it left behind itself, and not warn.
const MARK: &str = " (BoardView)";

fn me() -> Holder {
    let user = ["USER", "USERNAME"].iter().find_map(|v| std::env::var(v).ok()).unwrap_or_else(|| "someone".into());
    let host = gethostname::gethostname().to_string_lossy().split('.').next().unwrap_or_default().to_string();
    Holder { hostname: host, username: user + MARK }
}

fn beside(file: &Path) -> PathBuf {
    file.with_file_name(format!("~{}.lck", file.file_name().unwrap_or_default().to_string_lossy()))
}

fn read(file: &Path) -> Option<Holder> {
    let text = std::fs::read(beside(file)).ok()?;
    Some(serde_json::from_slice(&text).unwrap_or_else(|_| Holder { hostname: "an unknown computer".into(), username: "someone".into() }))
}

/// Who else has the file open, as far as its lock says: KiCad leaves it behind if it crashes.
pub fn held(file: &Path) -> Option<String> {
    read(file).filter(|h| *h != me()).map(|h| format!("{} on {}", h.username, h.hostname))
}

/// Whether there is a lock of BoardView's now. One that it left behind counts. In a folder that can't be written to
/// there is none, and saving will say why.
pub fn take(file: &Path) -> bool {
    let lock = beside(file);
    let new = std::fs::OpenOptions::new().write(true).create_new(true).open(&lock);
    match new {
        Ok(new) => {
            let written = serde_json::to_writer(new, &me()).is_ok();
            if !written {
                let _ = std::fs::remove_file(lock);
            }
            written
        }
        Err(_) => read(file).is_some_and(|h| h == me()),
    }
}

/// Removes the lock, if it is still BoardView's.
pub fn release(file: &Path) {
    if read(file).is_some_and(|h| h == me()) {
        let _ = std::fs::remove_file(beside(file));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_is_taken_and_released_and_one_of_kicad_stays() {
        let dir = std::env::temp_dir().join(format!("boardview-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (board, lock) = (dir.join("lamp.kicad_pcb"), dir.join("~lamp.kicad_pcb.lck"));
        assert_eq!(held(&board), None);
        assert!(take(&board) && take(&board));
        let written: serde_json::Value = serde_json::from_slice(&std::fs::read(&lock).unwrap()).unwrap();
        assert!(written["username"].as_str().unwrap().ends_with(" (BoardView)"));
        assert!(!written["hostname"].as_str().unwrap().is_empty());
        assert_eq!(held(&board), None);
        release(&board);
        assert!(!lock.exists());
        // As KiCad 10 writes it.
        std::fs::write(&lock, r#"{"hostname":"desk","username":"ann"}"#).unwrap();
        assert_eq!(held(&board).unwrap(), "ann on desk");
        assert!(!take(&board));
        release(&board);
        assert!(lock.exists());
        std::fs::write(&lock, "").unwrap();
        assert_eq!(held(&board).unwrap(), "someone on an unknown computer");
        std::fs::remove_dir_all(&dir).unwrap();
        // The folder is gone.
        assert!(!take(&board));
        release(&board);
    }
}
