//! Gets KiCad's own libraries for somebody without KiCad, when they ask for them, from where KiCad's librarians keep
//! them. They go into BoardView's folder as they are, and only once everything is there and is what it should be.

use crate::index::What;
use crate::{places, settings};
use flate2::read::GzDecoder;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager, State};

/// A newer one needs the other numbers below too. A wrong digest says what it is instead.
const VERSION: &str = "10.0.9";
const FROM: &str = "https://gitlab.com/kicad/libraries";

struct Set {
    repo: &'static str,
    what: What,
    /// Bytes that come over the network, and files that are in it. GitLab makes the archive when it is asked for one, so
    /// that the first can differ a little.
    download: u64,
    files: usize,
    parts: usize,
    /// Of the files, not of the archive.
    digest: &'static str,
}
const SETS: [Set; 2] = [
    Set {
        repo: "kicad-symbols",
        what: What::Symbols,
        download: 12_132_267,
        files: 22_941,
        parts: 22_937,
        digest: "29d6af70dafa877f75be93d947f394dc28ff1d90f9ec7bd6402de2afc0a28721",
    },
    Set {
        repo: "kicad-footprints",
        what: What::Footprints,
        download: 12_141_553,
        files: 15_530,
        parts: 15_472,
        digest: "6adabe71f65301918526a6d2700e9e8017a530c3cb3f672eef1a4bc77fbb158b",
    },
];
/// What both take on a disk, where a file takes at least 4 kB.
const ON_DISK: u64 = 474_000_000;

#[derive(Default)]
pub struct Fetching {
    busy: AtomicBool,
    stop: AtomicBool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kicads {
    /// There are some: of an installed KiCad, or those that were fetched.
    there: bool,
    /// The version that was fetched, if those are the ones in use.
    fetched: Option<String>,
    version: &'static str,
    from: &'static str,
    download: u64,
    on_disk: u64,
    symbols: usize,
    footprints: usize,
    folder: PathBuf,
}

/// Where one of the archive's files belongs. None if nobody needs it, or if it would end up somewhere else.
fn place(path: &str, what: What) -> Option<String> {
    let (folder, library, part) = match what {
        What::Symbols => ("symbols", ".kicad_symdir", ".kicad_sym"),
        What::Footprints => ("footprints", ".pretty", ".kicad_mod"),
    };
    let names: Vec<&str> = path.split('/').skip(1).collect();
    if names.iter().any(|n| n.is_empty() || n.starts_with('.') || n.contains(['\\', ':', '\0'])) {
        return None;
    }
    match names[..] {
        [table] if table == what.table().0 => Some(format!("template/{table}")),
        // The licence, who made them, and the models that some symbols simulate with.
        [name] if ["LICENSE.md", "README.md"].contains(&name) || name.ends_with(".sp") => Some(format!("{folder}/{name}")),
        [within, name] if within.ends_with(library) && (name.ends_with(part) || name.ends_with(".md")) => Some(format!("{folder}/{within}/{name}")),
        _ => None,
    }
}

/// Counts what goes through it, and ends it when it is told to.
struct Counted<'a, R> {
    from: R,
    count: &'a mut dyn FnMut(u64) -> bool,
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let n = self.from.read(into)?;
        if (self.count)(n as u64) { Ok(n) } else { Err(std::io::Error::other("stopped")) }
    }
}

/// Writes the files of an archive into a folder. Gives how many, and a digest of all.
fn unpack(archive: impl Read, what: What, to: &Path) -> std::io::Result<(usize, String)> {
    let mut all = BTreeMap::new();
    let mut tar = tar::Archive::new(GzDecoder::new(archive));
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let Some(name) = place(&path, what).filter(|_| entry.header().entry_type().is_file()) else { continue };
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        let file = to.join(&name);
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(file, &bytes)?;
        all.insert(name, Sha256::digest(&bytes));
    }
    let mut digest = Sha256::new();
    for (name, one) in &all {
        digest.update(name);
        digest.update([0]);
        digest.update(one);
    }
    Ok((all.len(), digest.finalize().iter().map(|b| format!("{b:02x}")).collect()))
}

