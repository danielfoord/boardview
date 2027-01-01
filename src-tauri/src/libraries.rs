//! The libraries that a project can use: those of KiCad, those that the user has for all projects, and the project's own.
//! They are found as KiCad finds them, through its tables. Nothing here writes: changes are saved with the project.

use crate::edit::{Done, Not, Projects};
use crate::index::{Contents, Index, Library, What, unreadable};
use crate::places::Places;
use crate::settings;
use crate::watch::Watch;
use kicad::{File, Kind, Refused, Row};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

/// A table can name another one, and that another.
const DEEPEST: usize = 5;

#[derive(Default)]
pub struct Libraries {
    pub index: Index,
    reading: AtomicBool,
    /// What was asked for while it read.
    next: Mutex<HashSet<(PathBuf, What)>>,
}

/// The files of a project's libraries that are open, with the changes that aren't saved.
pub type OpenFiles = HashMap<PathBuf, File>;

/// A library as the page lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Listed {
    pub name: String,
    pub what: What,
    pub about: String,
    pub uri: String,
    /// None if it isn't known, or not one that can be read.
    pub path: Option<PathBuf>,
    /// The table that names it.
    table: PathBuf,
    /// Whose it is: "project", "user", or the name of a table inside another, such as KiCad's own.
    pub group: String,
    /// It can be taken out of its table.
    mine: bool,
    /// How many it has, once it was read.
    pub count: Option<usize>,
    pub problems: Vec<String>,
}

pub fn places(app: &AppHandle) -> Places {
    Places::find(settings::store(app).map(|d| d.join("kicad")))
}

fn folder_of(project: &Path) -> &Path {
    project.parent().unwrap_or(Path::new(""))
}

/// The user's own table, which isn't there before KiCad was started once. KiCad starts with one that leads to its own.
fn for_all(places: &Places, what: What) -> Option<PathBuf> {
    places.config.as_ref().map(|c| c.join(what.table().0))
}

fn table(path: &Path, kind: Kind, open: &OpenFiles) -> Result<Option<File>, String> {
    if let Some(file) = open.get(path) {
        return Ok(Some(file.clone()));
    }
    match std::fs::read_to_string(path) {
        Ok(text) => File::read(kind, text).map(Some).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(unreadable(path, &e)),
    }
}

struct Finding<'a> {
    places: &'a Places,
    folder: &'a Path,
    what: What,
    open: &'a OpenFiles,
    found: Vec<Listed>,
}

impl Finding<'_> {
    fn table(&mut self, path: &Path, group: &str, mine: bool, deep: usize) -> bool {
        let what = self.what;
        let none = |name: &str| Listed {
            name: name.into(),
            what,
            about: String::new(),
            uri: String::new(),
            path: None,
            table: path.into(),
            group: group.into(),
            mine: false,
            count: None,
            problems: vec![],
        };
        let rows = match table(path, self.what.table().1, self.open) {
            Ok(None) => return false,
            Ok(Some(table)) => kicad::rows(&table),
            Err(why) => {
                self.found.push(Listed { problems: vec![why], ..none(self.what.table().0) });
                return true;
            }
        };
        for Row { name, kind, uri, about, off } in rows {
            let mut it = Listed { about, uri, mine, ..none(&name) };
            if off {
                continue;
            }
            match (kind.as_str(), self.places.expand(&it.uri, Some(self.folder))) {
                (_, Err(why)) => it.problems.push(why),
                ("Table", Ok(path)) => {
                    if deep < DEEPEST && self.table(&path, &name, false, deep + 1) {
                        continue;
                    }
                    it.problems.push(format!("There is no table of libraries at {}", path.display()));
                }
                ("KiCad", Ok(path)) => it.path = Some(path),
                (other, Ok(_)) => it.problems.push(format!("It is of the kind {other}, which BoardView can't read yet.")),
            }
            self.found.push(it);
        }
        true
    }

    /// Those in a folder, for when there is no table: some installations come without one.
    fn folder(&mut self, folder: &Path, group: &str) {
        let wanted = if self.what == What::Symbols { ["kicad_sym", "kicad_symdir"] } else { ["pretty", "pretty"] };
        let mut all: Vec<PathBuf> =
            std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| crate::folder::extension(p).is_some_and(|e| wanted.contains(&e))).collect();
        all.sort();
        let listed = |path: PathBuf| Listed {
            name: crate::folder::name_of(&path),
            what: self.what,
            about: String::new(),
            uri: self.places.uri(&path, Some(self.folder)),
            path: Some(path),
            table: folder.into(),
            group: group.into(),
            mine: false,
            count: None,
            problems: vec![],
        };
        self.found.extend(all.into_iter().map(listed));
    }
}

