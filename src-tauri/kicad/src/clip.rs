//! Copying and pasting. What is copied is text as KiCad has it on the clipboard: of a sheet the symbols of the libraries
//! and then each thing, of a board a footprint by itself or a small board.

use crate::act::{BOARD_HEAD, add, find, id_of, name, on, rank};
use crate::field::{fields, set_field};
use crate::file::{File, Kind};
use crate::layout::{quote, tidy};
use crate::place::{Changes, On, Step, atoms, place};
use crate::project::{Project, Refused, Work};
use crate::sexpr::{List, parse};
use crate::text::Text;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// Where in a project something is pasted.
pub struct Target<'a> {
    pub file: &'a Path,
    /// The name of the project, which the references on its sheets are under.
    pub project: &'a str,
    /// The ids down to each place where the sheet is used, the one that is shown first. None for a board.
    pub sheets: &'a [String],
    /// Keep references also if they are taken.
    pub keep: bool,
}

fn wrong(why: &str) -> Refused {
    Refused::Missing(why.into())
}

fn text_of(list: &List, name: &str) -> Option<String> {
    Some(list.get(name)?.atom(1)?.value().into_owned())
}

/// The reference on one sheet, of the symbols on it.
fn reference_on(piece: &str, sheet: &str) -> Option<String> {
    let list = parse(piece).ok()?;
    let paths = list.get("instances")?.lists().flat_map(|p| p.all("path")).collect::<Vec<_>>();
    text_of(paths.iter().find(|p| p.atom(1).is_some_and(|a| a.value() == sheet))?, "reference")
}

/// The things with the ids, as text for the clipboard. `sheet` are the ids down to the sheet that is shown.
pub fn copy(project: &Project, path: &Path, ids: &[String], sheet: &str) -> Result<String, Refused> {
    let file = project.file(path).ok_or_else(|| Refused::NotOpen(path.into()))?;
    let found = find(file, ids)?;
    let mut inside: HashSet<String> = ids.iter().cloned().collect();
    let mut all: HashSet<usize> = found.into_iter().collect();
    // A group comes along when everything in it does. It can be in another one.
    loop {
        let before = all.len();
        for (at, piece) in file.pieces().iter().enumerate().filter(|(_, p)| matches!(name(p), "group" | "generated")) {
            let Ok(list) = parse(piece) else { continue };
            if list.get("members").is_some_and(|m| m.atom(1).is_some() && atoms(m).all(|a| inside.contains(&*a.value()))) && all.insert(at) {
                inside.extend(id_of(piece));
            }
        }
        if all.len() == before {
            break;
        }
    }
    let pieces = file.pieces().iter().enumerate().filter(|(at, _)| all.contains(at)).map(|(_, p)| p);
    let flat = |p: &str, depth| tidy(p.trim(), depth).map_err(|e| wrong(&e.to_string()));
    if file.kind() == Kind::Board {
        let pieces: Vec<&Text> = pieces.collect();
        if let [only] = pieces[..]
            && name(only) == "footprint"
        {
            return Ok(flat(only, 0)? + "\n");
        }
        let head = file.pieces().iter().filter(|p| BOARD_HEAD.contains(&name(p)));
        let lines = head.chain(pieces).map(|p| Ok(format!("\t{}\n", flat(p, 1)?))).collect::<Result<String, Refused>>()?;
        return Ok(format!("(kicad_pcb\n{lines})\n"));
    }
    let mut used = HashSet::new();
    let mut lines = String::new();
    for piece in pieces {
        let mut piece = piece.clone();
        if name(&piece) == "symbol" {
            used.extend(symbol_of(&parse(&piece).map_err(|e| wrong(&e.to_string()))?));
            // It goes by the reference that it has where it was copied.
            if let Some(reference) = reference_on(&piece, sheet) {
                piece = set_field(&piece, "Reference", &reference).unwrap_or(piece);
            }
        }
        lines += &flat(&piece, 0)?;
        lines.push('\n');
    }
    let mut library = String::from("(lib_symbols");
    if let Some(piece) = file.pieces().iter().find(|p| name(p) == "lib_symbols") {
        let list = parse(piece).map_err(|e| wrong(&e.to_string()))?;
        for symbol in list.all("symbol").filter(|s| s.atom(1).is_some_and(|a| used.contains(&*a.value()))) {
            library += &format!("\n{}", &piece[symbol.at.clone()]);
        }
    }
    Ok(format!("{}\n{lines}", flat(&(library + ")"), 0)?))
}

