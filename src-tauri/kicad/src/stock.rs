//! Puts a symbol that was edited where it belongs: into its library, or among the symbols that the sheets have with them.

use crate::act::name as kind_of;
use crate::clip::{called, symbol_of};
use crate::file::{File, Kind};
use crate::footprint::Pattern;
use crate::layout::{quote, tidy};
use crate::part::{can_use, with_ids};
use crate::place::Changes;
use crate::project::{Project, Refused, Work};
use crate::sexpr::{List, parse};
use crate::sheets::text_of;
use crate::symbol::{Draft, wrong_part_name};
use crate::table::beginning;
use crate::text::Text;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn wrong(why: impl Into<String>) -> Refused {
    Refused::Missing(why.into())
}
fn broken(e: crate::Fault) -> Refused {
    wrong(format!("The symbol can't be read: {e}."))
}

fn symbols(file: &File) -> impl Iterator<Item = (usize, String, &Text)> {
    file.pieces().iter().enumerate().filter(|(_, p)| kind_of(p) == "symbol").filter_map(|(n, p)| Some((n, parse(p).ok()?.atom(1)?.value().into_owned(), p)))
}
fn like(piece: &str) -> Option<String> {
    text_of(&parse(piece).ok()?, "extends")
}

/// How many symbols there are above one that is drawn as `of`.
fn deep(all: &[(usize, String, Option<String>)], of: Option<&str>) -> usize {
    let above = std::iter::successors(of, |name| all.iter().find(|(_, n, _)| n == name)?.2.as_deref());
    above.take(20).count()
}

fn open<'w>(work: &'w Work, path: &Path) -> Result<&'w File, Refused> {
    let file = work.files().find(|(p, _)| *p == path).ok_or_else(|| Refused::NotOpen(path.into()))?.1;
    can_use(file)?;
    Ok(file)
}

/// Puts a symbol into its library, which has to be open. `was` is what it was called there, if it takes the place of one.
/// KiCad has them in the order of their names, and those that are drawn as others last. Those that are drawn as it stay so under its new name.
pub fn put_symbol(work: &mut Work, path: &Path, was: Option<&str>, draft: &Draft) -> Result<(), Refused> {
    let name = &draft.name;
    if let Some(why) = wrong_part_name(name).filter(|_| was != Some(name)) {
        return Err(wrong(why));
    }
    let file = open(work, path)?.clone();
    let all: Vec<_> = symbols(&file).collect();
    let at = |name: &str| all.iter().find(|(_, n, _)| n == name).map(|(n, ..)| *n);
    if was != Some(name) && at(name).is_some() {
        return Err(wrong(format!("There is a symbol called {name} in that library already.")));
    }
    let mut above = draft.like.clone();
    for _ in 0..=all.len() {
        let Some(base) = above else { break };
        if base == *name || Some(&*base) == was {
            return Err(wrong("A symbol can't be drawn as itself."));
        }
        let (.., piece) = all.iter().find(|(_, n, _)| *n == base).ok_or_else(|| wrong(format!("There is no symbol {base} in that library to draw it as.")))?;
        above = like(piece);
    }
    let text = draft.text()?;
    if let Some(n) = was.and_then(at) {
        if was == Some(name) {
            return work.replace(path, n..n + 1, vec![text]);
        }
        for (k, _, piece) in all.iter().filter(|(.., p)| like(p).as_deref() == was) {
            let list = parse(piece).map_err(broken)?;
            let mut new = Changes::default();
            new.set(list.get("extends").expect("it has one").at.clone(), format!("(extends {})", quote(name)));
            work.replace(path, *k..k + 1, vec![new.done(piece)])?;
        }
        work.replace(path, n..n + 1, vec![])?;
    }
    if file.pieces().is_empty() {
        work.replace(path, 0..0, beginning(Kind::Symbols, ""))?;
    }
    let file = open(work, path)?;
    // Those that are drawn as others come after all that aren't. In a library that is in no order, it goes after the last one that it follows.
    let all: Vec<_> = symbols(file).map(|(n, name, p)| (n, name, like(p))).collect();
    let own = (deep(&all, draft.like.as_deref()), name);
    let n = all.iter().rfind(|(_, n, l)| (deep(&all, l.as_deref()), n) < own).map_or_else(|| all.first().map_or(file.pieces().len(), |(n, ..)| *n), |(n, ..)| n + 1);
    work.replace(path, n..n, vec![text])
}