/// In the order of the tables, the project's own first. One of those counts before another with the same name.
pub fn listed(places: &Places, project: &Path, what: What, open: &OpenFiles) -> Vec<Listed> {
    let mut finding = Finding { places, folder: folder_of(project), what, open, found: Vec::new() };
    finding.table(&folder_of(project).join(what.table().0), "project", true, 0);
    let users = for_all(places, what).is_some_and(|t| finding.table(&t, "user", true, 0));
    if let Some(share) = places.share.as_ref().filter(|_| !users)
        && !finding.table(&share.join("template").join(what.table().0), "KiCad", false, 0)
    {
        finding.folder(&share.join(if what == What::Symbols { "symbols" } else { "footprints" }), "KiCad");
    }
    let mut names = HashSet::new();
    for it in &mut finding.found {
        if !names.insert(it.name.clone()) && it.problems.is_empty() {
            it.path = None;
            it.problems.push("Another library with this name comes before it.".into());
        }
    }
    finding.found
}

impl Libraries {
    /// What is in a library, with the changes that aren't saved. `None` if it wasn't read yet.
    pub fn contents(&self, it: &Listed, open: &OpenFiles) -> Option<Arc<Library>> {
        let path = it.path.as_ref()?;
        if let Some(file) = open.get(path) {
            return Some(Arc::new(Library::of(Contents::Symbols(kicad::symbols([file])))));
        }
        let changed: Vec<_> = open.iter().filter(|(f, file)| file.kind() == Kind::Footprint && f.parent() == Some(path)).collect();
        let read = self.index.get(path);
        // One that was just made has no folder before it is saved.
        let new = it.what == What::Footprints && it.group == "project" && !path.exists();
        if changed.is_empty() && !new {
            return read;
        }
        let mut library = read.map_or_else(|| Library::of(Contents::Footprints(vec![])), |l| Library::clone(&l));
        if let Contents::Footprints(all) = &mut library.contents {
            for (path, file) in changed {
                let name = crate::folder::name_of(path);
                all.retain(|f| f.name != name);
                all.extend(Some(file).filter(|f| !f.pieces().is_empty()).and_then(|f| kicad::footprint(&name, &f.to_string()).ok()));
            }
            all.sort_by(|a, b| a.name.cmp(&b.name));
        }
        Some(Arc::new(library))
    }

    /// Reads those that are new or have changed, while the page goes on. It is told when that is done.
    fn read_later(app: &AppHandle, wanted: Vec<(PathBuf, What)>) {
        let it = app.state::<Libraries>();
        it.next.lock().unwrap().extend(wanted);
        if it.reading.swap(true, Ordering::AcqRel) {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let it = app.state::<Libraries>();
            loop {
                let now: Vec<_> = it.next.lock().unwrap().drain().collect();
                if !now.is_empty() {
                    let from = std::time::Instant::now();
                    let count = it.index.read(&now);
                    eprintln!("[boardview] read {count} libraries in {:.1} s", from.elapsed().as_secs_f64());
                    let _ = app.emit("libraries-read", ());
                    if let Some(Err(e)) = settings::store(&app).map(|d| it.index.keep(&d)) {
                        eprintln!("[boardview] error: can't keep what is in the libraries: {e}");
                    }
                }
                let next = it.next.lock().unwrap();
                if next.is_empty() {
                    it.reading.store(false, Ordering::Release);
                    return;
                }
            }
        });
    }
}