fn open(set: &Set) -> Result<impl Read + use<>, String> {
    let url = format!("{FROM}/{0}/-/archive/{VERSION}/{0}-{VERSION}.tar.gz", set.repo);
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // The same one as for updates. It only fails if there is one by now.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let failed = |e: reqwest::Error| {
        let why = if e.is_timeout() { "it didn't answer in time".into() } else { e.without_url().to_string() };
        format!("Can't get KiCad's libraries from gitlab.com: {why}. Is this computer online?")
    };
    let client = reqwest::blocking::Client::builder().user_agent("BoardView").https_only(true).timeout(Duration::from_secs(30)).build().map_err(failed)?;
    client.get(url).send().and_then(reqwest::blocking::Response::error_for_status).map_err(failed)
}

/// Where they go at first, until all of them are there.
fn unfinished(store: &Path) -> PathBuf {
    store.join("kicad.new")
}

/// Puts a folder with everything in the place of the one that was there.
fn put(new: &Path, own: &Path) -> std::io::Result<()> {
    let old = own.with_extension("old");
    let _ = std::fs::remove_dir_all(&old);
    if own.exists() {
        std::fs::rename(own, &old)?;
    }
    std::fs::rename(new, own)?;
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// What came before the app was closed in the middle of it.
pub fn clean(store: &Path) {
    let new = unfinished(store);
    let old = std::fs::metadata(&new).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d > Duration::from_secs(3600)));
    if old {
        let _ = std::fs::remove_dir_all(new);
    }
}

/// False if it was stopped. `part` is told how far it is, from 0 to 1.
fn fetch(store: &Path, stop: &AtomicBool, mut part: impl FnMut(f64)) -> Result<bool, String> {
    let new = unfinished(store);
    let _ = std::fs::remove_dir_all(&new);
    let all: u64 = SETS.iter().map(|s| s.download).sum();
    let mut before = 0;
    let mut get = || {
        for set in &SETS {
            let mut now = 0;
            let mut count = |n: u64| {
                now += n;
                part((before + now.min(set.download)) as f64 / all as f64);
                !stop.load(Ordering::Acquire)
            };
            let (files, digest) = unpack(Counted { from: open(set)?, count: &mut count }, set.what, &new).map_err(|e| {
                if e.kind() == std::io::ErrorKind::StorageFull {
                    format!("There isn't enough room on the disk: it takes {} MB.", ON_DISK / 1_000_000)
                } else {
                    format!("Can't get KiCad's libraries: {e}")
                }
            })?;
            if (files, digest.as_str()) != (set.files, set.digest) {
                eprintln!("[boardview] error: {} has {files} files with the digest {digest}", set.repo);
                return Err(format!("What came from gitlab.com isn't version {VERSION} of KiCad's libraries, so BoardView doesn't use it. Try it again later."));
            }
            before += set.download;
        }
        std::fs::write(new.join("version"), VERSION).and_then(|()| put(&new, &store.join("kicad"))).map_err(|e| format!("Can't put KiCad's libraries in {}: {e}", store.display()))
    };
    let done = get();
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&new);
    }
    if stop.load(Ordering::Acquire) && done.is_err() {
        return Ok(false);
    }
    done.map(|()| true)
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    settings::store(app).ok_or_else(|| "BoardView has no folder to keep them in.".into())
}

/// Whether there are any of KiCad's libraries, and what it takes to get them.
#[tauri::command(async)]
pub fn kicads(app: AppHandle) -> Result<Kicads, String> {
    let own = folder(&app)?.join("kicad");
    let share = places::Places::find(Some(own.clone())).share;
    Ok(Kicads {
        there: share.is_some(),
        fetched: share.filter(|s| *s == own).and_then(|s| std::fs::read_to_string(s.join("version")).ok()),
        version: VERSION,
        from: FROM,
        download: SETS.iter().map(|s| s.download).sum(),
        on_disk: ON_DISK,
        symbols: SETS[0].parts,
        footprints: SETS[1].parts,
        folder: own,
    })
}

