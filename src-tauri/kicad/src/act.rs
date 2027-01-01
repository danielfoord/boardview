//! What can be done with the pieces of a board or a sheet.

use crate::clip::paste;
use crate::file::{File, Kind};
use crate::layout::tidy;
use crate::place::{Changes, On, Step, atoms, is_locked, millimetres, nanometres, place};
use crate::project::{Refused, Work};
use crate::sexpr::parse;
use crate::text::Text;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Act {
    Place {
        ids: Vec<String>,
        steps: Vec<Step>,
    },
    /// Gives a wire or another line other points, in millimetres.
    Points {
        id: String,
        points: Vec<[f64; 2]>,
    },
    /// Of tracks, wires and other lines, in millimetres. Nothing is as wide as the project says, on a sheet.
    Width {
        ids: Vec<String>,
        width: f64,
    },
    Remove {
        ids: Vec<String>,
    },
    /// New pieces, each as KiCad's text. They have to have an id.
    Add {
        pieces: Vec<String>,
    },
    /// What `prepare` made of what is on the clipboard.
    Paste {
        text: String,
        steps: Vec<Step>,
    },
}

/// In millimetres.
const WIDEST: f64 = 100.0;

/// The id of a piece. That of a rule area is with its outline.
pub(crate) fn id_of(piece: &str) -> Option<String> {
    let list = parse(piece).ok()?;
    let own = ["uuid", "tstamp", "id"].iter().find_map(|name| Some(list.get(name)?.atom(1)?.value().into_owned()));
    own.or_else(|| Some(list.get("polyline")?.get("uuid")?.atom(1)?.value().into_owned()))
}

pub(crate) fn name(piece: &str) -> &str {
    let list = piece.trim_start().trim_start_matches('(');
    &list[..list.find(|c: char| c.is_whitespace() || c == '(' || c == ')').unwrap_or(list.len())]
}

/// Where the pieces with the ids are. Only those whose text has one of them are read.
pub(crate) fn find(file: &File, ids: &[String]) -> Result<Vec<usize>, Refused> {
    let mut wanted: HashMap<&str, Option<usize>> = ids.iter().map(|id| (id.as_str(), None)).collect();
    // Most pieces are short. Their own id is the last thing in them, or in the third line of a footprint.
    for (at, piece) in file.pieces().iter().enumerate() {
        let quoted = |id: &str| wanted.contains_key(id);
        if piece.split('"').any(quoted)
            && let Some(own) = id_of(piece)
            && let Some(place) = wanted.get_mut(own.as_str())
        {
            place.get_or_insert(at);
        }
    }
    let mut found = Vec::with_capacity(wanted.len());
    for id in ids {
        found.push(wanted[id.as_str()].ok_or_else(|| Refused::Missing("Something that was to be changed is no longer there.".into()))?);
    }
    found.sort_unstable();
    found.dedup();
    Ok(found)
}

/// Does them one after the other. Everything, or nothing if one of them can't be done.
pub fn act(work: &mut Work, path: &Path, acts: &[Act]) -> Result<(), Refused> {
    for act in acts {
        let file = work.files().find(|(p, _)| *p == path).ok_or_else(|| Refused::NotOpen(path.into()))?.1.clone();
        match act {
            Act::Place { ids, steps } => {
                let mut found = find(&file, ids)?;
                free(&file, &found)?;
                found.extend(tuned(&file, ids).filter(|at| !found.contains(at)).collect::<Vec<_>>());
                let on = on(&file);
                for at in found {
                    let new = place(&file.pieces()[at], &on, steps).map_err(Refused::Missing)?;
                    work.replace(path, at..at + 1, vec![new])?;
                }
            }
            Act::Points { id, points } => {
                let at = find(&file, std::slice::from_ref(id))?[0];
                free(&file, &[at])?;
                let piece = &file.pieces()[at];
                let list = parse(piece).map_err(|e| Refused::Missing(e.to_string()))?;
                let pts = list.get("pts").ok_or_else(|| Refused::Missing("It has no points.".into()))?;
                let mut new = Changes::default();
                let all = points.iter().map(|p| nanometres(*p).map(millimetres)).map(|[x, y]| format!("(xy {x} {y})"));
                new.set(pts.at.clone(), format!("(pts {})", all.collect::<Vec<_>>().join(" ")));
                work.replace(path, at..at + 1, vec![new.done(piece)])?;
            }
            Act::Width { ids, width } => {
                let found = find(&file, ids)?;
                free(&file, &found)?;
                for at in found {
                    let piece = &file.pieces()[at];
                    let list = parse(piece).map_err(|e| Refused::Missing(e.to_string()))?;
                    let track = list.get("width");
                    let old = track.or_else(|| list.get("stroke")?.get("width")).and_then(|w| w.atom(1)).ok_or_else(|| Refused::Missing("It has no width.".into()))?;
                    if !(*width >= 0.0 && *width <= WIDEST) || (track.is_some() && *width == 0.0) {
                        return Err(Refused::Missing("It can't be that wide.".into()));
                    }
                    let [new, _] = nanometres([*width, 0.0]).map(millimetres);
                    if old.text != new {
                        let of = old.range();
                        work.replace(path, at..at + 1, vec![Text::from([&piece[..of.start], &new, &piece[of.end..]].concat())])?;
                    }
                }
            }
            Act::Remove { ids } => remove(work, path, &file, ids)?,
            Act::Add { pieces } => add(work, path, &file, pieces)?,
            Act::Paste { text, steps } => paste(work, path, text, steps)?,
        }
    }
    Ok(())
}