/// Takes in what was kept the last time. Call when the app starts.
pub fn run(app: AppHandle) {
    std::thread::spawn(move || {
        if let Some(data) = settings::store(&app) {
            app.state::<Libraries>().index.load(&data);
        }
    });
}

/// All libraries of a project. Those that have to be read first have no count yet, and `libraries-read` says when they have.
#[tauri::command(async)]
pub fn libraries(app: AppHandle, libraries: State<Libraries>, projects: State<Projects>, project: PathBuf) -> Vec<Listed> {
    let (places, open) = (places(&app), projects.libraries(&project));
    let mut all: Vec<Listed> = [What::Symbols, What::Footprints].iter().flat_map(|what| listed(&places, &project, *what, &open)).collect();
    let paths: Vec<_> = all.iter().filter_map(|l| Some((l.path.clone().filter(|p| !open.contains_key(p))?, l.what))).collect();
    let old = libraries.index.old(&paths);
    for it in &mut all {
        let Some(path) = it.path.as_ref().filter(|p| !old.iter().any(|(o, _)| o == *p)) else { continue };
        match libraries.contents(it, &open) {
            Some(library) => {
                it.count = Some(library.contents.len());
                it.problems.extend(library.problems.iter().cloned());
            }
            None => it.problems.push(std::fs::metadata(path).map_or_else(|e| unreadable(path, &e), |_| format!("{} can't be read", path.display()))),
        }
    }
    if !old.is_empty() {
        Libraries::read_later(&app, old);
    }
    all
}

/// The table for a new library, and the project's folder.
fn table_for(app: &AppHandle, project: &Path, what: What, for_every: bool) -> Result<(Places, PathBuf), Not> {
    let places = places(app);
    let own = folder_of(project).join(what.table().0);
    let table = if for_every { for_all(&places, what).ok_or_else(|| "BoardView can't find KiCad's settings.".to_string())? } else { own };
    Ok((places, table))
}

/// Adds a library that is there to a table. `for_all` is for all projects, as in KiCad.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn add_library(app: AppHandle, watch: State<Watch>, projects: State<Projects>, project: PathBuf, what: What, for_all: bool, name: String, path: PathBuf) -> Result<Done, Not> {
    let right = match what {
        What::Symbols => matches!(crate::folder::extension(&path), Some("kicad_sym" | "kicad_symdir")),
        What::Footprints => crate::folder::extension(&path) == Some("pretty"),
    };
    if !right {
        let wanted = if what == What::Symbols { "a file that ends in .kicad_sym" } else { "a folder that ends in .pretty" };
        return Err(format!("A library of KiCad is {wanted}.").into());
    }
    let (places, table) = table_for(&app, &project, what, for_all)?;
    // What is inside one project is found from there, also on another computer.
    let uri = places.uri(&path, (!for_all).then(|| folder_of(&project)));
    projects.change_libraries(&project, &watch, std::slice::from_ref(&table), &format!("Library {name}"), |work| {
        // KiCad starts with its own libraries there.
        if for_all
            && work.files().any(|(p, f)| p == table && f.pieces().is_empty())
            && let Some(share) = places.share.as_ref().map(|s| s.join("template").join(what.table().0)).filter(|t| t.is_file())
        {
            kicad::add_row(work, &table, &Row { name: "KiCad".into(), kind: "Table".into(), uri: places.uri(&share, None), about: "KiCad Default Libraries".into(), off: false })?;
        }
        kicad::add_row(work, &table, &Row { name: name.clone(), kind: "KiCad".into(), uri: uri.clone(), ..Row::default() })
    })
}

/// Makes a library with nothing in it in the project's folder.
#[tauri::command(async)]
pub fn new_library(app: AppHandle, watch: State<Watch>, projects: State<Projects>, project: PathBuf, what: What, name: String) -> Result<Done, Not> {
    if let Some(why) = kicad::wrong_name(&name) {
        return Err(why.to_string().into());
    }
    let (places, table) = table_for(&app, &project, what, false)?;
    let path = folder_of(&project).join(format!("{name}.{}", if what == What::Symbols { "kicad_sym" } else { "pretty" }));
    if path.exists() {
        return Err(format!("There is a {} in the project's folder already. You can add it.", path.file_name().unwrap_or_default().to_string_lossy()).into());
    }
    let uri = places.uri(&path, Some(folder_of(&project)));
    let files: Vec<PathBuf> = std::iter::once(table.clone()).chain((what == What::Symbols).then(|| path.clone())).collect();
    projects.change_libraries(&project, &watch, &files, &format!("New Library {name}"), |work| {
        if what == What::Symbols {
            work.replace(&path, 0..0, kicad::beginning(Kind::Symbols, ""))?;
        }
        kicad::add_row(work, &table, &Row { name: name.clone(), kind: "KiCad".into(), uri: uri.clone(), ..Row::default() })
    })
}

