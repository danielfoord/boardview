mod folder;
mod jobview;
mod link;
#[cfg(target_os = "macos")]
mod menu;
mod settings;
mod theme;
mod updates;
mod watch;

use serde::Serialize;
use settings::Settings;
use std::path::{Path, PathBuf};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter};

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
    let mut settings = saved(&app);
    if let Some(project) = project {
        // A board can be opened without its project's file.
        if !projects.iter().any(|p| p.path == project) {
            projects.insert(0, folder::Project { name: folder::name_of(&project), folder: String::new(), path: project.clone() });
        }
        settings.project = Some(project);
    }
    settings.project = settings.project.filter(|last| projects.iter().any(|p| p.path == *last));
    settings.folder = Some(path.clone());
    if !projects.is_empty() {
        settings.remember(&path);
    }
    save(&app, &settings);
    let project = settings.project.or_else(|| projects.first().map(|p| p.path.clone()));
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    Ok(Folder { path, name, projects, project })
}

/// Call before reading a project's files: from here on the app looks for changes of those only.
#[tauri::command(async)]
fn open_project(app: AppHandle, path: PathBuf) {
    watch::clear(&app);
    save(&app, &Settings { project: Some(path), ..saved(&app) });
}

/// A file of the open project. It is looked at for changes from now on.
#[tauri::command(async)]
fn read_file(app: AppHandle, path: PathBuf) -> Result<Response, String> {
    folder::check(&path)?;
    watch::start(&app, &path);
    std::fs::read(&path).map(Response::new).map_err(|e| e.to_string())
}

/// The page reports what it shows and what went wrong. It has no console that anyone sees.
#[tauri::command]
fn log(message: String) {
    eprintln!("[boardview] {message}");
}

fn saved(app: &AppHandle) -> Settings {
    settings::dir(app).map(|d| Settings::read(&d)).unwrap_or_default()
}

fn save(app: &AppHandle, settings: &Settings) {
    if let Some(Err(e)) = settings::dir(app).map(|d| settings.write(&d)) {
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
        .manage(watch::Watch::default())
        .manage(jobview::Projects::default())
        .manage(updates::Offer::default())
        .setup(|app| {
            theme::init(app.handle());
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            watch::run(app.handle().clone());
            jobview::run(app.handle().clone());
            link::run(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            first_folder,
            open_folder,
            open_project,
            read_file,
            log,
            jobview::jobview_component,
            jobview::show_in_jobview,
            theme::set_theme,
            updates::about_updates,
            updates::set_auto_update,
            updates::check_update,
            updates::install_update,
            settings::recent_folders,
            settings::clear_recent_folders
        ]);

    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::create).on_menu_event(|app, event| {
        let _ = app.emit("menu", event.id().0.as_str());
    });

    let app = builder.build(tauri::generate_context!()).expect("error while running BoardView");
    app.run(|_app, _event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = &_event {
            link::opened(_app, urls);
        }
    });
}