/// Which one of the library's symbols on the sheet it is.
fn symbol_of(list: &List) -> Option<String> {
    text_of(list, "lib_name").or_else(|| text_of(list, "lib_id"))
}

/// What is on the clipboard.
struct Clip {
    kind: Kind,
    /// The library's symbols, and whatever else belongs to the file as a whole.
    library: Option<Text>,
    pieces: Vec<Text>,
}

const NOTHING: &str = "There is nothing on the clipboard that was copied from a board or a schematic.";

fn read(text: &str) -> Result<Clip, Refused> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if !text.starts_with('(') {
        return Err(wrong(NOTHING));
    }
    let whole = |kind, text: String| File::read(kind, text).map_err(|_| wrong(NOTHING));
    let (kind, file) = match name(text) {
        "kicad_pcb" => (Kind::Board, whole(Kind::Board, text.into())?),
        "footprint" => (Kind::Board, whole(Kind::Board, format!("(kicad_pcb {text})"))?),
        "kicad_sch" => (Kind::Sheet, whole(Kind::Sheet, text.into())?),
        _ => (Kind::Sheet, whole(Kind::Sheet, format!("(kicad_sch {text})"))?),
    };
    let version = file.pieces().iter().find(|p| name(p) == "version").and_then(|p| parse(p).ok()?.atom(1)?.text.parse::<u32>().ok());
    if version.is_some_and(|v| v != kind.version()) {
        return Err(wrong("It was copied from another version of KiCad. BoardView can paste what KiCad 10 has copied."));
    }
    let library = file.pieces().iter().find(|p| name(p) == "lib_symbols").cloned();
    let pieces: Vec<Text> = file.pieces().iter().filter(|p| rank(kind, name(p)).is_some()).cloned().collect();
    if pieces.is_empty() { Err(wrong(NOTHING)) } else { Ok(Clip { kind, library, pieces }) }
}

/// Some or all units of a part, which have one reference.
#[derive(Clone)]
struct Units {
    /// What it is. Units of something else can't belong to it.
    part: String,
    units: HashSet<String>,
    /// It is from this project.
    here: bool,
}

impl Units {
    fn of(piece: &str, symbol: &List, here: bool) -> Self {
        let value = fields(piece).into_iter().find(|(n, _)| n == "Value").map_or_else(String::new, |(_, v)| v);
        Units { part: format!("{} {value}", text_of(symbol, "lib_id").unwrap_or_default()), units: HashSet::from([unit_of(symbol)]), here }
    }
}

fn unit_of(symbol: &List) -> String {
    text_of(symbol, "unit").unwrap_or_else(|| "1".into())
}

/// References, such as R1, and which of them are taken.
struct Names {
    /// By what. None for a footprint, and for what else can't get another unit.
    taken: HashMap<String, Option<Units>>,
    /// The first that may be free, by what is before the number.
    next: HashMap<String, u32>,
}

/// What is before the number. Zeros in front belong to it, as in `#PWR01`. None if it has no number yet.
fn before_number(reference: &str) -> Option<&str> {
    let start = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = reference[start.len()..].trim_start_matches('0');
    (reference.len() > start.len()).then(|| &reference[..reference.len() - number.len()])
}