/// Puts a footprint into the folder of its library, where it has a file of its own. Those of its name and of `was`, what it was
/// called there, have to be open.
pub fn put_footprint(work: &mut Work, library: &Path, was: Option<&str>, draft: &Pattern, new_id: &mut impl FnMut() -> String) -> Result<(), Refused> {
    let name = &draft.name;
    if let Some(why) = wrong_part_name(name).filter(|_| was != Some(name)) {
        return Err(wrong(why));
    }
    let path = footprint_file(library, name);
    if was != Some(name) && !open(work, &path)?.pieces().is_empty() {
        return Err(wrong(format!("There is a footprint called {name} in that library already.")));
    }
    // KiCad has these on every footprint.
    let mut draft = draft.clone();
    for name in ["Datasheet", "Description"] {
        if !draft.fields.iter().any(|f| f.name == name) {
            draft.fields.extend(Pattern::new("").fields.into_iter().filter(|f| f.name == name));
        }
    }
    let text = with_ids(&draft.text()?, new_id).map_err(broken)?;
    let pieces = File::read(Kind::Footprint, text).map_err(broken)?.pieces().to_vec();
    let all = open(work, &path)?.pieces().len();
    work.replace(&path, 0..all, pieces)?;
    was.filter(|was| was != name).map_or(Ok(()), |was| remove_footprint(work, library, was))
}

pub fn footprint_file(library: &Path, name: &str) -> PathBuf {
    library.join(format!("{name}.kicad_mod"))
}

/// A file with nothing in it is taken away when it is saved.
pub fn remove_footprint(work: &mut Work, library: &Path, name: &str) -> Result<(), Refused> {
    let path = footprint_file(library, name);
    let all = open(work, &path)?.pieces().len();
    work.replace(&path, 0..all, vec![])
}

/// Takes a symbol out of its library, unless another one is drawn as it.
pub fn remove_symbol(work: &mut Work, path: &Path, name: &str) -> Result<(), Refused> {
    let file = open(work, path)?;
    let children: Vec<_> = symbols(file).filter(|(.., p)| like(p).as_deref() == Some(name)).map(|(_, n, _)| n).collect();
    if let Some(first) = children.first() {
        let more = if children.len() > 1 { format!(" and {} more are", children.len() - 1) } else { " is".into() };
        return Err(wrong(format!("{first}{more} drawn as it.")));
    }
    let n = symbols(file).find(|(_, n, _)| n == name).ok_or_else(|| wrong(format!("There is no {name} in that library any more.")))?.0;
    work.replace(path, n..n + 1, vec![])
}

fn same(a: &List, text_a: &str, b: &str) -> bool {
    let short = |s: &str| s.rsplit(':').next().unwrap_or(s).to_string();
    let Ok(other) = parse(b) else { return false };
    let (Some(x), Some(y)) = (a.atom(1), other.atom(1)) else { return false };
    let named = called(a, &text_a[a.at.clone()], &short(&x.value()), &short(&y.value()));
    let plain = |t: &str| tidy(t, 0).unwrap_or_default();
    let own = quote(&short(&y.value()));
    let mut b = b.to_string();
    b.replace_range(y.range(), &own);
    plain(&named) == plain(&b)
}

/// The copy of its library's symbol that a symbol on a sheet is drawn as: its name among those of the sheet, and its text.
pub fn copy_of(project: &Project, sheet: &Path, id: &str) -> Option<(String, String)> {
    let file = project.file(sheet)?;
    let is = |p: &&Text| kind_of(p) == "symbol" && p.contains(id) && parse(p).is_ok_and(|l| text_of(&l, "uuid").as_deref() == Some(id));
    let key = symbol_of(&parse(file.pieces().iter().find(is)?).ok()?)?;
    let library = file.pieces().iter().find(|p| kind_of(p) == "lib_symbols")?;
    let list = parse(library).ok()?;
    let found = list.all("symbol").find(|s| s.atom(1).is_some_and(|a| a.value() == key))?;
    Some((key, library[found.at.clone()].to_string()))
}

