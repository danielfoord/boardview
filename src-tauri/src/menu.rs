//! The menu bar on macOS. The page gets the id of an item that is chosen. The same commands are in `src/commands.ts`, and a
//! test there compares them.

use crate::{edit, theme};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::menu::{AboutMetadata, HELP_SUBMENU_ID, Menu, MenuEvent, MenuItem, PredefinedMenuItem as P, Submenu, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Emitter, Manager, State, Wry};

/// The items that aren't for the page.
const CLOSE_WINDOW: &str = "close-window";
const QUIT: &str = "quit";

struct Item {
    item: MenuItem<Wry>,
    /// The shortcut that it shows.
    keys: Option<String>,
}

/// By the ids of the commands.
pub struct Items(Mutex<HashMap<String, Item>>);

/// Undo and Redo with the names of the changes they are about. In a text field they are about what was typed, so they can always be used.
#[tauri::command]
pub fn show_editing(items: State<Items>, undo: Option<String>, redo: Option<String>, only_look: bool) {
    let items = items.0.lock().unwrap();
    let _ = items["save"].item.set_enabled(!only_look);
    for (id, label, name) in [("undo", "Undo", undo), ("redo", "Redo", redo)] {
        let _ = items[id].item.set_text(name.map_or(label.into(), |n| format!("{label} {}", n.replace('&', "&&"))));
    }
}

/// Shows the shortcuts that the user has chosen. The page hears them before the menu does.
#[tauri::command]
pub fn show_keys(app: AppHandle, items: State<Items>, keys: HashMap<String, Option<String>>) -> Result<(), String> {
    let mut items = items.0.lock().unwrap();
    for (id, keys) in keys {
        let Some(shown) = items.get_mut(&id).filter(|i| i.keys != keys) else { continue };
        // An item can't lose its shortcut, so then it is another one.
        if keys.is_none() || shown.item.set_accelerator(keys.as_deref()).is_err() {
            shown.item = without_keys(&app, &shown.item).map_err(|e| format!("Can't show the shortcuts in the menu: {e}"))?;
        }
        shown.keys = keys;
    }
    Ok(())
}

fn without_keys(app: &AppHandle, old: &MenuItem<Wry>) -> tauri::Result<MenuItem<Wry>> {
    let new = MenuItem::with_id(app, old.id().clone(), old.text()?, old.is_enabled()?, None::<&str>)?;
    for kind in app.menu().map(|m| m.items()).transpose()?.unwrap_or_default() {
        let Some(menu) = kind.as_submenu() else { continue };
        if let Some(at) = menu.items()?.iter().position(|i| i.id() == old.id()) {
            menu.remove_at(at)?;
            menu.insert(&new, at)?;
        }
    }
    Ok(new)
}

