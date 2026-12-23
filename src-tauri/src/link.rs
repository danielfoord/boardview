//! What another app asks to be opened: a file of KiCad's, and optionally which parts and which net to show. Asked for
//! with a link: `boardview://open?file=/path/main.kicad_pcb&part=U3&net=GND`. A link only opens. It writes nothing and
//! runs nothing.

use crate::folder;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Url};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Link {
    pub file: PathBuf,
    /// The project that the file is of.
    pub project: PathBuf,
    /// References of parts to select.
    pub parts: Vec<String>,
    pub net: Option<String>,
}

impl Link {
    /// Of a `boardview:` link, or of the `file:` URL that "Open With" gives.
    fn from_url(url: &Url) -> Result<Self, String> {
        let first = |name: &str| url.query_pairs().find(|(k, v)| k == name && !v.trim().is_empty()).map(|(_, v)| v.into_owned());
        let file = match url.scheme() {
            "file" => url.to_file_path().ok(),
            "boardview" if url.host_str() == Some("open") => first("file").map(PathBuf::from),
            _ => None,
        };
        let file = file.ok_or("The link doesn't say which board to open.")?;
        // There is no folder that a shorter path could start from.
        if !file.is_absolute() {
            return Err(format!("The link needs the full path of a file, not {}.", file.display()));
        }
        if !matches!(folder::extension(&file), Some("kicad_pcb" | "kicad_sch" | "kicad_pro")) {
            return Err(format!("The link is not to a board, a schematic or a project of KiCad: {}", file.display()));
        }
        if !file.is_file() {
            return Err(format!("The file of the link isn't there: {}", file.display()));
        }
        let parts = url.query_pairs().filter(|(k, v)| k == "part" && !v.trim().is_empty()).map(|(_, v)| v.into_owned()).collect();
        Ok(Link { project: folder::project_of(&file), file, parts, net: first("net") })
    }
}

/// The page gets each link as this, or why it can't be opened.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum Asked {
    Open(Link),
    Refused(String),
}

/// Links that came before the page could take them. It says "ready" once it can, and always gets an answer to that.
#[derive(Default)]
pub struct Links(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
    ready: bool,
    links: Vec<Asked>,
}

pub fn run(app: &AppHandle) {
    use tauri::Listener;
    let handle = app.clone();
    app.listen("ready", move |_| {
        handle.state::<Links>().0.lock().unwrap().ready = true;
        send(&handle);
    });
}

fn send(app: &AppHandle) {
    let links = {
        let links = app.state::<Links>();
        let mut waiting = links.0.lock().unwrap();
        if !waiting.ready {
            return;
        }
        std::mem::take(&mut waiting.links)
    };
    let _ = app.emit("open-links", links);
}

/// Links come from the system on macOS only.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn opened(app: &AppHandle, urls: &[Url]) {
    let asked = urls.iter().map(|url| Link::from_url(url).map_or_else(Asked::Refused, Asked::Open));
    app.state::<Links>().0.lock().unwrap().links.extend(asked);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    send(app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// A link to a file, with its path written as links need it on this system.
    fn link(path: &Path, more: &str) -> Url {
        let mut url = Url::parse("boardview://open").unwrap();
        url.query_pairs_mut().append_pair("file", &path.to_string_lossy());
        Url::parse(&format!("{url}{more}")).unwrap()
    }

    #[test]
    fn a_link_names_a_file_its_parts_and_a_net() {
        let dir = std::env::temp_dir().join(format!("boardview link #1 {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a+b.kicad_pcb", "a+b.kicad_pro", "a+b.kicad_sch", "notes.txt", "c.kicad_wks"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let board = dir.join("a+b.kicad_pcb");
        let found = Link::from_url(&link(&board, "&part=U3&part=&part=R%201&net=%2FLeft%2FGATE")).unwrap();
        let project = dir.join("a+b.kicad_pro");
        assert_eq!(found, Link { file: board.clone(), project: project.clone(), parts: vec!["U3".into(), "R 1".into()], net: Some("/Left/GATE".into()) });
        assert_eq!(Link::from_url(&link(&board, "")).unwrap(), Link { file: board.clone(), project, parts: vec![], net: None });
        assert_eq!(Link::from_url(&Url::from_file_path(&board).unwrap()).unwrap().file, board);
        for ok in ["a+b.kicad_sch", "a+b.kicad_pro"] {
            assert!(Link::from_url(&link(&dir.join(ok), "")).is_ok(), "{ok}");
        }
        for (name, why) in [("notes.txt", "not to a board"), ("c.kicad_wks", "not to a board"), ("gone.kicad_pcb", "isn't there")] {
            assert!(Link::from_url(&link(&dir.join(name), "")).unwrap_err().contains(why), "{name}");
        }
        // A folder can have such a name too.
        std::fs::create_dir(dir.join("folder.kicad_pcb")).unwrap();
        assert!(Link::from_url(&link(&dir.join("folder.kicad_pcb"), "")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn other_links_open_nothing() {
        for url in ["boardview://open", "boardview://open?file=", "boardview://open?file=x.kicad_pcb", "boardview://delete?file=/x.kicad_pcb", "https://open/?file=/x.kicad_pcb"] {
            assert!(Link::from_url(&Url::parse(url).unwrap()).is_err(), "{url}");
        }
    }
}
