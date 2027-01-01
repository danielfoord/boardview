//! Writes the changed files of a project so that no version is lost: neither the one on the disk nor the one here.
//!
//! All new files are written beside the old ones first. Only when that has worked, nobody else has changed the old
//! ones, and there is a copy of each of them in the app's own folder, do the new ones take their places.

use kicad::File;
use sha2::{Digest as _, Sha256};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Tells versions of a file apart. None if there is no file.
pub type Digest = Option<[u8; 32]>;

pub fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn on_disk(path: &Path) -> io::Result<Digest> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(digest(&bytes))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// A file with changes.
pub struct Changed {
    pub path: PathBuf,
    pub file: File,
    /// The version that the changes were made to. Only that one is written over.
    pub expected: Digest,
}

/// A file that was written, or removed. `digest` is what is on the disk now.
#[derive(Debug, PartialEq)]
pub struct Written {
    pub path: PathBuf,
    pub digest: Digest,
}

#[derive(Debug, PartialEq)]
pub enum Stopped {
    /// These are no longer as they were read, and this is what is there now. Nothing was written.
    Changed(Vec<(PathBuf, Digest)>),
    /// The text is for the user.
    Failed(String),
}

fn failed(path: &Path, e: &io::Error) -> Stopped {
    Stopped::Failed(format!("{} can't be saved: {e}. Your changes are still here.", path.display()))
}

/// A new file beside the one whose place it will take. It goes again if it isn't used.
struct New {
    /// Without links: those stay, and the file that they lead to is written.
    real: PathBuf,
    new: PathBuf,
    digest: [u8; 32],
}

impl Drop for New {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.new);
    }
}

impl New {
    fn write(changed: &Changed) -> io::Result<Self> {
        let there = changed.path.exists();
        // The first file of a library can be in a folder of its own.
        if let Some(folder) = changed.path.parent().filter(|_| !there) {
            fs::create_dir_all(folder)?;
        }
        let real = if there { fs::canonicalize(&changed.path)? } else { changed.path.clone() };
        let new = real.with_file_name(format!(".{}.boardview", real.file_name().unwrap_or_default().to_string_lossy()));
        // One is left behind if the app was ended while it wrote.
        let _ = fs::remove_file(&new);
        let mut it = New { real, new, digest: [0; 32] };
        if there {
            // A file that may not be written to could still be replaced.
            fs::OpenOptions::new().write(true).open(&it.real)?;
            // Takes the permissions along, and what else the system keeps about a file.
            fs::copy(&it.real, &it.new)?;
        }
        let mut out = io::BufWriter::new(fs::OpenOptions::new().write(true).create(true).truncate(true).open(&it.new)?);
        let mut sum = Sha256::new();
        for part in changed.file.parts() {
            out.write_all(part.as_bytes())?;
            sum.update(part);
        }
        out.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
        it.digest = sum.finalize().into();
        Ok(it)
    }

    fn take_place(self) -> io::Result<[u8; 32]> {
        fs::rename(&self.new, &self.real)?;
        // So that the new name is on the disk too. Windows can't do that for a folder.
        #[cfg(unix)]
        if let Some(dir) = self.real.parent() {
            let _ = fs::File::open(dir).and_then(|d| d.sync_all());
        }
        Ok(self.digest)
    }
}

/// Whether the file is to go: one that has nothing in it, such as a library or a sheet that the user doesn't want any
/// more. A board and the settings never go.
fn gone(f: &Changed) -> bool {
    f.file.kind().can_begin() && f.file.pieces().is_empty()
}

/// For new libraries of footprints, which are folders.
pub fn make_folders(all: &[PathBuf]) -> Result<(), String> {
    all.iter().try_for_each(|d| fs::create_dir_all(d).map_err(|e| format!("The folder {} can't be made: {e}. Nothing was saved.", d.display())))
}

