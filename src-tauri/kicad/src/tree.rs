//! The sheets of a project, each as often as it is used, and adding, naming, ordering and removing them.
//!
//! Since version 10 KiCad can have several sheets that are on no other one. Which ones is in the project's settings. Their
//! order is that of the numbers of their pages.

use crate::act::{id_of, name, remove};
use crate::clip::use_again;
use crate::field::{fields, set_field};
use crate::file::File;
use crate::json;
use crate::layout::quote;
use crate::new::first_pieces;
use crate::place::Changes;
use crate::project::{Refused, Work};
use crate::sexpr::{List, parse};
use crate::sheets::{Top, file_id, resolve, sheet_file, text_of, tops};
use crate::text::Text;
use serde_json::json;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// A place where a sheet is used.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// The ids down to it: `/…/…`.
    pub path: String,
    pub file: PathBuf,
    pub name: String,
    /// The number of its page, if it says one.
    pub page: Option<String>,
    /// The sheet that it is on, as its place in the list. None for one of those at the top.
    pub on: Option<usize>,
}

impl Sheet {
    /// The place of the sheet that it is on, which KiCad has with the page.
    fn path_on(&self) -> &str {
        &self.path[..self.path.rfind('/').unwrap_or(0)]
    }

    /// Its id on the sheet that it is on.
    fn id(&self) -> &str {
        &self.path[self.path.rfind('/').map_or(0, |n| n + 1)..]
    }
}

fn no<T>(why: impl Into<String>) -> Result<T, Refused> {
    Err(Refused::Missing(why.into()))
}

fn gone() -> Refused {
    Refused::Missing("The sheet is no longer there.".into())
}

/// Numbers at the end count as such: 2 comes before 10, and A2 before A10.
fn by_number(a: &str, b: &str) -> Ordering {
    let split = |s: &str| {
        let start = s.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        (s[..start].to_string(), s[start..].parse::<u64>().ok())
    };
    split(a).cmp(&split(b))
}

fn is(list: &List, value: &str) -> bool {
    list.atom(1).is_some_and(|a| a.value() == value)
}

/// What a sheet says on the one that it is on: `(instances (project "lamp" (path "/…" (page "2"))))`.
fn page_on(piece: &str, project: &str, place: &str) -> Option<String> {
    let list = parse(piece).ok()?;
    let own = list.get("instances")?.all("project").filter(|p| is(p, project));
    text_of(own.flat_map(|p| p.all("path")).find(|p| is(p, place))?, "page")
}

/// What a file says for a place below it. The sheet itself is `/`, and KiCad 6 has those of all others here too.
fn page_in(file: &File, place: &str) -> Option<String> {
    let own = file.pieces().iter().find(|p| name(p) == "sheet_instances")?;
    text_of(parse(own).ok()?.all("path").find(|p| is(p, place))?, "page")
}

/// In the order of their pages, each with those on it after it. Files that the project doesn't have open are left out.
pub fn tree<'f>(project: &Path, files: impl Iterator<Item = (&'f Path, &'f File)>) -> Vec<Sheet> {
    let files: HashMap<&Path, &File> = files.collect();
    let named = project.file_stem().unwrap_or_default().to_string_lossy();
    let mut first: Vec<Sheet> = Vec::new();
    for Top { file, name } in tops(files.iter().map(|(p, f)| (*p, *f))) {
        let Some((own, text)) = files.get(&*file).and_then(|f| Some((file_id(f)?, f))) else { continue };
        let sheet = Sheet { path: format!("/{own}"), page: page_in(text, "/"), name: name.unwrap_or_else(|| named.to_string()), file, on: None };
        if !first.iter().any(|s| s.path == sheet.path) {
            first.push(sheet);
        }
    }
    let mut all = Vec::new();
    below(first, &files, &named, &mut all, &mut Vec::new());
    all
}

/// A sheet that is on itself has to end somewhere.
const MOST: usize = 1000;