/// Takes a library out of its table. Its files stay where they are.
#[tauri::command(async)]
pub fn remove_library(watch: State<Watch>, projects: State<Projects>, project: PathBuf, table: PathBuf, name: String) -> Result<Done, Not> {
    if Kind::at(&table).is_none_or(|k| !matches!(k, Kind::SymbolTable | Kind::FootprintTable)) {
        return Err(Refused::NotOpen(table).into());
    }
    projects.change_libraries(&project, &watch, std::slice::from_ref(&table), &format!("Remove Library {name}"), |work| kicad::remove_row(work, &table, &name))
}

/// The folders for libraries of footprints that a table of the project names and that aren't there yet.
pub fn new_folders(project: &Path, table: &Path, file: &File) -> Vec<PathBuf> {
    if file.kind() != Kind::FootprintTable || table.parent() != project.parent() {
        return Vec::new();
    }
    let of = |row: Row| Some(folder_of(project).join(row.uri.strip_prefix("${KIPRJMOD}/").filter(|r| r.ends_with(".pretty") && !r.contains(['/', '$']))?));
    kicad::rows(file).into_iter().filter_map(of).filter(|p| !p.exists()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYMBOLS: &str = "(kicad_symbol_lib (version 20251024) (symbol \"R\"))";

    /// A computer with a KiCad that has two libraries, and a project.
    struct Desk {
        dir: PathBuf,
        places: Places,
        project: PathBuf,
        projects: Projects,
        watch: Watch,
        libraries: Libraries,
    }

    fn desk(name: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("boardview-libraries-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["lamp", "config", "kicad/template", "kicad/symbols", "kicad/footprints/R.pretty"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let write = |path: &str, text: &str| std::fs::write(dir.join(path), text).unwrap();
        write("lamp/lamp.kicad_pro", "{}");
        write("kicad/symbols/Device.kicad_sym", SYMBOLS);
        write("kicad/footprints/R.pretty/R_0805.kicad_mod", "(footprint \"R_0805\" (version 20260206))");
        let symbols = dir.join("kicad/symbols").display().to_string().replace('\\', "/");
        write("config/kicad_common.json", &serde_json::json!({"environment": {"vars": {"KICAD10_SYMBOL_DIR": symbols}}}).to_string());
        write(
            "kicad/template/sym-lib-table",
            "(sym_lib_table (version 7) (lib (name \"Device\") (type \"KiCad\") (uri \"${KICAD10_SYMBOL_DIR}/Device.kicad_sym\") (options \"\") (descr \"Basics\")))",
        );
        let (places, project, projects) = (Places::of(Some(dir.join("config")), Some(dir.join("kicad"))), dir.join("lamp/lamp.kicad_pro"), Projects::default());
        projects.open(&project);
        Desk { dir, places, project, projects, watch: Watch::default(), libraries: Libraries::default() }
    }

    impl Desk {
        fn all(&self, what: What) -> Vec<Listed> {
            listed(&self.places, &self.project, what, &self.projects.libraries(&self.project))
        }

        fn names(&self, what: What) -> Vec<(String, String)> {
            self.all(what).into_iter().map(|l| (l.group, l.name)).collect()
        }

        fn add(&self, table: &str, row: Row) -> Result<Done, Not> {
            let table = self.dir.join(table);
            self.projects.change_libraries(&self.project, &self.watch, std::slice::from_ref(&table), "add", |w| kicad::add_row(w, &table, &row))
        }

        fn count(&self, what: What, name: &str) -> Option<usize> {
            let all = self.all(what);
            self.libraries.contents(all.iter().find(|l| l.name == name)?, &self.projects.libraries(&self.project)).map(|l| l.contents.len())
        }
    }

    fn row(name: &str, uri: &str) -> Row {
        Row { name: name.into(), kind: "KiCad".into(), uri: uri.into(), ..Row::default() }
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    #[test]
    fn libraries_are_those_of_the_project_of_the_user_and_of_kicad() {
        let desk = desk("found");
        // Without a table of the user's it is KiCad's, and without one of those what is in its folder.
        assert_eq!(desk.names(What::Symbols), [pair("KiCad", "Device")]);
        assert_eq!(desk.names(What::Footprints), [pair("KiCad", "R")]);
        let table = format!(
            "(sym_lib_table (version 7) (lib (name \"KiCad\") (type \"Table\") (uri \"{}\") (options \"\") (descr \"\")) (lib (name \"far\") (type \"KiCad\") (uri \"${{NOBODY}}/x.kicad_sym\")) (lib (name \"lamp\") (type \"Altium\") (uri \"/x.SchLib\")) (lib (name \"off\") (type \"KiCad\") (uri \"/off.kicad_sym\") (disabled)))",
            desk.dir.join("kicad/template/sym-lib-table").display().to_string().replace('\\', "/")
        );
        std::fs::write(desk.dir.join("config/sym-lib-table"), table).unwrap();
        std::fs::write(desk.dir.join("lamp/sym-lib-table"), "(sym_lib_table (version 7) (lib (name \"Device\") (type \"KiCad\") (uri \"${KIPRJMOD}/own.kicad_sym\")))").unwrap();
        let all = desk.all(What::Symbols);
        assert_eq!(desk.names(What::Symbols), [pair("project", "Device"), pair("KiCad", "Device"), pair("user", "far"), pair("user", "lamp")]);
        assert_eq!(all[0].path, Some(desk.dir.join("lamp/own.kicad_sym")));
        // The project's own counts, and each that can't be used says why.
        assert_eq!((&all[1].path, all[1].problems.len()), (&None, 1));
        assert!(all[2].problems[0].contains("${NOBODY}") && all[3].problems[0].contains("Altium"));
        assert_eq!(all.iter().map(|l| l.mine).collect::<Vec<_>>(), [true, false, true, true]);
        std::fs::write(desk.dir.join("lamp/sym-lib-table"), "(sym_lib_table (ver").unwrap();
        let all = desk.all(What::Symbols);
        assert!(all[0].problems[0].contains("it ends in the middle") && all.len() == 4, "the others still work");
        std::fs::remove_dir_all(&desk.dir).unwrap();
    }

    #[test]
    fn a_library_that_is_added_can_be_used_at_once_and_is_written_when_the_project_is_saved() {
        let desk = desk("added");
        std::fs::write(desk.dir.join("lamp/parts.kicad_sym"), SYMBOLS).unwrap();
        desk.add("lamp/sym-lib-table", row("parts", "${KIPRJMOD}/parts.kicad_sym")).unwrap();
        desk.add("lamp/fp-lib-table", row("prints", "${KIPRJMOD}/prints.pretty")).unwrap();
        assert!(!desk.dir.join("lamp/sym-lib-table").exists());
        desk.libraries.index.read(&[(desk.dir.join("lamp/parts.kicad_sym"), What::Symbols)]);
        assert_eq!([desk.count(What::Symbols, "parts"), desk.count(What::Footprints, "prints"), desk.count(What::Symbols, "Device")], [Some(1), Some(0), None]);
        let changed = desk.projects.changed(&desk.project);
        assert_eq!(changed.iter().flat_map(|c| new_folders(&desk.project, &c.path, &c.file)).collect::<Vec<_>>(), [desk.dir.join("lamp/prints.pretty")]);
        let (written, result) = crate::save::save(&desk.project, &changed, &desk.dir.join("backups"), std::time::SystemTime::now(), |_, _| ());
        assert_eq!((written.len(), result), (2, Ok(())));
        assert!(std::fs::read_to_string(desk.dir.join("lamp/sym-lib-table")).unwrap().contains("(uri \"${KIPRJMOD}/parts.kicad_sym\")"));
        std::fs::remove_dir_all(&desk.dir).unwrap();
    }

    #[test]
    fn a_library_with_changes_that_arent_saved_shows_them() {
        let desk = desk("unsaved");
        let (new, print) = (desk.dir.join("lamp/new.kicad_sym"), desk.dir.join("lamp/prints.pretty/LED.kicad_mod"));
        desk.add("lamp/sym-lib-table", row("new", "${KIPRJMOD}/new.kicad_sym")).unwrap();
        desk.add("lamp/fp-lib-table", row("prints", "${KIPRJMOD}/prints.pretty")).unwrap();
        desk.projects
            .change_libraries(&desk.project, &desk.watch, &[new.clone(), print.clone()], "make", |w| {
                w.replace(&new, 0..0, kicad::beginning(Kind::Symbols, ""))?;
                w.replace(&new, 3..3, vec![kicad::Text::from("\n\t(symbol \"LED\")".to_string())])?;
                w.replace(&print, 0..0, kicad::beginning(Kind::Footprint, "LED"))
            })
            .unwrap();
        assert_eq!([desk.count(What::Symbols, "new"), desk.count(What::Footprints, "prints")], [Some(1), Some(1)]);
        // Written, and then undone: what wasn't there before goes again.
        let save = || crate::save::save(&desk.project, &desk.projects.changed(&desk.project), &desk.dir.join("backups"), std::time::SystemTime::now(), |_, _| ()).1;
        assert_eq!(save(), Ok(()));
        assert!(new.exists() && print.exists());
        desk.projects.read_libraries(&desk.project, &desk.watch);
        assert!(!desk.projects.any_unsaved());
        desk.projects.change_libraries(&desk.project, &desk.watch, std::slice::from_ref(&print), "take away", |w| w.replace(&print, 0..4, vec![])).unwrap();
        assert_eq!((desk.count(What::Footprints, "prints"), save()), (Some(0), Ok(())));
        assert!(!print.exists() && new.exists());
        std::fs::remove_dir_all(&desk.dir).unwrap();
    }

    /// `cargo test --release -p boardview kicads_own_libraries -- --ignored --nocapture`, on a computer with KiCad 10.
    #[test]
    #[ignore = "needs an installed KiCad, and takes long without --release"]
    fn kicads_own_libraries_are_read_quickly() {
        let dir = std::env::temp_dir().join(format!("boardview-kicads-{}", std::process::id()));
        let places = Places::find(None);
        let all = || [What::Symbols, What::Footprints].iter().flat_map(|w| listed(&places, &dir.join("lamp.kicad_pro"), *w, &OpenFiles::new())).collect::<Vec<_>>();
        let ms = |from: std::time::Instant| from.elapsed().as_millis();
        let (from, index) = (std::time::Instant::now(), Index::default());
        let found: Vec<_> = all().into_iter().filter_map(|l| Some((l.path?, l.what))).collect();
        index.read(&found);
        println!("the first start: {} libraries in {} ms", found.len(), ms(from));
        index.keep(&dir).unwrap();
        let (from, index) = (std::time::Instant::now(), Index::default());
        index.load(&dir);
        println!("the second: what was kept is there after {} ms", ms(from));
        let found: Vec<_> = all().into_iter().filter_map(|l| Some((l.path?, l.what))).collect();
        assert!(index.old(&found).is_empty());
        println!("and everything is listed after {} ms", ms(from));
        for what in [What::Symbols, What::Footprints] {
            let count: usize = found.iter().filter(|(_, w)| *w == what).filter_map(|(p, _)| index.get(p)).map(|l| l.contents.len()).sum();
            println!("{count} {what:?}");
            assert!(count > 1000);
        }
        let problems: Vec<_> = found.iter().filter_map(|(p, _)| index.get(p)).flat_map(|l| l.problems.clone()).collect();
        assert_eq!(problems, Vec::<String>::new());
        println!("{} kB kept", std::fs::metadata(dir.join("libraries.json")).unwrap().len() / 1000);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