/// Every place where a sheet is used, by the ids down to it. A file can still say where it was used once.
fn places<'f>(files: impl Iterator<Item = (&'f Path, &'f File)>) -> HashSet<String> {
    let files: HashMap<&Path, &File> = files.filter(|(_, f)| f.kind() == Kind::Sheet).collect();
    let on = |path: &Path| -> Vec<(String, PathBuf)> {
        let sheets = files[path].pieces().iter().filter(|p| name(p) == "sheet");
        sheets.filter_map(|p| Some((id_of(p)?, sheet_file(p, path, files.iter().map(|(p, f)| (*p, *f))).ok()?))).collect()
    };
    let sheets: HashMap<PathBuf, Vec<(String, PathBuf)>> = files.keys().map(|p| (p.to_path_buf(), on(p))).collect();
    let mut all = HashSet::new();
    for (path, file) in &files {
        let Some(own) = file.pieces().iter().find(|p| name(p) == "uuid").and_then(|p| Some(parse(p).ok()?.atom(1)?.value().into_owned())) else { continue };
        let mut left = vec![(path.to_path_buf(), format!("/{own}"))];
        while let Some((file, place)) = left.pop().filter(|_| all.len() < MOST_PLACES) {
            left.extend(sheets[&file].iter().map(|(id, child)| (child.clone(), format!("{place}/{id}"))));
            all.insert(place);
        }
    }
    all
}
/// A sheet that is on itself has to end somewhere.
const MOST_PLACES: usize = 10_000;