fn below(mut sheets: Vec<Sheet>, files: &HashMap<&Path, &File>, project: &str, all: &mut Vec<Sheet>, inside: &mut Vec<PathBuf>) {
    // Those without a number come after the others, in the order of the file.
    sheets.sort_by(|a, b| match (&a.page, &b.page) {
        (Some(a), Some(b)) => by_number(a, b),
        (a, b) => a.is_none().cmp(&b.is_none()),
    });
    for sheet in sheets {
        if all.len() >= MOST || inside.contains(&sheet.file) {
            continue;
        }
        let (on, path, file) = (all.len(), sheet.path.clone(), sheet.file.clone());
        all.push(sheet);
        let boxes = files[&*file].pieces().iter().filter(|p| name(p) == "sheet");
        let next = boxes.filter_map(|p| {
            let child = sheet_file(p, &file, files.iter().map(|(p, f)| (*p, *f))).ok()?;
            let own = format!("{path}/{}", id_of(p)?);
            Some(Sheet { page: page_on(p, project, &path).or_else(|| old_page(files, &own)), name: title(p), file: child, on: Some(on), path: own })
        });
        let next = next.collect();
        inside.push(file.clone());
        below(next, files, project, all, inside);
        inside.pop();
    }
}

fn old_page(files: &HashMap<&Path, &File>, path: &str) -> Option<String> {
    let (first, rest) = path.strip_prefix('/')?.split_once('/')?;
    page_in(files.values().find(|f| file_id(f).as_deref() == Some(first))?, &format!("/{rest}"))
}

/// What is written at the sheet where it is on another one.
pub(crate) fn title(piece: &str) -> String {
    fields(piece).into_iter().find(|(n, _)| matches!(n.as_str(), "Sheetname" | "Sheet name")).map(|(_, v)| v).unwrap_or_default()
}

fn file_in(work: &Work, path: &Path) -> Result<File, Refused> {
    Ok(work.files().find(|(p, _)| *p == path).ok_or_else(|| Refused::NotOpen(path.into()))?.1.clone())
}

/// A sheet on another one: the file of that, and where it is in it.
fn box_of(work: &Work, all: &[Sheet], sheet: &Sheet) -> Result<(File, usize), Refused> {
    let file = file_in(work, &all[sheet.on.ok_or_else(gone)?].file)?;
    let at = file.pieces().iter().position(|p| name(p) == "sheet" && id_of(p).as_deref() == Some(sheet.id())).ok_or_else(gone)?;
    Ok((file, at))
}

fn which(all: &[Sheet], path: &str) -> Result<usize, Refused> {
    all.iter().position(|s| s.path == path).ok_or_else(gone)
}

/// Why it can't be the name of a sheet beside the others. It is a part of the names of nets, with a slash after it.
pub(crate) fn check_name(wanted: &str, mut others: impl Iterator<Item = String>) -> Result<(), Refused> {
    match wanted {
        "" => no("A sheet has to have a name."),
        _ if wanted.trim() != wanted => no("The name of a sheet can't begin or end with a space."),
        _ if wanted.contains(|c: char| c == '/' || c.is_control()) => no("The name of a sheet can't have a / in it."),
        _ if others.any(|o| o.to_lowercase() == wanted.to_lowercase()) => no(format!("There is a sheet called {wanted} already.")),
        _ => Ok(()),
    }
}

/// From the project's folder, with slashes.
pub(crate) fn from_project(project: &Path, file: &Path) -> String {
    let home = project.parent().unwrap_or(Path::new(""));
    file.strip_prefix(home).unwrap_or(file).to_string_lossy().replace('\\', "/")
}

/// Changes a value in the project's settings.
pub(crate) fn set_setting(work: &mut Work, project: &Path, path: &[&str], value: &serde_json::Value) -> Result<(), Refused> {
    let missing = || Refused::Missing(format!("{} can't be read, and the change has to be in there.", project.file_name().unwrap_or_default().to_string_lossy()));
    let old = file_in(work, project).map_err(|_| missing())?;
    let new = json::set(&old.to_string(), path, value).ok_or_else(missing)?;
    work.replace(project, 0..1, vec![new.into()])
}

