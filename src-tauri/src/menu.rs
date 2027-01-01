//! The menu bar on macOS. The page gets the id of an item that is chosen.

use crate::{edit, theme};
use tauri::menu::{AboutMetadata, HELP_SUBMENU_ID, Menu, MenuEvent, MenuItem, PredefinedMenuItem as P, Submenu, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Emitter, Manager, State, Wry};

/// The items that aren't for the page.
const CLOSE_WINDOW: &str = "close-window";
const QUIT: &str = "quit";

pub struct Editing {
    undo: MenuItem<Wry>,
    redo: MenuItem<Wry>,
    save: MenuItem<Wry>,
}

/// Undo and Redo with the names of the changes they are about. In a text field they are about what was typed, so they can always be used.
#[tauri::command]
pub fn show_editing(items: State<Editing>, undo: Option<String>, redo: Option<String>, only_look: bool) {
    let _ = items.save.set_enabled(!only_look);
    for (item, label, name) in [(&items.undo, "Undo", undo), (&items.redo, "Redo", redo)] {
        let _ = item.set_text(name.map_or(label.into(), |n| format!("{label} {}", n.replace('&', "&&"))));
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let name = app.package_info().name.clone();
    let about = AboutMetadata {
        name: Some(name.clone()),
        version: Some(app.package_info().version.to_string()),
        credits: Some("Reads and draws KiCad files with code from KiViewer, © 2026 Sainsbury Wellcome Centre.".into()),
        ..Default::default()
    };
    let item = |id: &str, label: &str, keys: Option<&str>| MenuItem::with_id(app, id, label, true, keys);
    let line = || P::separator(app);
    let (undo, redo) = (item("undo", "Undo", Some("CmdOrCtrl+Z"))?, item("redo", "Redo", Some("Shift+CmdOrCtrl+Z"))?);
    let save = item("save", "Save", Some("CmdOrCtrl+S"))?;
    app.manage(Editing { undo: undo.clone(), redo: redo.clone(), save: save.clone() });
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                &name,
                true,
                &[
                    &P::about(app, None, Some(about))?,
                    &item("updates", "Check for Updates…", None)?,
                    &line()?,
                    &P::services(app, None)?,
                    &line()?,
                    &P::hide(app, None)?,
                    &P::hide_others(app, None)?,
                    &line()?,
                    // The system's own would end the app without a question.
                    &item(QUIT, &format!("Quit {name}"), Some("CmdOrCtrl+Q"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "File",
                true,
                &[
                    &item("open", "Open Folder…", Some("CmdOrCtrl+O"))?,
                    &item("reload", "Reload", Some("CmdOrCtrl+R"))?,
                    &save,
                    &line()?,
                    &item("close-tab", "Close Tab", Some("CmdOrCtrl+W"))?,
                    &item(CLOSE_WINDOW, "Close Window", Some("Shift+CmdOrCtrl+W"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &undo,
                    &redo,
                    &line()?,
                    &P::cut(app, None)?,
                    &P::copy(app, None)?,
                    &P::paste(app, None)?,
                    &item("duplicate", "Duplicate", Some("CmdOrCtrl+D"))?,
                    &item("array", "Duplicate as Array…", None)?,
                    &item("select-all", "Select All", Some("CmdOrCtrl+A"))?,
                    &item("select-joined", "Select Connected", Some("Shift+CmdOrCtrl+A"))?,
                    &line()?,
                    // Their keys are plain letters, which the page hears: a menu would take them from a text field.
                    &item("move", "Move", None)?,
                    &item("drag", "Move with Wires", None)?,
                    &item("turn", "Turn Left", None)?,
                    &item("turn-back", "Turn Right", None)?,
                    &item("flip-over", "Flip to the Other Side", None)?,
                    &item("mirror-across", "Mirror Left to Right", None)?,
                    &item("mirror-down", "Mirror Top to Bottom", None)?,
                    &item("delete", "Delete", None)?,
                    &line()?,
                    &item("find", "Find…", Some("CmdOrCtrl+F"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "View",
                true,
                &[
                    &item("show-board", "Board", Some("CmdOrCtrl+1"))?,
                    &item("show-schematic", "Schematic", Some("CmdOrCtrl+2"))?,
                    &item("show-both", "Board and Schematic", Some("CmdOrCtrl+3"))?,
                    &item("show-parts", "Parts", Some("CmdOrCtrl+4"))?,
                    &line()?,
                    &item("zoom-in", "Zoom In", Some("CmdOrCtrl+="))?,
                    &item("zoom-out", "Zoom Out", Some("CmdOrCtrl+-"))?,
                    &item("fit", "Fit", Some("CmdOrCtrl+0"))?,
                    &item("flip", "Other Side of the Board", Some("Shift+CmdOrCtrl+F"))?,
                    &line()?,
                    &item("measure", "Measure", Some("Shift+CmdOrCtrl+M"))?,
                    &item("unit", "Millimetres, Mils or Inches", Some("CmdOrCtrl+U"))?,
                    &item("grid", "Show or Hide the Grid", None)?,
                    &item("grid-finer", "Finer Grid", None)?,
                    &item("grid-coarser", "Coarser Grid", None)?,
                    &line()?,
                    &theme::menu::create(app)?,
                    &line()?,
                    &P::fullscreen(app, None)?,
                ],
            )?,
            &Submenu::with_id_and_items(app, WINDOW_SUBMENU_ID, "Window", true, &[&P::minimize(app, None)?, &P::maximize(app, None)?])?,
            &Submenu::with_id_and_items(app, HELP_SUBMENU_ID, "Help", true, &[])?,
        ],
    )
}

pub fn chosen(app: &AppHandle, event: MenuEvent) {
    match event.id().0.as_str() {
        CLOSE_WINDOW => {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.close();
            }
        }
        QUIT => {
            if edit::may_close(app) {
                app.exit(0);
            }
        }
        id => {
            let _ = app.emit("menu", id);
        }
    }
}