pub fn create(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let name = app.package_info().name.clone();
    let about = AboutMetadata {
        name: Some(name.clone()),
        version: Some(app.package_info().version.to_string()),
        credits: Some("Reads and draws KiCad files with code from KiViewer, © 2026 Sainsbury Wellcome Centre.".into()),
        ..Default::default()
    };
    let all = RefCell::new(HashMap::new());
    let item = |id: &str, label: &str, keys: Option<&str>| {
        let item = MenuItem::with_id(app, id, label, true, keys)?;
        all.borrow_mut().insert(id.to_string(), Item { item: item.clone(), keys: keys.map(str::to_string) });
        tauri::Result::Ok(item)
    };
    let line = || P::separator(app);
    let menu = Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                &name,
                true,
                &[
                    &P::about(app, None, Some(about))?,
                    &item("updates", "Check for Updates…", None)?,
                    &item("shortcuts", "Commands and Shortcuts…", Some("Shift+CmdOrCtrl+P"))?,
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
                    &item("new-project", "New Project…", Some("CmdOrCtrl+N"))?,
                    &item("open", "Open Folder…", Some("CmdOrCtrl+O"))?,
                    &item("reload", "Reload", Some("CmdOrCtrl+R"))?,
                    &item("save", "Save", Some("CmdOrCtrl+S"))?,
                    &line()?,
                    &item("page", "Page and Title…", None)?,
                    &item("libraries", "Libraries…", None)?,
                    &line()?,
                    &item("close-tab", "Close Tab", Some("CmdOrCtrl+W"))?,
                    &item("next-tab", "Next Tab", Some("Control+Tab"))?,
                    &item("previous-tab", "Previous Tab", Some("Control+Shift+Tab"))?,
                    &line()?,
                    &item(CLOSE_WINDOW, "Close Window", Some("Shift+CmdOrCtrl+W"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &item("undo", "Undo", Some("CmdOrCtrl+Z"))?,
                    &item("redo", "Redo", Some("Shift+CmdOrCtrl+Z"))?,
                    &line()?,
                    &P::cut(app, None)?,
                    &P::copy(app, None)?,
                    &P::paste(app, None)?,
                    &item("duplicate", "Duplicate", Some("CmdOrCtrl+D"))?,
                    &item("array", "Duplicate as Array…", None)?,
                    &item("select-all", "Select All", Some("CmdOrCtrl+A"))?,
                    &item("select-none", "Select Nothing", None)?,
                    &item("select-joined", "Select Connected", Some("Shift+CmdOrCtrl+A"))?,
                    &item("box", "Select in a Box", None)?,
                    &line()?,
                    // Their keys are plain letters, which the page hears: a menu would take them from a text field.
                    &item("move", "Move", None)?,
                    &item("drag", "Move with Wires", None)?,
                    &item("turn", "Turn Left", None)?,
                    &item("turn-back", "Turn Right", None)?,
                    &item("flip-over", "Flip to the Other Side", None)?,
                    &item("mirror-across", "Mirror Left to Right", None)?,
                    &item("mirror-down", "Mirror Top to Bottom", None)?,
                    &item("edit-value", "Change the Value", None)?,
                    &item("edit-reference", "Change the Reference", None)?,
                    &item("edit-footprint", "Change the Footprint", None)?,
                    &item("edit-part", "Edit the Symbol or Footprint…", Some("CmdOrCtrl+E"))?,
                    &item("rename-net", "Rename the Net…", None)?,
                    &item("bus-groups", "Names for Groups of Nets…", None)?,
                    &item("swap", "Swap for Another…", None)?,
                    &item("renew", "Update from Libraries…", None)?,
                    &item("delete", "Delete", None)?,
                    &line()?,
                    &item("find", "Find…", Some("CmdOrCtrl+F"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Place",
                true,
                &[
                    &item("place", "Part…", None)?,
                    &item("place-power", "Power Symbol…", None)?,
                    &line()?,
                    &item("wire", "Wires", None)?,
                    &item("bus", "Buses", None)?,
                    &item("wire-side", "Corner of the Wire on the Other Side", None)?,
                    &item("wire-bend", "Wires Square, Slanted or at Any Angle", None)?,
                    &item("label", "Label…", None)?,
                    &item("label-all", "Label for the Whole Project…", None)?,
                    &item("label-above", "Label for the Sheet Above…", None)?,
                    &item("label-class", "Net Class Label…", None)?,
                    &item("bus-out", "Take Nets out of a Bus…", None)?,
                    &item("bus-entry", "Bus Entries", None)?,
                    &item("no-connect", "No-Connect Marks", None)?,
                    &item("no-connect-unused", "No-Connect Marks on All Unused Pins", None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Sheet",
                true,
                &[
                    &item("sheet-new", "New Sheet", None)?,
                    &item("sheet-add", "Add a Sheet from a File…", None)?,
                    &line()?,
                    &item("sheet-rename", "Rename the Sheet", None)?,
                    &item("sheet-up", "Move the Sheet Up", None)?,
                    &item("sheet-down", "Move the Sheet Down", None)?,
                    &item("sheet-remove", "Remove the Sheet…", None)?,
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
    )?;
    app.manage(Items(Mutex::new(all.into_inner())));
    Ok(menu)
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
