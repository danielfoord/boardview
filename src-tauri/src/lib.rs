mod create;
mod edit;
mod fetch;
mod fills;
mod find;
mod folder;
mod footprints;
mod index;
mod jobview;
mod libraries;
mod link;
mod lock;
#[cfg(target_os = "macos")]
mod menu;
mod nets;
mod parts;
mod places;
mod renew;
mod save;
mod settings;
mod sheets;
mod theme;
mod unsaved;
mod updates;
mod watch;

use serde::Serialize;
use settings::Settings;
use std::path::{Path, PathBuf};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State, WindowEvent};

/// An opened folder, as the page gets it.
#[derive(Serialize)]
struct Folder {
    path: PathBuf,
    name: String,
    projects: Vec<folder::Project>,
    /// The project to show.
    project: Option<PathBuf>,
}

/// The folder given on the command line, or else the one that was open last.
#[tauri::command(async)]
fn first_folder(app: AppHandle) -> Result<Option<Folder>, String> {
    let given = std::env::args_os().nth(1).map(PathBuf::from).map(|p| from_command_line(&p));
    let Some(path) = given.or_else(|| saved(&app).folder.filter(|f| f.is_dir())) else { return Ok(None) };
    open_folder(app, path, None).map(Some)
}

/// `project` is the one to show, if it is known. Without it, it is the one that was open last, or the first.
#[tauri::command(async)]
fn open_folder(app: AppHandle, path: PathBuf, project: Option<PathBuf>) -> Result<Folder, String> {
    let mut projects = folder::projects(&path)?;
    // A board can be opened without its project's file.
    if let Some(project) = project.as_ref().filter(|asked| !projects.iter().any(|p| p.path == **asked)) {
        projects.insert(0, folder::Project { name: folder::name_of(project), folder: String::new(), path: project.clone() });
    }
    if !projects.is_empty() {
        save(&app, |s| s.remember(&path));
    }
    let last = project.or_else(|| saved(&app).project).filter(|last| projects.iter().any(|p| p.path == *last));
    let project = last.or_else(|| projects.first().map(|p| p.path.clone()));
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    Ok(Folder { path, name, projects, project })
}

/// The one in front. It opens again next time. These three aren't async, so that they run in the order they are called.
#[tauri::command]
fn remember_project(app: AppHandle, folder: PathBuf, project: PathBuf) {
    save(&app, |s| (s.folder, s.project) = (Some(folder), Some(project)));
}

/// Call before reading a project's files, also when they are read again: the app looks for changes of those.
#[tauri::command]
fn open_project(watch: State<watch::Watch>, edits: State<edit::Projects>, path: PathBuf) {
    watch.open(&path);
    edits.open(&path);
    edits.read_libraries(&path, &watch);
}

#[tauri::command]
fn close_project(watch: State<watch::Watch>, edits: State<edit::Projects>, unsaved: State<unsaved::Unsaved>, path: PathBuf) {
    watch.close(&path);
    unsaved.forget(&path, || edits.close(&path));
}

/// A file of an open project, with the changes that aren't saved. It is looked at for changes from now on.
#[tauri::command(async)]
fn read_file(watch: State<watch::Watch>, edits: State<edit::Projects>, project: PathBuf, path: PathBuf) -> Result<Response, String> {
    folder::check(&path)?;
    watch.read(&project, &path);
    let bytes = std::fs::read(&path);
    // Only one that is gone counts as another version. A drive that doesn't answer has none.
    let gone = bytes.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    if (bytes.is_ok() || gone)
        && let Some(text) = edits.read(&project, &path, bytes.as_deref().ok())
    {
        return Ok(Response::new(text.into_bytes()));
    }
    bytes.map(Response::new).map_err(|e| e.to_string())
}

/// The same as it is on the disk, to compare it with the one that has changes.
#[tauri::command(async)]
fn read_disk(path: PathBuf) -> Result<Response, String> {
    folder::check(&path)?;
    std::fs::read(&path).map(Response::new).map_err(|e| e.to_string())
}

/// Installing ends in a restart.
#[tauri::command]
async fn install_update(app: AppHandle, offer: State<'_, updates::Offer>, edits: State<'_, edit::Projects>) -> Result<(), String> {
    if edits.any_unsaved() {
        return Err("There are changes that aren't saved. Save or undo them first.".into());
    }
    updates::install_update(app, offer).await
}

/// The page reports what it shows and what went wrong. It has no console that anyone sees.
#[tauri::command]
fn log(message: String) {
    eprintln!("[boardview] {message}");
}

fn saved(app: &AppHandle) -> Settings {
    settings::dir(app).map(|d| Settings::read(&d)).unwrap_or_default()
}

