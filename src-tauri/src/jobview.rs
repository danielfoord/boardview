//! Which part a component is in JobView, another app: <https://github.com/danielfoord/jobview>. It keeps the parts and
//! works orders of a build in a folder beside the design. That is only read here, by JobView's own library.

use jobview_project::{Folder, ModelView, State, Status, near};
use serde::Serialize;
use std::fs::canonicalize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

const INTERVAL: Duration = Duration::from_secs(1);

/// Of the project's files, and of the board.
type Stamp = (i64, Option<SystemTime>);

fn stamp(folder: &Path, board: &Path) -> Stamp {
    (Folder(folder.into()).stamp(), std::fs::metadata(board).and_then(|m| m.modified()).ok())
}

/// The project that was read last.
#[derive(Default)]
pub struct Projects(Mutex<Option<Known>>);

struct Known {
    folder: PathBuf,
    /// The board that is open. What JobView knows of its components is as it was read.
    board: PathBuf,
    /// Other once the files of either have changed.
    stamp: Stamp,
    state: Result<Arc<State>, String>,
}

impl Projects {
    fn read(&self, folder: PathBuf, board: &Path) -> Result<Arc<State>, String> {
        let stamp = stamp(&folder, board);
        let mut known = self.0.lock().unwrap();
        if let Some(k) = known.as_ref().filter(|k| k.folder == folder && k.board == board && k.stamp == stamp) {
            return k.state.clone();
        }
        let state = jobview_project::read(&folder).map(Arc::new);
        *known = Some(Known { folder, board: board.into(), stamp, state: state.clone() });
        state
    }

    /// The stamp of the files now, if it isn't the one of what was read.
    fn changed(&self) -> Option<Stamp> {
        // Not locked while looking: a network drive can take long to answer.
        let (folder, board, was) = self.0.lock().unwrap().as_ref().map(|k| (k.folder.clone(), k.board.clone(), k.stamp))?;
        Some(stamp(&folder, &board)).filter(|now| *now != was)
    }
}

/// Emits `jobview-changed` when the project that was read last has changed.
pub fn run(app: AppHandle) {
    std::thread::spawn(move || {
        let (mut last, mut told) = (None, None);
        loop {
            std::thread::sleep(INTERVAL);
            let now = app.state::<Projects>().changed();
            // The same twice, so that files that are still being written are left alone.
            if now.is_some() && now == last && now != told {
                let _ = app.emit("jobview-changed", ());
                told = now;
            }
            last = now;
        }
    });
}

/// A component as the page shows it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Component {
    project: PathBuf,
    /// One if all is well, none if JobView doesn't know it.
    parts: Vec<Part>,
    /// The works order that solders the board, and how far that is.
    order: Option<(String, &'static str)>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Part {
    key: String,
    name: String,
    /// Such as "here". None if nothing takes it.
    state: Option<String>,
    /// In pounds, of a pack. None if it isn't known.
    price: Option<f64>,
    pack: f64,
}

/// None if no part of the project is this board, or if nothing is soldered there, such as at a hole.
fn component(state: &State, project: PathBuf, board: &Path, reference: &str) -> Option<Component> {
    let board = canonicalize(board).ok()?;
    let is_it = |m: &ModelView| [&m.board, &m.path].into_iter().flatten().any(|f| canonicalize(f).is_ok_and(|f| f == board));
    let made = state.parts.iter().find(|p| p.on_board.is_some() && !p.part.retired && p.models.iter().any(is_it))?;
    let on = made.on_board.as_ref()?.iter().find(|c| c.references.iter().any(|r| r == reference))?;
    let parts = on.parts.iter().filter_map(|k| state.parts.iter().find(|p| p.part.key == *k));
    let parts = parts.map(|p| Part { key: p.part.key.clone(), name: p.part.name.clone(), state: state.progress(p).map(|s| s.to_string()), price: p.price, pack: p.part.pack });
    // The one to work on, or else the last.
    let makers: Vec<_> = state.makers(&made.part.key).collect();
    let order = makers.iter().find(|o| o.status != Status::Done).or(makers.last()).map(|o| {
        let is = match o.status {
            Status::Waiting => "waiting",
            Status::Ready => "ready",
            Status::Started => "started",
            Status::Done => "done",
        };
        (o.title(), is)
    });
    Some(Component { project, parts: parts.collect(), order })
}