/// Writes down which sheets are at the top, and the names of all.
fn settle(work: &mut Work, project: &Path, first: &[(String, PathBuf)]) -> Result<(), Refused> {
    let mut list = Vec::new();
    for (name, file) in first {
        let id = file_id(&file_in(work, file)?).ok_or_else(|| Refused::Missing(format!("{} has no id.", file.display())))?;
        list.push(json!({"filename": from_project(project, file), "name": name, "uuid": id}));
    }
    set_setting(work, project, &["schematic", "top_level_sheets"], &list.into())?;
    let names: Vec<_> = tree(project, work.files()).iter().map(|s| json!([s.id(), s.name])).collect();
    set_setting(work, project, &["sheets"], &names.into())
}

/// Those at the top, in their order.
fn firsts(all: &[Sheet]) -> Vec<(String, PathBuf)> {
    all.iter().filter(|s| s.on.is_none()).map(|s| (s.name.clone(), s.file.clone())).collect()
}

pub(crate) fn first_page(page: &str) -> Text {
    format!("\n\t(sheet_instances\n\t\t(path \"/\"\n\t\t\t(page {})\n\t\t)\n\t)", quote(page)).into()
}

/// Gives a sheet another page.
fn set_page(work: &mut Work, project: &Path, all: &[Sheet], sheet: &Sheet, page: &str) -> Result<(), Refused> {
    let broken = |e: crate::Fault| Refused::Missing(e.to_string());
    let Some(on) = sheet.on else {
        let file = file_in(work, &sheet.file)?;
        let Some(at) = file.pieces().iter().position(|p| name(p) == "sheet_instances") else {
            let end = file.pieces().iter().rposition(|p| !matches!(name(p), "embedded_fonts" | "embedded_files")).map_or(0, |n| n + 1);
            return work.replace(&sheet.file, end..end, vec![first_page(page)]);
        };
        let piece = &file.pieces()[at];
        let list = parse(piece).map_err(broken)?;
        let mut new = Changes::default();
        match list.all("path").find(|p| is(p, "/")).and_then(|p| p.get("page")?.atom(1)) {
            Some(old) => new.atom(old, quote(page)),
            None => new.set(list.at.end - 1..list.at.end - 1, format!("(path \"/\" (page {}))", quote(page))),
        }
        return work.replace(&sheet.file, at..at + 1, vec![new.done(piece)]);
    };
    let (project, (file, at)) = (project.file_stem().unwrap_or_default().to_string_lossy(), box_of(work, all, sheet)?);
    let piece = &file.pieces()[at];
    let list = parse(piece).map_err(broken)?;
    let (instances, text) = (list.get("instances"), format!("(path {} (page {}))", quote(sheet.path_on()), quote(page)));
    let own = instances.and_then(|i| i.all("project").find(|p| is(p, &project)));
    let there = own.and_then(|p| p.all("path").find(|p| is(p, sheet.path_on())));
    let (at_end, text) = match (instances, own, there) {
        (.., Some(path)) => (path.at.clone(), text),
        (_, Some(own), _) => (own.at.end - 1..own.at.end - 1, text),
        (Some(all), ..) => (all.at.end - 1..all.at.end - 1, format!("(project {} {text})", quote(&project))),
        _ => (list.at.end - 1..list.at.end - 1, format!("(instances (project {} {text}))", quote(&project))),
    };
    let mut new = Changes::default();
    new.set(at_end, text);
    work.replace(&all[on].file, at..at + 1, vec![new.done(piece)])
}

/// Gives each the page that stands beside it, where that is another.
fn set_pages<'s>(work: &mut Work, project: &Path, all: &[Sheet], pages: impl Iterator<Item = (&'s Sheet, String)>) -> Result<(), Refused> {
    pages.into_iter().filter(|(s, page)| s.page.as_ref() != Some(page)).try_for_each(|(s, page)| set_page(work, project, all, s, &page))
}