/// Saves the files of `project`. The first value has those that were written, also if it stopped after some of them.
/// `before` is called just before each takes its place, with the new file.
pub fn save(project: &Path, files: &[Changed], backups: &Path, now: SystemTime, mut before: impl FnMut(&Path, &Path)) -> (Vec<Written>, Result<(), Stopped>) {
    let mut done = Vec::new();
    let result = (|| {
        let news = files.iter().map(|f| (!gone(f)).then(|| New::write(f)).transpose().map_err(|e| failed(&f.path, &e))).collect::<Result<Vec<_>, _>>()?;
        // As late as possible, for others can save too.
        let found = files.iter().map(|f| Ok((f, on_disk(&f.path).map_err(|e| failed(&f.path, &e))?))).collect::<Result<Vec<_>, Stopped>>()?;
        let other: Vec<_> = found.into_iter().filter(|(f, now)| f.expected != *now).map(|(f, now)| (f.path.clone(), now)).collect();
        if !other.is_empty() {
            return Err(Stopped::Changed(other));
        }
        let old = files.iter().filter(|f| f.expected.is_some()).map(|f| f.path.as_path());
        keep(project, old, backups, now)
            .map_err(|e| Stopped::Failed(format!("Nothing was saved, as the version before can't be kept in {}: {e}. Your changes are still here.", backups.display())))?;
        for (f, new) in files.iter().zip(news) {
            let digest = match new {
                Some(new) => {
                    before(&f.path, &new.new);
                    Some(new.take_place())
                }
                // There is a copy of it by now.
                None => f.expected.and_then(|_| fs::remove_file(&f.path).err()).map(Err),
            };
            done.push(Written { path: f.path.clone(), digest: digest.transpose().map_err(|e| failed(&f.path, &e))? });
        }
        Ok(())
    })();
    (done, result)
}

/// A name for what is kept of a project, which no other has: `lamp-1a2b3c4d`.
pub fn name_of(project: &Path) -> String {
    let id: String = digest(project.as_os_str().as_encoded_bytes())[..4].iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{id}", project.file_stem().unwrap_or_default().to_string_lossy())
}

/// How many versions of a project are kept, how many however old they are, and for how long the others.
const MOST: usize = 50;
const LEAST: usize = 5;
const DAYS: u64 = 30;

/// Copies files into a new folder for this moment: `backups/lamp-1a2b3c4d/2026-12-31 23.05.59.123Z/`.
fn keep<'a>(project: &Path, files: impl Iterator<Item = &'a Path>, backups: &Path, now: SystemTime) -> io::Result<()> {
    put(project, files.map(|path| (path, path)), backups, now, |path, to| fs::copy(path, to).map(drop))
}

/// The same with what the files would be.
pub fn keep_texts<'a>(project: &Path, files: impl Iterator<Item = (&'a Path, &'a str)>, backups: &Path, now: SystemTime) -> io::Result<()> {
    put(project, files, backups, now, |text, to| fs::write(to, text))
}

fn put<'a, T>(project: &Path, files: impl Iterator<Item = (&'a Path, T)>, backups: &Path, now: SystemTime, write: impl Fn(T, &Path) -> io::Result<()>) -> io::Result<()> {
    let of = backups.join(name_of(project));
    let (dir, home) = (of.join(moment(now)), project.parent().unwrap_or(Path::new("")));
    for (path, from) in files {
        let within = path.strip_prefix(home).ok().or(path.file_name().map(Path::new)).unwrap_or(path);
        let mut to = dir.join(within);
        // Two sheets from outside the project's folder can have the same name.
        while to.exists() {
            to.set_file_name(format!("_{}", to.file_name().unwrap_or_default().to_string_lossy()));
        }
        fs::create_dir_all(to.parent().unwrap_or(&dir))?;
        write(from, &to)?;
        // Windows only does this for a file that is open for writing.
        fs::OpenOptions::new().read(true).write(cfg!(windows)).open(&to)?.sync_all()?;
    }
    clean(&of, now);
    Ok(())
}

/// Old versions go. Only folders that `keep` has made are touched.
fn clean(of: &Path, now: SystemTime) {
    let long_ago = moment(now.checked_sub(Duration::from_secs(DAYS * 86400)).unwrap_or(SystemTime::UNIX_EPOCH));
    let made = |name: &String| name.len() == long_ago.len() && name.ends_with('Z') && name.bytes().filter(u8::is_ascii_digit).count() == 17;
    let mut names: Vec<_> = fs::read_dir(of).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(made).collect();
    names.sort_by(|a, b| b.cmp(a));
    for (n, name) in names.iter().enumerate() {
        if n >= MOST || (n >= LEAST && *name < long_ago) {
            let _ = fs::remove_dir_all(of.join(name));
        }
    }
}

