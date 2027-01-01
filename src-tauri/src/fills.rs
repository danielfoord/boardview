//! Which boards were saved with zones whose copper no longer fits what is around it. Kept in `fills.json`, by what is in
//! the file: once the zones are filled again, here or in KiCad, it is another one.

use crate::save::Digest;
use std::fmt::Write;
use std::path::Path;
use std::sync::Mutex;

/// Those that were saved last. Who goes back farther than that fills the zones anyway.
const MOST: usize = 500;

#[derive(Default)]
pub struct Fills(Mutex<Vec<String>>);

fn named(digest: &[u8; 32]) -> String {
    digest.iter().fold(String::new(), |mut all, b| {
        let _ = write!(all, "{b:02x}");
        all
    })
}

impl Fills {
    pub fn read(&self, data: &Path) {
        let kept = std::fs::read(data.join("fills.json")).ok().and_then(|t| serde_json::from_slice(&t).ok());
        *self.0.lock().unwrap() = kept.unwrap_or_default();
    }

    pub fn out_of_date(&self, file: &Digest) -> bool {
        file.as_ref().is_some_and(|d| self.0.lock().unwrap().contains(&named(d)))
    }

    /// Remembers it also for the next start, if there is a folder for that.
    pub fn add(&self, data: Option<&Path>, file: &[u8; 32]) -> std::io::Result<()> {
        let mut all = self.0.lock().unwrap();
        let name = named(file);
        all.retain(|n| *n != name);
        all.push(name);
        let over = all.len().saturating_sub(MOST);
        all.drain(..over);
        let Some(data) = data else { return Ok(()) };
        std::fs::create_dir_all(data)?;
        std::fs::write(data.join("fills.json"), serde_json::to_vec(&*all)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_is_remembered_until_the_next_start() {
        let dir = std::env::temp_dir().join(format!("boardview-fills-{}", std::process::id()));
        let fills = Fills::default();
        fills.add(Some(&dir), &[1; 32]).unwrap();
        for n in 0..MOST {
            fills.add(Some(&dir), &crate::save::digest(&n.to_le_bytes())).unwrap();
        }
        let next = Fills::default();
        next.read(&dir);
        assert!(next.out_of_date(&Some(crate::save::digest(&0usize.to_le_bytes()))));
        assert!(!next.out_of_date(&Some([1; 32])) && !next.out_of_date(&None));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