/// The pages as they show: without a number of its own it is the place in the list. Counted from 1 if two have the same.
fn pages(all: &[Sheet]) -> Vec<String> {
    let shown: Vec<String> = all.iter().enumerate().map(|(n, s)| s.page.clone().unwrap_or_else(|| (n + 1).to_string())).collect();
    let once = shown.iter().collect::<HashSet<_>>().len() == shown.len();
    if once { shown } else { (1..=all.len()).map(|n| n.to_string()).collect() }
}

fn counted(pages: &[String]) -> bool {
    pages.iter().enumerate().all(|(n, p)| *p == (n + 1).to_string())
}

/// Adds a sheet at the end that is on no other one. Its file has to be open: with nothing in it yet, or one that was there
/// before, such as a sheet that was removed.
pub fn add_sheet(work: &mut Work, project: &Path, title: &str, file: &Path, new_id: &mut dyn FnMut() -> String) -> Result<(), Refused> {
    let all = tree(project, work.files());
    check_name(title, firsts(&all).into_iter().map(|(n, _)| n))?;
    if all.iter().any(|s| s.file == file) {
        return no(format!("The project has {} already.", from_project(project, file)));
    }
    let there = file_in(work, file)?;
    if there.pieces().is_empty() {
        let like = all.first().map(|s| file_in(work, &s.file)).transpose()?;
        work.replace(file, 0..0, first_pieces(&new_id(), like.as_ref(), "1"))?;
    } else {
        // A copy of a file has the id of the other one.
        if file_id(&there).is_none_or(|id| all.iter().any(|s| s.path == format!("/{id}"))) {
            let at = there.pieces().iter().position(|p| name(p) == "uuid");
            let end = there.pieces().iter().take_while(|p| matches!(name(p), "version" | "generator" | "generator_version")).count();
            work.replace(file, at.map_or(end..end, |at| at..at + 1), vec![format!("\n\t(uuid {})", quote(&new_id())).into()])?;
        }
        let id = file_id(&file_in(work, file)?).ok_or_else(gone)?;
        use_again(work, file, &project.file_stem().unwrap_or_default().to_string_lossy(), &format!("/{id}"))?;
    }
    let mut first = firsts(&all);
    first.push((title.into(), file.into()));
    settle(work, project, &first)?;
    // The others keep their pages, and those that had none get the one that showed.
    let now = tree(project, work.files());
    let before: HashMap<&str, String> = all.iter().map(|s| s.path.as_str()).zip(pages(&all)).collect();
    let mut free = (all.len() + 1..).map(|n| n.to_string()).filter(|n| !before.values().any(|p| p == n));
    let all = now.iter().map(|s| (s, before.get(s.path.as_str()).cloned().unwrap_or_else(|| free.next().expect("there is always another"))));
    set_pages(work, project, &now, all)
}

/// Gives a sheet another name.
pub fn rename_sheet(work: &mut Work, project: &Path, path: &str, title: &str) -> Result<(), Refused> {
    let mut all = tree(project, work.files());
    let n = which(&all, path)?;
    check_name(title, all.iter().enumerate().filter(|(at, s)| *at != n && s.on == all[n].on).map(|(_, s)| s.name.clone()))?;
    if let Some(on) = all[n].on {
        let (file, at) = box_of(work, &all, &all[n])?;
        let set = |field| set_field(&file.pieces()[at], field, title);
        let new = set("Sheetname").or_else(|| set("Sheet name")).ok_or_else(|| Refused::Missing("The sheet has no place for a name.".into()))?;
        work.replace(&all[on].file, at..at + 1, vec![new])?;
    }
    all[n].name = title.into();
    settle(work, project, &firsts(&all))
}