/// Which one of which library a symbol on a sheet says that it is.
pub fn library_of(project: &Project, sheet: &Path, id: &str) -> Option<String> {
    let of = |p: &Text| parse(p).ok().filter(|l| text_of(l, "uuid").as_deref() == Some(id)).and_then(|l| text_of(&l, "lib_id"));
    project.file(sheet)?.pieces().iter().filter(|p| kind_of(p) == "symbol" && p.contains(id)).find_map(of)
}

/// The symbols of all sheets that are drawn as this copy, by their files and where they are in there. With the name of the copy.
fn drawn_as<'f>(files: impl Iterator<Item = (&'f Path, &'f File)>, copy: &str) -> Vec<(PathBuf, String, Vec<usize>)> {
    let mut all = Vec::new();
    for (path, file) in files.filter(|(_, f)| f.kind() == Kind::Sheet) {
        let Some(library) = file.pieces().iter().find(|p| kind_of(p) == "lib_symbols") else { continue };
        let Ok(list) = parse(library) else { continue };
        for key in list.all("symbol").filter(|s| same(s, library, copy)).filter_map(|s| Some(s.atom(1)?.value().into_owned())) {
            let used = |p: &Text| kind_of(p) == "symbol" && parse(p).is_ok_and(|l| symbol_of(&l).as_deref() == Some(&key));
            all.push((path.to_path_buf(), key.clone(), file.pieces().iter().enumerate().filter(|(_, p)| used(p)).map(|(n, _)| n).collect()));
        }
    }
    all
}

/// How many symbols in the schematic are drawn as this copy.
pub fn count_of(project: &Project, copy: &str) -> usize {
    drawn_as(project.files(), copy).iter().map(|(.., at)| at.len()).sum()
}

/// The numbers of its pins, as a symbol on a sheet has them: those of all units. The second way to draw it has the same again.
pub(crate) fn pins_of(copy: &List) -> Vec<String> {
    let first = |u: &&List| !matches!(u.atom(1).map(|a| a.value()).unwrap_or_default().rsplit('_').next(), Some(style) if style != "0" && style != "1");
    copy.all("symbol").filter(first).flat_map(|u| u.all("pin")).map(|p| text_of(p, "number").unwrap_or_default()).collect()
}

/// The symbol with the pins that its copy has now. Those with a number that it had before stay as they are.
pub(crate) fn with_pins(piece: &Text, numbers: &[String], new_id: &mut dyn FnMut() -> String) -> Result<Text, Refused> {
    let list = parse(piece).map_err(broken)?;
    let mut before: HashMap<String, Vec<String>> = HashMap::new();
    let old: Vec<_> = list.all("pin").collect();
    for p in old.iter().rev() {
        before.entry(p.atom(1).map(|a| a.value().into_owned()).unwrap_or_default()).or_default().push(piece[p.at.clone()].to_string());
    }
    let (mut had, mut has): (Vec<_>, Vec<_>) = (old.iter().filter_map(|p| Some(p.atom(1)?.value().into_owned())).collect(), numbers.to_vec());
    had.sort();
    has.sort();
    if had == has {
        return Ok(piece.clone());
    }
    let all: String = numbers
        .iter()
        .map(|n| before.get_mut(n).and_then(Vec::pop).unwrap_or_else(|| format!("(pin {} (uuid {}))", quote(n), quote(&new_id()))))
        .map(|p| format!(" {p}"))
        .collect();
    let end = list.get("instances").map_or(list.at.end - 1, |i| i.at.start);
    let mut new = Changes::default();
    new.set(old.first().map_or(end..end, |p| p.at.clone()), format!("{all} "));
    old.iter().skip(1).for_each(|p| new.set(p.at.clone(), ""));
    Ok(new.done(piece))
}

/// The copies of symbols that a sheet has, by what they are called there.
pub(crate) struct Shelf(Vec<(String, String)>);

impl Shelf {
    pub fn read(library: &Text, without: &[String]) -> Result<Self, Refused> {
        let list = parse(library).map_err(broken)?;
        let named = list.all("symbol").filter_map(|s| Some((s.atom(1)?.value().into_owned(), library[s.at.clone()].to_string())));
        Ok(Shelf(named.filter(|(name, _)| !without.contains(name)).collect()))
    }