/// Such as `2026-12-31 23.05.59.123Z`, which sorts by time. It is in UTC.
fn moment(at: SystemTime) -> String {
    let past = at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let (mut days, secs) = (past.as_secs() / 86400, past.as_secs() % 86400);
    let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let mut year = 1970;
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let mut month = 1;
    for long in [31, 28 + u64::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < long {
            break;
        }
        days -= long;
        month += 1;
    }
    format!("{year}-{month:02}-{:02} {:02}.{:02}.{:02}.{:03}Z", days + 1, secs / 3600, secs / 60 % 60, secs % 60, past.subsec_millis())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kicad::Kind;
    use std::process::{Command, Stdio};

    fn text(value: &str) -> String {
        format!("(kicad_pcb (version 20260206)\n\t(title \"{value}\")\n)\n")
    }

    /// A folder with a project and its board, and the folder for the versions before.
    fn lamp(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("boardview-save-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("lamp")).unwrap();
        fs::write(dir.join("lamp/lamp.kicad_pcb"), text("one")).unwrap();
        (dir.join("lamp/lamp.kicad_pro"), dir.join("lamp/lamp.kicad_pcb"), dir.join("backups"))
    }

    fn changed(path: &Path, was: &str, now: &str) -> Changed {
        Changed { path: path.into(), file: File::read(Kind::Board, now.into()).unwrap(), expected: Some(digest(was.as_bytes())) }
    }

    fn run(project: &Path, files: &[Changed], backups: &Path) -> (Vec<Written>, Result<(), Stopped>) {
        save(project, files, backups, SystemTime::now(), |_, _| ())
    }

    fn all(dir: &Path) -> Vec<PathBuf> {
        let mut found: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().flat_map(|e| if e.path().is_dir() { all(&e.path()) } else { vec![e.path()] }).collect();
        found.sort();
        found
    }

    /// The texts of the versions that were kept.
    fn kept(backups: &Path) -> Vec<String> {
        all(backups).iter().map(|f| fs::read_to_string(f).unwrap()).collect()
    }

    fn end(project: &Path) {
        fs::remove_dir_all(project.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_is_replaced_and_the_version_before_is_kept() {
        let (project, board, backups) = lamp("replace");
        let mut told = Vec::new();
        let files = [changed(&board, &text("one"), &text("two"))];
        let (written, result) = save(&project, &files, &backups, SystemTime::now(), |path, new| told.push((path.to_path_buf(), fs::read_to_string(new).unwrap())));
        assert_eq!(result, Ok(()));
        assert_eq!(written, [Written { path: board.clone(), digest: Some(digest(text("two").as_bytes())) }]);
        assert_eq!(told, [(board.clone(), text("two"))]);
        assert_eq!(fs::read_to_string(&board).unwrap(), text("two"));
        assert_eq!(kept(&backups), [text("one")]);
        assert_eq!(all(project.parent().unwrap()), [board], "nothing else is left in the project");
        end(&project);
    }

    #[test]
    fn a_file_that_changed_meanwhile_stops_it_before_any_is_written() {
        let (project, board, backups) = lamp("meanwhile");
        let sheet = board.with_file_name("second.kicad_pcb");
        fs::write(&sheet, text("theirs")).unwrap();
        let files = || [changed(&board, &text("one"), &text("two")), changed(&sheet, &text("one"), &text("two"))];
        let (written, result) = run(&project, &files(), &backups);
        assert_eq!((written, result), (vec![], Err(Stopped::Changed(vec![(sheet.clone(), Some(digest(text("theirs").as_bytes())))]))));
        assert_eq!([&board, &sheet].map(|f| fs::read_to_string(f).unwrap()), [text("one"), text("theirs")]);
        // It is gone, which the user hasn't seen either.
        fs::remove_file(&sheet).unwrap();
        assert_eq!(run(&project, &files(), &backups).1, Err(Stopped::Changed(vec![(sheet.clone(), None)])));
        assert_eq!(all(project.parent().unwrap()), std::slice::from_ref(&board));
        // The user has seen it and wants it back.
        let back = Changed { expected: None, ..changed(&sheet, "", &text("two")) };
        assert_eq!(run(&project, &[back], &backups).1, Ok(()));
        assert_eq!(fs::read_to_string(&sheet).unwrap(), text("two"));
        end(&project);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_or_a_file_that_is_only_for_reading_stays_as_it_is() {
        use std::os::unix::fs::PermissionsExt;
        let (project, board, backups) = lamp("reading");
        let home = project.parent().unwrap();
        let mode = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        for (path, reading, writing) in [(home, 0o555, 0o755), (&board, 0o444, 0o644)] {
            mode(path, reading);
            // Nothing is only for reading for root.
            let root = fs::OpenOptions::new().write(true).create(true).truncate(false).open(if path == home { home.join("x") } else { board.clone() }).is_ok();
            let (written, result) = run(&project, &[changed(&board, &text("one"), &text("two"))], &backups);
            mode(path, writing);
            if root {
                return end(&project);
            }
            let Err(Stopped::Failed(why)) = result else { panic!("{written:?} {result:?}") };
            assert!(why.contains("Permission denied") && why.contains("Your changes are still here"), "{why}");
            assert_eq!((written, fs::read_to_string(&board).unwrap()), (vec![], text("one")));
            assert_eq!(all(home), std::slice::from_ref(&board));
        }
        end(&project);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_is_only_for_reading_stays_as_it_is() {
        let (project, board, backups) = lamp("reading");
        let writing = fs::metadata(&board).unwrap().permissions();
        let mut reading = writing.clone();
        reading.set_readonly(true);
        fs::set_permissions(&board, reading).unwrap();
        let (written, result) = run(&project, &[changed(&board, &text("one"), &text("two"))], &backups);
        fs::set_permissions(&board, writing).unwrap();
        assert!(matches!(&result, Err(Stopped::Failed(why)) if why.contains("Your changes are still here")), "{result:?}");
        assert_eq!((written, fs::read_to_string(&board).unwrap()), (vec![], text("one")));
        assert_eq!(all(project.parent().unwrap()), [board]);
        end(&project);
    }

    #[test]
    fn without_a_place_for_the_version_before_nothing_is_saved() {
        let (project, board, backups) = lamp("place");
        fs::write(&backups, "a file, not a folder").unwrap();
        let (written, result) = run(&project, &[changed(&board, &text("one"), &text("two"))], &backups);
        assert!(matches!(result, Err(Stopped::Failed(why)) if why.starts_with("Nothing was saved")));
        assert_eq!((written, fs::read_to_string(&board).unwrap()), (vec![], text("one")));
        end(&project);
    }

    #[cfg(unix)]
    #[test]
    fn links_and_permissions_stay() {
        use std::os::unix::fs::PermissionsExt;
        let (project, board, backups) = lamp("links");
        let real = project.parent().unwrap().parent().unwrap().join("shared.kicad_pcb");
        fs::rename(&board, &real).unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&real, &board).unwrap();
        assert_eq!(run(&project, &[changed(&board, &text("one"), &text("two"))], &backups).1, Ok(()));
        assert_eq!(fs::read_link(&board).unwrap(), real);
        assert_eq!((fs::read_to_string(&real).unwrap(), fs::metadata(&real).unwrap().permissions().mode() & 0o777), (text("two"), 0o640));
        end(&project);
    }

    /// Runs `saves_again_and_again` in a process of its own. `command` starts these tests.
    fn start(mut command: Command, board: &Path, backups: &Path) -> std::process::Child {
        command.args(["--exact", "save::tests::saves_again_and_again", "--ignored", "--nocapture"]);
        command.env("SAVE_BOARD", board).env("SAVE_BACKUPS", backups).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap()
    }

    /// Large enough that writing it takes a while.
    fn large(n: usize) -> String {
        text(&format!("{n} {}", "x".repeat(4_000_000)))
    }

    #[test]
    #[ignore = "the other tests run it"]
    fn saves_again_and_again() {
        let [Some(board), Some(backups)] = ["SAVE_BOARD", "SAVE_BACKUPS"].map(|v| std::env::var_os(v).map(PathBuf::from)) else { return };
        let mut was = fs::read_to_string(&board).unwrap();
        for n in 1.. {
            let now = large(n);
            let (_, result) = run(&board.with_extension("kicad_pro"), &[changed(&board, &was, &now)], &backups);
            println!("saved {n}: {result:?}");
            if result.is_err() {
                return;
            }
            was = now;
        }
    }

    /// The system stops the process at a size, which is the same to it as a disk that is full: some of the text is written, and then no more.
    #[cfg(unix)]
    #[test]
    fn a_disk_that_fills_up_while_writing_leaves_the_old_file() {
        let (project, board, backups) = lamp("full");
        let mut shell = Command::new("sh");
        shell.args(["-c", "trap '' XFSZ; ulimit -f 2000; exec \"$0\" \"$@\""]).arg(std::env::current_exe().unwrap());
        let out = start(shell, &board, &backups).wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(said.contains("saved 1: Err(Failed(") && said.contains("File too large"), "{said}");
        assert_eq!(fs::read_to_string(&board).unwrap(), text("one"));
        assert_eq!(all(project.parent().unwrap()), [board]);
        end(&project);
    }

    #[test]
    fn whenever_the_app_is_ended_one_whole_version_is_there() {
        let (project, board, backups) = lamp("ended");
        let (mut last, mut left) = (0, 0);
        for round in 0.. {
            // It has to be ended while it wrote too, and not only before or after.
            if round >= 25 && last > 0 && left > 0 {
                break;
            }
            assert!(round < 200, "{last} saved, {left} ended in the middle");
            let mut child = start(Command::new(std::env::current_exe().unwrap()), &board, &backups);
            std::thread::sleep(Duration::from_millis(30 + round % 100 * 7));
            child.kill().unwrap();
            child.wait().unwrap();
            let there = fs::read_to_string(&board).unwrap();
            if there != text("one") {
                let n = there.split(['"', ' ']).find_map(|word| word.parse().ok().filter(|n| *n != 20260206)).unwrap_or(0);
                assert!(there == large(n), "round {round}: {} bytes that nobody wrote", there.len());
                last = last.max(n);
            }
            left += all(project.parent().unwrap()).len() - 1;
            fs::write(&board, text("one")).unwrap();
            let _ = fs::remove_dir_all(&backups);
        }
        // What was left behind is no trouble for the next time.
        assert_eq!(run(&project, &[changed(&board, &text("one"), &text("two"))], &backups).1, Ok(()));
        assert_eq!(all(project.parent().unwrap()), [board]);
        end(&project);
    }

    #[test]
    fn moments_are_dates_that_sort() {
        let at = |secs, millis| moment(SystemTime::UNIX_EPOCH + Duration::from_secs(secs) + Duration::from_millis(millis));
        assert_eq!(at(0, 0), "1970-01-01 00.00.00.000Z");
        assert_eq!(at(951_782_400, 7), "2000-02-29 00.00.00.007Z");
        assert_eq!(at(1_798_758_359, 123), "2026-12-31 23.05.59.123Z");
        assert_eq!(at(4_107_542_400, 0), "2100-03-01 00.00.00.000Z");
    }

    #[test]
    fn old_versions_go_but_never_the_last_few() {
        let (project, board, backups) = lamp("old");
        let start = SystemTime::now();
        let save = |days: u64, n: u64| keep(&project, [board.as_path()].into_iter(), &backups, start + Duration::from_secs(days * 86400 + n)).unwrap();
        for n in 0..3 {
            save(0, n);
        }
        save(100, 0);
        save(101, 0);
        assert_eq!(kept(&backups).len(), 5);
        save(102, 0);
        // The oldest is past its time, and there are five without it.
        assert_eq!(kept(&backups).len(), 5);
        let of = fs::read_dir(&backups).unwrap().flatten().next().unwrap().path();
        fs::create_dir(of.join("mine")).unwrap();
        for n in 0..60 {
            save(103, n);
        }
        assert_eq!(kept(&backups).len(), MOST);
        assert!(of.join("mine").exists(), "only what BoardView has made goes");
        end(&project);
    }

    #[test]
    fn sheets_of_the_same_name_from_elsewhere_are_all_kept() {
        let (project, board, backups) = lamp("names");
        let other = |n: &str| {
            let dir = project.parent().unwrap().parent().unwrap().join(n);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("lamp.kicad_pcb"), text(n)).unwrap();
            dir.join("lamp.kicad_pcb")
        };
        let (a, b) = (other("a"), other("b"));
        keep(&project, [&board, &a, &b].into_iter().map(PathBuf::as_path), &backups, SystemTime::now()).unwrap();
        let mut found = kept(&backups);
        found.sort();
        assert_eq!(found, [text("a"), text("b"), text("one")]);
        end(&project);
    }

    #[test]
    fn nothing_else_in_the_app_writes_files() {
        // The app's own settings, KiCad's locks, what is kept in case of a crash or for the next start, and KiCad's libraries
        // in BoardView's folder.
        let may = ["save.rs", "settings.rs", "fills.rs", "lock.rs", "unsaved.rs", "theme.rs", "updates.rs", "index.rs", "fetch.rs"];
        let writes = ["fs::write", "fs::rename", "fs::copy", "fs::remove", "File::create", "OpenOptions"];
        // That makes new projects, and only files that aren't there yet.
        let may = [&may[..], &["create.rs"]].concat();
        let create = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/create.rs")).unwrap();
        let create = create.split("#[cfg(test)]").next().unwrap();
        assert_eq!((create.matches("OpenOptions").count(), create.matches("create_new(true)").count()), (1, 1));
        assert!(!["fs::write", "fs::rename", "fs::copy", "File::create("].iter().any(|w| create.contains(w)));
        let files: Vec<_> = fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap().map(|e| e.unwrap()).collect();
        assert!(files.len() > 10);
        for file in files.iter().filter(|f| !may.iter().any(|m| f.file_name() == *m)) {
            let text = fs::read_to_string(file.path()).unwrap();
            let app = text.split("#[cfg(test)]").next().unwrap();
            assert!(!writes.iter().any(|w| app.contains(w)), "{} writes", file.path().display());
        }
    }
}