fn save(app: &AppHandle, change: impl FnOnce(&mut Settings)) {
    if let Some(Err(e)) = settings::dir(app).map(|d| Settings::change(&d, change)) {
        eprintln!("[boardview] could not save the settings: {e}");
    }
}

/// A full path, as the folder is remembered. For a file it is the folder that the file is in.
fn from_command_line(path: &Path) -> PathBuf {
    // An AppImage starts the app in a folder of its own, and says where the user was.
    let here = std::env::var_os("APPIMAGE").and_then(|_| std::env::var_os("OWD")).map(PathBuf::from);
    let path = here.map_or_else(|| path.to_path_buf(), |h| h.join(path));
    let path = std::path::absolute(&path).unwrap_or(path);
    if path.is_file() { path.parent().map(Path::to_path_buf).unwrap_or(path) } else { path }
}

pub fn run() {
    let builder = tauri::Builder::default()
        .manage(link::Links::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(watch::Watch::default())
        .manage(edit::Projects::default())
        .manage(unsaved::Unsaved::default())
        .manage(jobview::Projects::default())
        .manage(libraries::Libraries::default())
        .manage(fetch::Fetching::default())
        .manage(updates::Offer::default())
        .setup(|app| {
            theme::init(app.handle());
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            watch::run(app.handle().clone());
            edit::run(app.handle().clone());
            jobview::run(app.handle().clone());
            libraries::run(app.handle().clone());
            link::run(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            first_folder,
            open_folder,
            remember_project,
            open_project,
            close_project,
            read_file,
            read_disk,
            log,
            jobview::jobview_component,
            jobview::show_in_jobview,
            theme::set_theme,
            updates::about_updates,
            updates::set_auto_update,
            updates::check_update,
            install_update,
            edit::only_look,
            edit::set_only_look,
            edit::edit_status,
            edit::fields,
            edit::set_fields,
            edit::set_reference,
            edit::act,
            edit::copy,
            edit::set_clipboard,
            edit::prepare_paste,
            edit::unit_to_place,
            libraries::libraries,
            libraries::add_library,
            libraries::new_library,
            libraries::remove_library,
            libraries::find_parts,
            libraries::part,
            libraries::part_used,
            libraries::open_link,
            parts::open_symbol,
            parts::new_symbol,
            parts::draw_symbol,
            parts::own_symbol,
            parts::pins_in,
            parts::box_symbol,
            parts::save_symbol,
            parts::delete_symbol,
            footprints::open_footprint,
            footprints::new_footprint,
            footprints::draw_footprint,
            footprints::measured_footprint,
            footprints::repeat_pad,
            footprints::draw_courtyard,
            footprints::save_footprint,
            footprints::delete_footprint,
            renew::compare_parts,
            renew::draw_difference,
            renew::update_parts,
            renew::swap_loses,
            renew::swap_part,
            fetch::kicads,
            fetch::fetch_kicads,
            fetch::stop_fetching,
            create::new_project,
            create::about_template,
            sheets::add_sheet,
            sheets::rename_sheet,
            sheets::move_sheet,
            sheets::remove_sheet,
            sheets::page_settings,
            sheets::set_pages,
            nets::net_names,
            nets::net_at,
            nets::bus_at,
            nets::members_of,
            nets::bus_groups,
            nets::set_bus_groups,
            nets::out_of_bus,
            nets::preview_rename,
            nets::rename_net,
            nets::new_label,
            nets::label_of,
            nets::set_label,
            edit::undo,
            edit::redo,
            edit::edit_anyway,
            edit::save_project,
            edit::keep_mine,
            edit::take_theirs,
            edit::unsaved_before,
            edit::unsaved_elsewhere,
            edit::restore,
            edit::close_anyway,
            #[cfg(target_os = "macos")]
            menu::show_editing,
            #[cfg(target_os = "macos")]
            menu::show_keys,
            settings::keys,
            settings::set_keys,
            settings::recent_folders,
            settings::clear_recent_folders
        ]);

    let builder = builder.on_window_event(|window, event| {
        if let WindowEvent::CloseRequested { api, .. } = event
            && !edit::may_close(window.app_handle())
        {
            api.prevent_close();
        }
    });

    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::create).on_menu_event(menu::chosen);

    let app = builder.build(tauri::generate_context!()).expect("error while running BoardView");
    app.run(|_app, _event| {
        if matches!(_event, tauri::RunEvent::Exit) {
            _app.state::<edit::Projects>().close_all();
            _app.state::<unsaved::Unsaved>().end();
        }
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = &_event {
            link::opened(_app, urls);
        }
    });
}