/// Where the lists are that say how the length of these tracks is tuned. They go where the tracks go.
fn tuned<'a>(file: &'a File, ids: &'a [String]) -> impl Iterator<Item = usize> + 'a {
    let all = move |piece: &str| parse(piece).is_ok_and(|l| l.get("members").is_some_and(|m| atoms(m).all(|a| ids.iter().any(|id| *id == a.value()))));
    file.pieces().iter().enumerate().filter(move |(_, p)| name(p) == "generated" && all(p)).map(|(at, _)| at)
}

/// What is in locked groups.
fn locked_members(file: &File) -> HashSet<String> {
    let groups = file.pieces().iter().filter(|p| name(p) == "group" && is_locked(p));
    groups.filter_map(|g| Some(atoms(parse(g).ok()?.get("members")?).map(|a| a.value().into_owned()).collect::<Vec<_>>())).flatten().collect()
}

/// Fails if one of them is locked. The page leaves those out and says so.
fn free(file: &File, at: &[usize]) -> Result<(), Refused> {
    let members = locked_members(file);
    let locked = |piece: &str| is_locked(piece) || (!members.is_empty() && id_of(piece).is_some_and(|id| members.contains(&id)));
    match at.iter().filter(|n| locked(&file.pieces()[**n])).count() {
        0 => Ok(()),
        1 => Err(Refused::Missing("It is locked.".into())),
        n => Err(Refused::Missing(format!("{n} of them are locked."))),
    }
}

pub(crate) fn on(file: &File) -> On<'_> {
    let list = |wanted: &str| parse(file.pieces().iter().find(|p| name(p) == wanted)?).ok();
    let copper = list("layers").map_or(2, |l| l.lists().filter(|l| l.atom(1).is_some_and(|a| a.value().ends_with(".Cu"))).count());
    On { kind: file.kind(), copper, library: list("lib_symbols") }
}

pub(crate) fn remove(work: &mut Work, path: &Path, file: &File, ids: &[String]) -> Result<(), Refused> {
    let found = find(file, ids)?;
    free(file, &found)?;
    let mut gone: HashSet<String> = ids.iter().cloned().collect();
    let mut now: Vec<Option<Text>> = file.pieces().iter().cloned().map(Some).collect();
    found.iter().for_each(|at| now[*at] = None);
    // A group loses them, and goes when it has nothing left. It can be in another one. A track with its length tuned is
    // one too.
    loop {
        let before = gone.len();
        for piece in now.iter_mut() {
            let Some(group) = piece.as_ref().filter(|p| matches!(name(p), "group" | "generated") && p.split('"').any(|w| gone.contains(w))) else { continue };
            let Ok(list) = parse(group) else { continue };
            let Some(members) = list.get("members") else { continue };
            let left: Vec<&str> = atoms(members).filter(|a| !gone.contains(&*a.value())).map(|a| a.text).collect();
            if left.is_empty() {
                gone.extend(id_of(group));
                *piece = None;
                continue;
            }
            let mut new = Changes::default();
            new.set(members.at.clone(), format!("(members {})", left.join(" ")));
            *piece = Some(new.done(group));
        }
        if gone.len() == before {
            break;
        }
    }
    if file.kind() == Kind::Sheet {
        unused_symbols(&mut now);
    }
    write(work, path, file, now)
}