    /// One more, a whole symbol that is to be called `wanted`. Another one can have that name already. It gets one with a number then, as in
    /// KiCad. Gives its name.
    pub fn put(&mut self, text: &str, wanted: &str) -> Result<String, Refused> {
        let new = parse(text).map_err(broken)?;
        let short = new.atom(1).map(|a| a.value().rsplit(':').next().unwrap_or_default().to_string()).unwrap_or_default();
        let named = |to: &str| {
            let end = to.rsplit(':').next().unwrap_or(to);
            let text = called(&new, &text[new.at.clone()], &short, end);
            // Only its units have the short name.
            if end == to { text } else { text.replacen(&quote(end), &quote(to), 1) }
        };
        let flat = |t: &str| tidy(t, 0).unwrap_or_default();
        for to in std::iter::once(wanted.to_string()).chain((1..).map(|n| format!("{short}_{n}"))) {
            let drawn = named(&to);
            match self.0.iter().find(|(name, _)| *name == to) {
                None => self.0.push((to.clone(), drawn)),
                Some((_, other)) if flat(other) == flat(&drawn) => {}
                Some(_) => continue,
            }
            return Ok(to);
        }
        unreachable!("there is always another number")
    }

    pub fn text(mut self) -> Result<Text, Refused> {
        self.0.sort_by(|a, b| a.0.cmp(&b.0));
        let text = format!("(lib_symbols {})", self.0.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join(" "));
        Ok(Text::from(format!("\n\t{}", tidy(&text, 1).map_err(broken)?)))
    }
}

/// The symbol on a sheet as one of the library `id`, drawn as the copy that is called `to`.
pub(crate) fn drawn_by(piece: &Text, id: &str, to: &str) -> Result<Text, Refused> {
    let list = parse(piece).map_err(broken)?;
    let mut change = Changes::default();
    let (says, named) = (format!("(lib_id {})", quote(id)), if to == id { String::new() } else { format!("(lib_name {}) ", quote(to)) });
    let Some(l) = list.get("lib_id") else { return Ok(piece.clone()) };
    match list.get("lib_name") {
        Some(old) => {
            change.set(old.at.clone(), named);
            change.set(l.at.clone(), says);
        }
        None => change.set(l.at.clone(), named + &says),
    }
    Ok(change.done(piece))
}

/// How many units a symbol has.
pub(crate) fn units_of(symbol: &List) -> usize {
    symbol.all("symbol").filter_map(|u| u.atom(1)?.value().rsplit('_').nth(1)?.parse::<usize>().ok()).max().unwrap_or(1).max(1)
}

/// Draws every symbol in the schematic that is drawn as `copy` as this one. With `library` they are from there from now on, under
/// the name that it has there. Gives how many there are.
pub fn redraw(work: &mut Work, copy: &str, draft: &Draft, library: Option<&str>, new_id: &mut dyn FnMut() -> String) -> Result<usize, Refused> {
    let text = draft.text()?;
    let new = parse(&text).map_err(broken)?;
    let (own, short) = (draft.name.clone(), draft.name.rsplit(':').next().unwrap_or_default().to_string());
    let numbers = pins_of(&new);
    let units = units_of(&new);
    let mut count = 0;
    for (path, key, at) in drawn_as(work.files(), copy) {
        let file = open(work, &path)?.clone();
        let (n, library_piece) = file.pieces().iter().enumerate().find(|(_, p)| kind_of(p) == "lib_symbols").expect("it was found");
        let id = library.map(|l| format!("{l}:{short}"));
        let mut shelf = Shelf::read(library_piece, std::slice::from_ref(&key))?;
        let to = shelf.put(&text, id.as_deref().unwrap_or(&key))?;
        work.replace(&path, n..n + 1, vec![shelf.text()?])?;
        for at in at {
            let piece = with_pins(&file.pieces()[at], &numbers, new_id)?;
            let list = parse(&piece).map_err(broken)?;
            if text_of(&list, "unit").and_then(|u| u.parse().ok()).unwrap_or(1) > units {
                let name = crate::field::fields(&piece).into_iter().find(|(n, _)| n == "Reference").map(|(_, v)| v).unwrap_or_default();
                return Err(wrong(format!("{name} on a sheet is a unit that {own} no longer has.")));
            }
            let done = drawn_by(&piece, &id.clone().or_else(|| text_of(&list, "lib_id")).unwrap_or_default(), &to)?;
            count += 1;
            if done != file.pieces()[at] {
                work.replace(&path, at..at + 1, vec![done])?;
            }
        }
    }
    Ok(count)
}