/// Puts a sheet at another place among those beside it, with those on it. The pages keep their numbers, and the sheets
/// get those of their new places.
pub fn move_sheet(work: &mut Work, project: &Path, path: &str, to: usize) -> Result<(), Refused> {
    let all = tree(project, work.files());
    let n = which(&all, path)?;
    let mut beside: Vec<usize> = (0..all.len()).filter(|at| all[*at].on == all[n].on).collect();
    let start = beside[0];
    beside.retain(|at| *at != n);
    beside.insert(to.min(beside.len()), n);
    // A sheet and those on it follow each other in the list. What is around them stays.
    let with_those_on_it = |at: usize| at..at + 1 + all[at + 1..].iter().take_while(|s| s.path.starts_with(&format!("{}/", all[at].path))).count();
    let moved: Vec<usize> = beside.iter().flat_map(|at| with_those_on_it(*at)).collect();
    let order = (0..start).chain(moved.iter().copied()).chain(start + moved.len()..all.len());
    set_pages(work, project, &all, order.map(|at| &all[at]).zip(pages(&all)))?;
    settle(work, project, &firsts(&tree(project, work.files())))
}

/// Takes a sheet out of the project, with those on it. Its file stays, unless `with_file`: then it goes when the project
/// is saved. The one with the name of the project always stays: KiCad looks for that when it opens the project, and asks
/// whether to make it.
pub fn remove_sheet(work: &mut Work, project: &Path, path: &str, with_file: bool) -> Result<(), Refused> {
    let all = tree(project, work.files());
    let sheet = &all[which(&all, path)?];
    let first: Vec<_> = all.iter().filter(|s| s.on.is_none() && s.path != path).map(|s| (s.name.clone(), s.file.clone())).collect();
    if first.is_empty() {
        return no("A project has to have at least one sheet.");
    }
    if let Some(on) = sheet.on {
        let file = file_in(work, &all[on].file)?;
        remove(work, &all[on].file, &file, &[sheet.id().into()])?;
    }
    settle(work, project, &first)?;
    let left = tree(project, work.files());
    if counted(&pages(&all)) {
        set_pages(work, project, &left, left.iter().enumerate().map(|(n, s)| (s, (n + 1).to_string())))?;
    }
    if with_file {
        if sheet.file == project.with_extension("kicad_sch") {
            return no(format!("KiCad needs {} to open the project.", from_project(project, &sheet.file)));
        }
        if left.iter().any(|s| s.file == sheet.file) {
            return no(format!("{} is still used for another sheet.", from_project(project, &sheet.file)));
        }
        let pieces = file_in(work, &sheet.file)?.pieces().len();
        work.replace(&sheet.file, 0..pieces, vec![])?;
    }
    Ok(())
}

/// The file that a new sheet gets, from its name. `taken` says whether there is one already.
pub fn file_for(project: &Path, title: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let plain: String = title.trim().chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect();
    let plain = Some(plain.trim_matches(['-', '.']).to_lowercase()).filter(|p| !p.is_empty()).unwrap_or_else(|| "sheet".into());
    let at = |name: String| resolve(project, &format!("{name}.kicad_sch"));
    let mut all = std::iter::once(at(plain.clone())).chain((2..).map(|n| at(format!("{plain}-{n}"))));
    all.find(|p| !taken(p)).expect("there is always another")
}

/// The file that the border and the title block are drawn by. Empty for KiCad's own.
pub fn drawing_sheet(settings: &File) -> String {
    json::read(settings)["schematic"]["page_layout_descr_file"].as_str().unwrap_or_default().into()
}

/// Has the sheets drawn by another one, and the board too if it had the same.
pub fn set_drawing_sheet(work: &mut Work, project: &Path, file: &str) -> Result<(), Refused> {
    let settings = file_in(work, project)?;
    let board = json::read(&settings);
    let before = drawing_sheet(&settings);
    if before == file {
        return Ok(());
    }
    set_setting(work, project, &["schematic", "page_layout_descr_file"], &file.into())?;
    if board["pcbnew"]["page_layout_descr_file"].as_str().unwrap_or_default() == before {
        set_setting(work, project, &["pcbnew", "page_layout_descr_file"], &file.into())?;
    }
    Ok(())
}