/// A sheet has a copy of each symbol from the libraries that is on it, and KiCad takes out those that no longer are.
fn unused_symbols(pieces: &mut [Option<Text>]) {
    let used: HashSet<String> = pieces
        .iter()
        .flatten()
        .filter(|p| name(p) == "symbol")
        .filter_map(|p| {
            let list = parse(p).ok()?;
            Some(list.get("lib_name").or(list.get("lib_id"))?.atom(1)?.value().into_owned())
        })
        .collect();
    let Some(library) = pieces.iter_mut().find(|p| p.as_ref().is_some_and(|p| name(p) == "lib_symbols")) else { return };
    let old = library.clone().expect("it was found");
    let Ok(list) = parse(&old) else { return };
    let mut new = Changes::default();
    for symbol in list.all("symbol").filter(|s| s.atom(1).is_some_and(|a| !used.contains(&*a.value()))) {
        new.set(symbol.at.clone(), "");
    }
    *library = Some(new.done(&old));
}

/// Puts what has changed in the place of what was there, one edit for each run of it.
fn write(work: &mut Work, path: &Path, file: &File, now: Vec<Option<Text>>) -> Result<(), Refused> {
    let mut end = now.len();
    while end > 0 {
        let same = |n: usize| now[n].as_ref() == Some(&file.pieces()[n]);
        if same(end - 1) {
            end -= 1;
            continue;
        }
        let start = (0..end).rev().take_while(|n| !same(*n)).last().expect("the last one has changed");
        work.replace(path, start..end, now[start..end].iter().flatten().cloned().collect())?;
        end = start;
    }
    Ok(())
}

/// KiCad sorts what is on a sheet by what it is, and then by its id.
const SHEET: [&[&str]; 17] = [
    &["bezier", "rectangle", "circle", "arc", "polyline"],
    &["text"],
    &["text_box"],
    &["image"],
    &["table"],
    &["junction"],
    &["no_connect"],
    &["bus_entry"],
    &["wire", "bus"],
    &["label"],
    &["global_label"],
    &["hierarchical_label"],
    &["rule_area"],
    &["netclass_flag", "directive_label"],
    &["symbol"],
    &["sheet"],
    &["group"],
];
/// What a board has before the things on it that they can't be read without.
pub(crate) const BOARD_HEAD: [&str; 6] = ["version", "generator", "generator_version", "general", "paper", "layers"];
/// On a board the order within a kind is by place and layer, which KiCad sorts out itself.
const BOARD: [&[&str]; 9] = [
    &["footprint"],
    &["gr_line", "gr_rect", "gr_arc", "gr_circle", "gr_poly", "gr_curve", "image"],
    &["gr_text"],
    &["gr_text_box"],
    &["table"],
    &["dimension", "target", "point", "barcode"],
    &["segment", "arc", "via"],
    &["zone"],
    &["group", "generated"],
];

pub(crate) fn rank(kind: Kind, name: &str) -> Option<usize> {
    let all: &[&[&str]] = if kind == Kind::Sheet { &SHEET } else { &BOARD };
    all.iter().position(|names| names.contains(&name))
}

pub(crate) fn add(work: &mut Work, path: &Path, file: &File, pieces: &[String]) -> Result<(), Refused> {
    let kind = file.kind();
    let wrong = |why: &str| Refused::Missing(format!("What was to be added can't be used: {why}."));
    let mut new = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let text = tidy(piece.trim(), 1).map_err(|e| wrong(&e.to_string()))?;
        let rank = rank(kind, name(&text)).ok_or_else(|| wrong(&format!("it is a {}", name(&text))))?;
        new.push((rank, id_of(&text).ok_or_else(|| wrong("it has no id"))?, Text::from(format!("\n\t{text}"))));
    }
    new.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    // From the end, so that the places before stay.
    for (own, id, piece) in new.into_iter().rev() {
        let after = |p: &Text| rank(kind, name(p)).is_some_and(|r| r < own || (r == own && (kind != Kind::Sheet || id_of(p).is_some_and(|i| i < id))));
        let pieces = file.pieces();
        let last = pieces.iter().rposition(after);
        // Before the first thing, when there is nothing that comes before it.
        let at = last.map_or_else(
            || {
                pieces
                    .iter()
                    .position(|p| rank(kind, name(p)).is_some())
                    .unwrap_or_else(|| pieces.iter().rposition(|p| !matches!(name(p), "sheet_instances" | "embedded_fonts" | "embedded_files")).map_or(0, |n| n + 1))
            },
            |n| n + 1,
        );
        work.replace(path, at..at, vec![piece])?;
    }
    Ok(())
}