/// Gets them, and says how far it is with the event `fetching`. False if it was stopped.
#[tauri::command]
pub async fn fetch_kicads(app: AppHandle) -> Result<bool, String> {
    let store = folder(&app)?;
    let done = tauri::async_runtime::spawn_blocking(move || {
        let fetching = app.state::<Fetching>();
        if fetching.busy.swap(true, Ordering::AcqRel) {
            return Err("It is getting them already.".to_string());
        }
        fetching.stop.store(false, Ordering::Release);
        let (from, mut said) = (std::time::Instant::now(), -1);
        let done = fetch(&store, &fetching.stop, |part| {
            let now = (part * 100.0) as i32;
            if now != said {
                said = now;
                let _ = app.emit("fetching", now);
            }
        });
        fetching.busy.store(false, Ordering::Release);
        eprintln!(
            "[boardview] KiCad's libraries: {} after {:.1} s",
            done.as_ref().map_or_else(String::as_str, |d| if *d { "here" } else { "stopped" }),
            from.elapsed().as_secs_f64()
        );
        done
    });
    done.await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn stop_fetching(fetching: State<Fetching>) {
    fetching.stop.store(true, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, text) in files {
            let mut header = tar::Header::new_ustar();
            header.set_size(text.len() as u64);
            header.set_mode(0o644);
            // `append_data` refuses some of the names.
            header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
            header.set_cksum();
            tar.append(&header, text.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            let name = entry.file_name().unwrap().to_string_lossy().into_owned();
            if entry.is_dir() { all.extend(files(&entry).iter().map(|f| format!("{name}/{f}"))) } else { all.push(name) }
        }
        all.sort();
        all
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boardview-fetch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_libraries_are_unpacked_with_their_licence_and_only_into_the_folder() {
        let dir = temp("unpack");
        let text = archive(&[
            ("s-1/LICENSE.md", "free"),
            ("s-1/CMakeLists.txt", "no"),
            ("s-1/sym-lib-table", "table"),
            ("s-1/Device.kicad_symdir/R.kicad_sym", "r"),
            ("s-1/Device.kicad_symdir/../../../out.kicad_sym", "no"),
            ("s-1/../Device.kicad_symdir/out.kicad_sym", "no"),
            ("s-1/..\\x.kicad_symdir/out.kicad_sym", "no"),
            ("s-1/Device.kicad_symdir/.hidden.kicad_sym", "no"),
            ("s-1/R.pretty/R.kicad_mod", "no"),
        ]);
        let to = dir.join("to");
        let (count, digest) = unpack(&text[..], What::Symbols, &to).unwrap();
        assert_eq!(files(&dir), ["to/symbols/Device.kicad_symdir/R.kicad_sym", "to/symbols/LICENSE.md", "to/template/sym-lib-table"]);
        assert_eq!(count, 3);
        // The same files in another order, and compressed in another way, are the same.
        let other = archive(&[("x/sym-lib-table", "table"), ("x/Device.kicad_symdir/R.kicad_sym", "r"), ("x/LICENSE.md", "free")]);
        assert_eq!(unpack(&other[..], What::Symbols, &dir.join("other")).unwrap(), (3, digest.clone()));
        // And with a letter changed they aren't.
        let changed = archive(&[("x/sym-lib-table", "table"), ("x/Device.kicad_symdir/R.kicad_sym", "s"), ("x/LICENSE.md", "free")]);
        assert_ne!(unpack(&changed[..], What::Symbols, &dir.join("changed")).unwrap().1, digest);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn it_ends_when_it_is_told_to_and_when_half_of_it_is_missing() {
        let dir = temp("stop");
        let text = archive(&[("s-1/Device.kicad_symdir/R.kicad_sym", "r")]);
        let mut seen = 0;
        let mut count = |n| {
            seen += n;
            false
        };
        assert!(unpack(Counted { from: &text[..], count: &mut count }, What::Symbols, &dir).is_err());
        assert!(seen > 0);
        assert!(unpack(&text[..text.len() / 2], What::Symbols, &dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn new_ones_take_the_place_of_those_that_were_there() {
        let dir = temp("put");
        let own = dir.join("kicad");
        for version in ["1", "2"] {
            let new = unfinished(&dir);
            std::fs::create_dir_all(&new).unwrap();
            std::fs::write(new.join("version"), version).unwrap();
            std::fs::write(new.join(version), "").unwrap();
            put(&new, &own).unwrap();
        }
        assert_eq!(files(&dir), ["kicad/2", "kicad/version"]);
        assert_eq!(std::fs::read_to_string(own.join("version")).unwrap(), "2");
        // What is being fetched now stays.
        std::fs::create_dir_all(unfinished(&dir)).unwrap();
        clean(&dir);
        assert!(unfinished(&dir).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// `cargo test -- --ignored`: it goes over the network.
    #[test]
    #[ignore]
    fn kicads_libraries_are_still_what_they_were() {
        let dir = temp("real");
        let from = std::time::Instant::now();
        assert_eq!(fetch(&dir, &AtomicBool::new(false), |_| {}), Ok(true));
        eprintln!("{:.1} s", from.elapsed().as_secs_f64());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