impl Names {
    /// Those on the board, or on the sheets under the first one of `sheet`. Under another name of the project they count
    /// too: it can have been renamed.
    fn of<'f>(files: impl Iterator<Item = (&'f Path, &'f File)>, kind: Kind, project: &str, sheet: &str) -> Self {
        let files: Vec<_> = files.filter(|(_, f)| f.kind() == kind).collect();
        let (mut taken, places, first) = (HashMap::<String, Option<Units>>::new(), places(files.iter().copied()), sheet.split('/').nth(1));
        for (_, file) in files {
            for piece in file.pieces() {
                match name(piece) {
                    "footprint" => taken.extend(fields(piece).into_iter().filter(|(n, _)| n == "Reference").map(|(_, v)| (v, None))),
                    "symbol" => {
                        let Ok(list) = parse(piece) else { continue };
                        let new = Units::of(piece, &list, true);
                        for of in list.get("instances").into_iter().flat_map(|i| i.all("project")) {
                            let own = of.atom(1).is_some_and(|a| a.value() == project);
                            let used = |path: &str| places.contains(path) && (own || path.split('/').nth(1) == first);
                            for reference in of.all("path").filter(|p| p.atom(1).is_some_and(|a| used(&a.value()))).filter_map(|p| text_of(p, "reference")) {
                                let there = taken.entry(reference).or_insert_with(|| Some(new.clone()));
                                match there {
                                    Some(t) if t.part == new.part => t.units.extend(new.units.iter().cloned()),
                                    _ => *there = None,
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Names { taken, next: HashMap::new() }
    }

    /// Takes it if it is free. The units of a part can be on several sheets, and some that were cut go back to the others.
    fn take(&mut self, reference: &str, by: Option<&Units>) -> bool {
        match (self.taken.get_mut(reference), by) {
            (None, _) => {
                self.taken.insert(reference.into(), by.cloned());
                true
            }
            (Some(Some(there)), Some(new)) if new.here && there.part == new.part && there.units.is_disjoint(&new.units) => {
                there.units.extend(new.units.iter().cloned());
                true
            }
            _ => false,
        }
    }

    /// The same one if it is free, or else the first number that is.
    fn free(&mut self, like: &str, same: bool, by: Option<&Units>) -> String {
        let Some(start) = before_number(like) else { return like.into() };
        if same && self.take(like, by) {
            return like.into();
        }
        let next = self.next.entry(start.into()).or_insert(1);
        loop {
            let reference = format!("{start}{next}");
            *next += 1;
            if !self.taken.contains_key(&reference) {
                self.taken.insert(reference.clone(), by.cloned());
                return reference;
            }
        }
    }
}

fn paths_of<'l, 't>(symbol: &'l List<'t>) -> Vec<&'l List<'t>> {
    symbol.get("instances").into_iter().flat_map(|i| i.lists()).flat_map(|p| p.all("path")).collect()
}

/// What a symbol that was copied is called.
fn reference_of(piece: &str, symbol: &List) -> Option<String> {
    let said = fields(piece).into_iter().find(|(n, _)| n == "Reference").map(|(_, v)| v);
    said.filter(|r| before_number(r).is_some()).or_else(|| text_of(paths_of(symbol).first()?, "reference"))
}

/// The units of a part have the same reference. Of two with the same unit, the second one is another part.
#[derive(Default)]
struct Parts(HashMap<(String, String), usize>);

impl Parts {
    fn which(&mut self, reference: &str, unit: &str) -> (String, usize) {
        let count = self.0.entry((reference.into(), unit.into())).or_default();
        *count += 1;
        (reference.into(), *count - 1)
    }
}

/// What it says in each place where its sheet is used: `(project "name" (path "/…" (reference "R1") (unit 1)))`.
fn instances(project: &str, paths: &[String], old: Option<&List>, piece: &str, mut own: impl FnMut(usize) -> String, replaced: &str) -> String {
    let rest: String = old.iter().flat_map(|p| p.lists()).filter(|l| l.name() != replaced).map(|l| format!(" {}", &piece[l.at.clone()])).collect();
    let all: String = paths.iter().enumerate().map(|(n, path)| format!("(path {} {}{rest})", quote(path), own(n))).collect();
    format!("(instances (project {} {all}))", quote(project))
}

/// Every id in it, its own and those of its pads, pins and fields.
fn ids_in(list: &List, all: &mut Vec<(std::ops::Range<usize>, String)>) {
    for l in list.lists() {
        match (l.name(), l.atom(1)) {
            ("uuid" | "tstamp", Some(id)) => all.push((id.range(), id.value().into_owned())),
            _ => ids_in(l, all),
        }
    }
}

/// What is said to be in a group, by the new ids. Those that didn't come along are left out. There are groups in
/// footprints too.
fn members_in(list: &List, ids: &HashMap<String, String>, new: &mut Changes) {
    for l in list.lists() {
        if l.name() == "members" {
            let left: Vec<String> = atoms(l).filter_map(|a| ids.get(&*a.value())).map(|id| quote(id)).collect();
            new.set(l.at.clone(), format!("(members {})", left.join(" ")));
        } else {
            members_in(l, ids, new);
        }
    }
}

/// Gets what is on the clipboard ready for a place: with new ids, and with references that are free. As often as it is
/// wanted, each with its own. Gives the text of a file with it, for `Act::Paste`.
pub fn prepare(project: &Project, text: &str, to: &Target, times: usize, new_id: &mut dyn FnMut() -> String) -> Result<Vec<String>, Refused> {
    let file = project.file(to.file).ok_or_else(|| Refused::NotOpen(to.file.into()))?;
    let clip = read(text)?;
    if clip.kind != file.kind() {
        return Err(wrong(if clip.kind == Kind::Board {
            "That was copied from a board, and can only be pasted on one."
        } else {
            "That was copied from a schematic, and can only be pasted on a sheet."
        }));
    }
    let mut names = Names::of(project.files(), clip.kind, to.project, to.sheets.first().map_or("", |s| s));
    let symbols: HashSet<String> =
        project.files().filter(|(_, f)| f.kind() == Kind::Sheet).flat_map(|(_, f)| f.pieces()).filter(|p| name(p) == "symbol").filter_map(|p| id_of(p)).collect();
    let mut linked: HashSet<String> = file.pieces().iter().filter(|p| name(p) == "footprint").filter_map(|p| text_of(&parse(p).ok()?, "path")).collect();
    let mut pages = Pages::of(project.files(), to.project);
    (0..times).map(|_| one(&clip, project, to, &mut names, &symbols, &mut linked, &mut pages, new_id)).collect()
}

#[allow(clippy::too_many_arguments)]
fn one(
    clip: &Clip,
    project: &Project,
    to: &Target,
    names: &mut Names,
    symbols: &HashSet<String>,
    linked: &mut HashSet<String>,
    pages: &mut Pages,
    new_id: &mut dyn FnMut() -> String,
) -> Result<String, Refused> {
    let broken = |e: crate::Fault| wrong(&format!("What is on the clipboard can't be read: {e}."));
    let mut ids: HashMap<String, String> = HashMap::new();
    for piece in &clip.pieces {
        let mut all = Vec::new();
        ids_in(&parse(piece).map_err(broken)?, &mut all);
        for (_, id) in all {
            ids.entry(id).or_insert_with(&mut *new_id);
        }
    }
    // All units of a part that come along, since they get one reference together.
    let (mut parts, mut units, mut given) = (Parts::default(), HashMap::<(String, usize), Units>::new(), HashMap::<(String, usize), Vec<String>>::new());
    let first = to.sheets.first().and_then(|s| s.split('/').nth(1));
    for piece in clip.pieces.iter().filter(|p| name(p) == "symbol") {
        let list = parse(piece).map_err(broken)?;
        let Some(like) = reference_of(piece, &list) else { continue };
        let here = paths_of(&list).iter().any(|p| p.atom(1).is_some_and(|a| a.value().split('/').nth(1) == first));
        let new = Units::of(piece, &list, here);
        units.entry(parts.which(&like, &unit_of(&list))).and_modify(|u| u.units.extend(new.units.iter().cloned())).or_insert(new);
    }
    let mut parts = Parts::default();
    let mut lines = String::new();
    for piece in &clip.pieces {
        let list = parse(piece).map_err(broken)?;
        let (mut new, mut all, mut field) = (Changes::default(), Vec::new(), None);
        ids_in(&list, &mut all);
        all.iter().for_each(|(at, id)| new.set(at.clone(), quote(&ids[id])));
        members_in(&list, &ids, &mut new);
        match list.name() {
            "symbol" => {
                let (paths, unit) = (paths_of(&list), unit_of(&list));
                let like = reference_of(piece, &list).unwrap_or_else(|| "?".into());
                let key = parts.which(&like, &unit);
                let by = units.get(&key);
                let own = given.entry(key).or_insert_with(|| {
                    // Where else the sheet is used it is another part, which can have been there before.
                    let before = |sheet: &String| text_of(paths.iter().find(|p| p.atom(1).is_some_and(|a| a.value() == *sheet))?, "reference");
                    let other = |names: &mut Names, sheet| if let Some(r) = before(sheet) { names.free(&r, true, by) } else { names.free(&like, false, by) };
                    to.sheets
                        .iter()
                        .enumerate()
                        .map(|(n, sheet)| {
                            if n > 0 {
                                other(names, sheet)
                            } else if to.keep {
                                like.clone()
                            } else {
                                names.free(&like, true, by)
                            }
                        })
                        .collect()
                });
                let old = paths.iter().find(|p| text_of(p, "reference").as_deref() == Some(&like)).or(paths.first()).copied();
                let unit = if old.is_some_and(|o| o.get("unit").is_some()) { String::new() } else { format!(" (unit {unit})") };
                let text = instances(to.project, to.sheets, old, piece, |n| format!("(reference {}){unit}", quote(&own[n])), "reference");
                match list.get("instances") {
                    Some(i) => new.set(i.at.clone(), text),
                    None => new.set(list.at.end - 1..list.at.end - 1, text),
                }
                field = own.first().cloned();
            }
            "sheet" => {
                sheet_file(piece, to.file, project.files()).and_then(|child| not_inside(&child, to.file, project.files()))?;
                let text = instances(to.project, to.sheets, None, piece, |_| format!("(page {})", quote(&pages.next())), "page");
                match list.get("instances") {
                    Some(i) => new.set(i.at.clone(), text),
                    None => new.set(list.at.end - 1..list.at.end - 1, text),
                }
            }
            "footprint" => {
                let like = fields(piece).into_iter().find(|(n, _)| n == "Reference").map_or_else(String::new, |(_, v)| v);
                let own = if to.keep { like.clone() } else { names.free(&like, true, None) };
                // The symbol that it is for can only have one. Another one is for none.
                let path = text_of(&list, "path").filter(|p| own == like && symbols.contains(p.rsplit('/').next().unwrap_or(p)));
                if !path.is_some_and(|p| linked.insert(p)) {
                    list.lists().filter(|l| matches!(l.name(), "path" | "sheetname" | "sheetfile")).for_each(|l| new.set(l.at.clone(), ""));
                }
                field = Some(own);
            }
            "group" | "generated" if !list.get("members").is_some_and(|m| atoms(m).any(|a| ids.contains_key(&*a.value()))) => continue,
            _ => {}
        }
        let mut done = new.done(piece);
        if let Some(reference) = field {
            done = set_field(&done, "Reference", &reference).unwrap_or(done);
        }
        lines += &format!("\n\t{}", done.trim());
    }
    let (root, version) = if clip.kind == Kind::Board { ("kicad_pcb", clip.kind.version()) } else { ("kicad_sch", clip.kind.version()) };
    let library = clip.library.as_ref().map_or_else(String::new, |l| format!("\n\t{}", l.trim()));
    Ok(format!("({root}\n\t(version {version}){library}{lines}\n)\n"))
}

/// The numbers of the sheets.
struct Pages(HashSet<String>, u32);

impl Pages {
    fn of<'f>(files: impl Iterator<Item = (&'f Path, &'f File)>, project: &str) -> Self {
        let mut all = HashSet::new();
        for (_, file) in files.filter(|(_, f)| f.kind() == Kind::Sheet) {
            for list in file.pieces().iter().filter(|p| matches!(name(p), "sheet" | "sheet_instances")).filter_map(|p| parse(p).ok()) {
                let own = list.get("instances").into_iter().flat_map(|i| i.all("project")).filter(|p| p.atom(1).is_some_and(|a| a.value() == project)).flat_map(|p| p.all("path"));
                all.extend(own.chain(list.all("path")).filter_map(|p| text_of(p, "page")));
            }
        }
        Pages(all, 2)
    }

    fn next(&mut self) -> String {
        loop {
            let page = self.1.to_string();
            self.1 += 1;
            if self.0.insert(page.clone()) {
                return page;
            }
        }
    }
}

/// The file of a sheet that is drawn on another, if the project has it.
fn sheet_file<'f>(piece: &str, on: &Path, mut files: impl Iterator<Item = (&'f Path, &'f File)>) -> Result<PathBuf, Refused> {
    let all = fields(piece);
    let field = |names: [&str; 2]| all.iter().find(|(n, _)| names.contains(&n.as_str())).map(|(_, v)| v.as_str()).unwrap_or_default();
    let (title, file) = (field(["Sheetname", "Sheet name"]), field(["Sheetfile", "Sheet file"]));
    let mut path = PathBuf::new();
    for part in on.parent().unwrap_or(Path::new("")).join(file.replace('\\', "/")).components() {
        match part {
            Component::ParentDir => drop(path.pop()),
            Component::CurDir => {}
            other => path.push(other),
        }
    }
    files.find(|(p, _)| *p == path).map(|(p, _)| p.to_path_buf()).ok_or_else(|| wrong(&format!("The sheet {title} is in the file {file}, and this project has no such file.")))
}

/// Fails if a sheet has another one on it, also further down: a sheet can't be inside itself.
fn not_inside<'f>(sheet: &Path, other: &Path, files: impl Iterator<Item = (&'f Path, &'f File)>) -> Result<(), Refused> {
    let files: HashMap<&Path, &File> = files.collect();
    let (mut seen, mut left) = (HashSet::new(), vec![sheet.to_path_buf()]);
    while let Some(path) = left.pop() {
        if path == other {
            return Err(wrong("A sheet can't be on itself, also not further down."));
        }
        if seen.insert(path.clone())
            && let Some(file) = files.get(&*path)
        {
            left.extend(file.pieces().iter().filter(|p| name(p) == "sheet").filter_map(|p| sheet_file(p, &path, files.iter().map(|(p, f)| (*p, *f))).ok()));
        }
    }
    Ok(())
}

fn now(work: &Work, path: &Path) -> Result<File, Refused> {
    Ok(work.files().find(|(p, _)| *p == path).ok_or_else(|| Refused::NotOpen(path.into()))?.1.clone())
}

/// Puts what was prepared on a board or a sheet.
pub(crate) fn paste(work: &mut Work, path: &Path, text: &str, steps: &[Step]) -> Result<(), Refused> {
    let file = now(work, path)?;
    let from = File::read(file.kind(), text.into()).map_err(|e| wrong(&format!("What was to be pasted can't be used: {e}.")))?;
    let mut pieces: Vec<Text> = from.pieces().iter().filter(|p| rank(file.kind(), name(p)).is_some()).cloned().collect();
    // Its symbols come along, and the layers are those of the board.
    let here = On { copper: on(&file).copper, ..on(&from) };
    for piece in &mut pieces {
        // A group is where its members are.
        *piece = place(piece, &here, steps).map_err(Refused::Missing)?;
    }
    if file.kind() == Kind::Sheet {
        let renamed = merge(work, path, &file, &from)?;
        for piece in pieces.iter_mut().filter(|p| name(p) == "symbol") {
            let Ok(list) = parse(piece) else { continue };
            let Some(to) = symbol_of(&list).and_then(|s| renamed.get(&s)) else { continue };
            let mut new = Changes::default();
            let said = format!("(lib_name {})", quote(to));
            match (list.get("lib_name"), list.get("lib_id")) {
                (Some(l), _) => new.set(l.at.clone(), said),
                (None, Some(l)) => new.set(l.at.start..l.at.start, said),
                _ => continue,
            }
            let done = new.done(piece);
            *piece = done;
        }
    }
    add(work, path, &now(work, path)?, &pieces.iter().map(|p| p.to_string()).collect::<Vec<_>>())?;
    for piece in pieces.iter().filter(|p| name(p) == "sheet") {
        let (Ok(list), Some(id)) = (parse(piece), id_of(piece)) else { continue };
        let child = sheet_file(piece, path, work.files())?;
        not_inside(&child, path, work.files())?;
        for project in list.get("instances").into_iter().flat_map(|i| i.all("project")) {
            let Some(name) = project.atom(1).map(|a| a.value().into_owned()) else { continue };
            for above in project.all("path").filter_map(|p| p.atom(1)) {
                use_again(work, &child, &name, &format!("{}/{id}", above.value()))?;
            }
        }
    }
    Ok(())
}

/// Gives everything on a sheet a reference for one more place where it is used, and on those below it too.
fn use_again(work: &mut Work, path: &Path, project: &str, sheet: &str) -> Result<(), Refused> {
    let file = now(work, path)?;
    let (mut names, mut pages) = (Names::of(work.files(), Kind::Sheet, project, sheet), Pages::of(work.files(), project));
    let (mut parts, mut given, mut below) = (Parts::default(), HashMap::<(String, usize), String>::new(), Vec::new());
    for (at, piece) in file.pieces().iter().enumerate().filter(|(_, p)| matches!(name(p), "symbol" | "sheet")) {
        let Ok(list) = parse(piece) else { continue };
        let all = list.get("instances");
        let own = all.into_iter().flat_map(|i| i.all("project")).find(|p| p.atom(1).is_some_and(|a| a.value() == project));
        if own.is_some_and(|p| p.all("path").any(|p| p.atom(1).is_some_and(|a| a.value() == sheet))) {
            continue;
        }
        let says = if name(piece) == "sheet" {
            let id = id_of(piece).unwrap_or_default();
            below.push((sheet_file(piece, path, work.files())?, format!("{sheet}/{id}")));
            format!("(page {})", quote(&pages.next()))
        } else {
            let any = own.or_else(|| all?.lists().next()).and_then(|p| text_of(p.all("path").next()?, "reference"));
            let like = any.or_else(|| fields(piece).into_iter().find(|(n, _)| n == "Reference").map(|(_, v)| v)).unwrap_or_else(|| "?".into());
            let unit = unit_of(&list);
            let reference = given.entry(parts.which(&like, &unit)).or_insert_with(|| names.free(&like, false, None));
            format!("(reference {}) (unit {unit})", quote(reference))
        };
        let path_text = format!("(path {} {says})", quote(sheet));
        let mut new = Changes::default();
        let before_end = |l: &List| l.at.end - 1..l.at.end - 1;
        match (own, all) {
            (Some(p), _) => new.set(before_end(p), path_text),
            (None, Some(i)) => new.set(before_end(i), format!("(project {} {path_text})", quote(project))),
            (None, None) => new.set(before_end(&list), format!("(instances (project {} {path_text}))", quote(project))),
        }
        work.replace(path, at..at + 1, vec![new.done(piece)])?;
    }
    below.into_iter().try_for_each(|(path, sheet)| use_again(work, &path, project, &sheet))
}

/// Puts the symbols of the libraries that come along to those of the sheet. One that is another than the sheet's with the
/// same name gets a name of its own, as in KiCad. Gives the new names.
fn merge(work: &mut Work, path: &Path, file: &File, from: &File) -> Result<HashMap<String, String>, Refused> {
    let mut renamed = HashMap::new();
    let Some(source) = from.pieces().iter().find(|p| name(p) == "lib_symbols") else { return Ok(renamed) };
    let Some((at, library)) = file.pieces().iter().enumerate().find(|(_, p)| name(p) == "lib_symbols") else { return Err(wrong("The sheet has no place for its symbols.")) };
    let broken = |e: crate::Fault| wrong(&e.to_string());
    let (theirs, ours) = (parse(source).map_err(broken)?, parse(library).map_err(broken)?);
    let flat = |text: &str| tidy(text, 0).unwrap_or_default();
    let mut all: Vec<(String, String)> = ours.all("symbol").filter_map(|s| Some((s.atom(1)?.value().into_owned(), library[s.at.clone()].to_string()))).collect();
    let before = all.len();
    for symbol in theirs.all("symbol") {
        let Some(own) = symbol.atom(1).map(|a| a.value().into_owned()) else { continue };
        let text = &source[symbol.at.clone()];
        let short = own.rsplit(':').next().unwrap_or(&own).to_string();
        // Under its own name, or else under that with a number.
        for (to, text) in std::iter::once((own.clone(), text.to_string())).chain((1..).map(|n| (format!("{short}_{n}"), called(symbol, text, &short, &format!("{short}_{n}"))))) {
            let there = all.iter().find(|(n, _)| *n == to);
            if there.is_some_and(|(_, t)| flat(t) != flat(&text)) {
                continue;
            }
            if there.is_none() {
                all.push((to.clone(), text));
            }
            if to != own {
                renamed.insert(own, to);
            }
            break;
        }
    }
    if all.len() > before {
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let text = format!("(lib_symbols {})", all.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join(" "));
        work.replace(path, at..at + 1, vec![Text::from(format!("\n\t{}", tidy(&text, 1).map_err(broken)?))])?;
    }
    Ok(renamed)
}

/// A symbol of a library under another name. Its units have that in front of theirs.
fn called(symbol: &List, text: &str, old: &str, new: &str) -> String {
    let mut changes: Vec<_> = symbol.atom(1).map(|a| (a.range(), quote(new))).into_iter().collect();
    for unit in symbol.all("symbol").filter_map(|u| u.atom(1)) {
        if let Some(rest) = unit.value().strip_prefix(old) {
            changes.push((unit.range(), quote(&format!("{new}{rest}"))));
        }
    }
    let mut done = text.to_string();
    for (at, with) in changes.into_iter().rev() {
        done.replace_range(at.start - symbol.at.start..at.end - symbol.at.start, &with);
    }
    done
}