/// None if the board belongs to no project. The error is that the project can't be read.
#[tauri::command(async)]
pub fn jobview_component(app: AppHandle, board: PathBuf, reference: String) -> Result<Option<Component>, String> {
    let Some(project) = near(&board) else { return Ok(None) };
    let state = app.state::<Projects>().read(project.clone(), &board)?;
    Ok(component(&state, project, &board, &reference))
}

/// `jobview://open?project=/path/workshop&part=mouse`
#[cfg(any(test, target_os = "macos"))]
fn link(project: &Path, part: &str) -> String {
    let mut url = tauri::Url::parse("jobview://open").expect("a fixed link");
    url.query_pairs_mut().append_pair("project", &project.to_string_lossy()).append_pair("part", part);
    // A space is written as "+", which not everything reads as one. A plus itself is "%2B".
    url.as_str().replace('+', "%20")
}

#[cfg(target_os = "macos")]
fn show(project: &Path, part: &str) -> bool {
    std::process::Command::new("open").arg(link(project, part)).output().is_ok_and(|o| o.status.success())
}

/// Apps get links only on macOS, and the page has no button elsewhere.
#[cfg(not(target_os = "macos"))]
fn show(_: &Path, _: &str) -> bool {
    false
}

/// Shows a part in JobView.
#[tauri::command(async)]
pub fn show_in_jobview(project: PathBuf, part: String) -> Result<(), String> {
    let missing = "Can't open JobView. Is version 0.7 or later installed? It is at github.com/danielfoord/jobview.";
    show(&project, &part).then_some(()).ok_or(missing.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lamp's board with a chip, two equal resistors, something unknown and a hole.
    struct Lamp(PathBuf);

    const BOARD: &str = r#"(kicad_pcb
        (footprint "lib:QFN" (property "Reference" "U1") (property "Value" "MCU") (property "MPN" "RP2040"))
        (footprint "lib:R" (property "Reference" "R1") (property "Value" "10k"))
        (footprint "lib:R" (property "Reference" "R2") (property "Value" "10k"))
        (footprint "lib:X" (property "Reference" "X1") (property "Value" "?"))
        (footprint "lib:Hole" (property "Reference" "H1") (attr exclude_from_bom)))"#;

    impl Lamp {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("boardview-jobview-{name}-{}", std::process::id()));
            for folder in [".git", "work/orders", "fab"] {
                std::fs::create_dir_all(root.join(folder)).unwrap();
            }
            let lamp = Self(root);
            lamp.write("work/jobview.toml", "format = 3\nname = \"Lamp\"\nroot = \"board\"\nstages = [\"Build\"]\nlast_order = 1\n");
            lamp.write(
                "work/parts.toml",
                r#"
                parts = [
                    { key = "board", name = "Lamp board", made = true, category = "Build", design_files = [{ file = "fab/lamp.step" }] },
                    { key = "chip", name = "Chip", category = "Electronics", mpn = "RP2040", sources = [{ shop = "Shop", price = 0.8, checked_on = "2026-12-01" }] },
                    { key = "10k", name = "Resistor: 10 k", category = "Electronics", pack = 100, fits = [{ value = "10k", footprint = "lib:R" }] },
                ]"#,
            );
            lamp.order("");
            lamp.write("fab/lamp.step", "");
            lamp.write("lamp.kicad_pcb", BOARD);
            lamp.write("other.kicad_pcb", BOARD);
            lamp
        }

        fn write(&self, name: &str, text: &str) {
            std::fs::write(self.0.join(name), text).unwrap();
        }

        fn order(&self, more: &str) {
            self.write(
                "work/orders/WO-001.toml",
                &format!("name = \"Solder it\"\nstage = \"Build\"\nmakes = \"board\"\n{more}\n[parts]\nchip = 1\n10k = 2\n[[steps]]\ntext = \"Do it.\"\n"),
            );
        }

        fn ask(&self, projects: &Projects, board: &str, reference: &str) -> Option<Component> {
            let board = self.0.join(board);
            let project = near(&board)?;
            component(&projects.read(project.clone(), &board).unwrap(), project, &board, reference)
        }
    }

    impl Drop for Lamp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_component_is_its_part_or_unknown() {
        let (lamp, projects) = (Lamp::new("known"), Projects::default());
        let chip = lamp.ask(&projects, "lamp.kicad_pcb", "U1").unwrap();
        let part = Part { key: "chip".into(), name: "Chip".into(), state: Some("to buy".into()), price: Some(0.8), pack: 1.0 };
        assert_eq!(chip, Component { project: lamp.0.join("work"), parts: vec![part], order: Some(("WO-001 Solder it".into(), "waiting")) });
        for r in ["R1", "R2"] {
            let resistor = lamp.ask(&projects, "lamp.kicad_pcb", r).unwrap().parts;
            assert_eq!((resistor[0].key.as_str(), resistor[0].price, resistor[0].pack), ("10k", None, 100.0));
        }
        assert_eq!(lamp.ask(&projects, "lamp.kicad_pcb", "X1").unwrap().parts, []);
        assert_eq!(lamp.ask(&projects, "lamp.kicad_pcb", "H1"), None, "nothing is soldered there");
        assert_eq!(lamp.ask(&projects, "other.kicad_pcb", "U1"), None, "a board that the project doesn't know");
        std::fs::remove_file(lamp.0.join("work/jobview.toml")).unwrap();
        assert_eq!(lamp.ask(&projects, "lamp.kicad_pcb", "U1"), None);
    }

    #[test]
    fn it_follows_the_project_and_the_board() {
        let (lamp, projects) = (Lamp::new("follow"), Projects::default());
        assert_eq!(projects.changed(), None, "nothing was read yet");
        lamp.ask(&projects, "lamp.kicad_pcb", "U1");
        assert_eq!(projects.changed(), None);
        lamp.order("hold = \"No solder\"");
        assert!(projects.changed().is_some());
        lamp.ask(&projects, "lamp.kicad_pcb", "U1");
        assert_eq!(projects.changed(), None);
        // The board has a chip less.
        std::thread::sleep(Duration::from_millis(20));
        lamp.write("lamp.kicad_pcb", &BOARD.replace("RP2040", "RP9999"));
        assert!(projects.changed().is_some());
        assert_eq!(lamp.ask(&projects, "lamp.kicad_pcb", "U1").unwrap().parts, []);
        lamp.write("work/parts.toml", "key =");
        assert!(projects.read(lamp.0.join("work"), &lamp.0.join("lamp.kicad_pcb")).unwrap_err().contains("parts.toml"));
    }

    #[test]
    fn a_project_with_a_design_is_read() {
        let (lamp, projects) = (Lamp::new("design"), Projects::default());
        std::fs::create_dir_all(lamp.0.join("work/designs")).unwrap();
        lamp.write(
            "work/jobview.toml",
            "format = 6\nname = \"Lamp\"\nroot = \"board\"\nstages = [\"Build\"]\nlast_order = 2\nprinter = { name = \"Small\", size = [180, 180, 180] }\n",
        );
        lamp.write("work/designs/board.toml", "[[requirements]]\nkey = \"R1\"\ntext = \"It lets light through\"\n[[revisions]]\nnumber = 1\nmade_on = \"2026-12-25\"\nwhat = \"The first\"\nverdict = \"approved\"\n[[revisions.files]]\nfile = \"lamp.step\"\ndigest = \"0000000000000000000000000000000000000000000000000000000000000000\"\n[[revisions.checks]]\ntest = \"opens\"\noutcome = \"passed\"\nby = \"jobview\"\nsays = \"One body\"\n[[revisions.checks]]\ntest = \"closed\"\noutcome = \"assumed\"\nby = \"claude\"\nsays = \"The gap is meant\"\ndespite = \"An edge is open\"\n[revisions.trial]\noutcome = \"failed\"\non = \"2026-12-27\"\nsays = \"Too tight\"\n");
        assert_eq!(lamp.ask(&projects, "lamp.kicad_pcb", "U1").unwrap().parts[0].key, "chip");
    }

    #[test]
    fn a_link_names_the_project_and_the_part() {
        let link = link(Path::new("/a b/R&D #1/work"), "M3 × 10+");
        assert_eq!(link, "jobview://open?project=%2Fa%20b%2FR%26D%20%231%2Fwork&part=M3%20%C3%97%2010%2B");
    }
}
