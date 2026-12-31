//! The menu bar on macOS. The page gets the id of an item that is chosen.

use crate::theme;
use tauri::menu::{AboutMetadata, HELP_SUBMENU_ID, Menu, MenuEvent, MenuItem, PredefinedMenuItem as P, Submenu, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Emitter, Manager, Wry};

/// The only item that isn't for the page.
pub const CLOSE_WINDOW: &str = "close-window";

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
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                name,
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
                    &P::quit(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "File",
                true,
                &[
                    &item("open", "Open Folder…", Some("CmdOrCtrl+O"))?,
                    &item("reload", "Reload", Some("CmdOrCtrl+R"))?,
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
                    &P::undo(app, None)?,
                    &P::redo(app, None)?,
                    &line()?,
                    &P::cut(app, None)?,
                    &P::copy(app, None)?,
                    &P::paste(app, None)?,
                    &P::select_all(app, None)?,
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
                    &line()?,
                    &item("zoom-in", "Zoom In", Some("CmdOrCtrl+="))?,
                    &item("zoom-out", "Zoom Out", Some("CmdOrCtrl+-"))?,
                    &item("fit", "Fit", Some("CmdOrCtrl+0"))?,
                    &item("flip", "Other Side of the Board", Some("Shift+CmdOrCtrl+F"))?,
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
    let id = event.id().0.as_str();
    if id != CLOSE_WINDOW {
        let _ = app.emit("menu", id);
    } else if let Some(window) = app.get_webview_window("main") {
        let _ = window.close();
    }
}
