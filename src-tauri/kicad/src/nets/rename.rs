//! Another name for a net, everywhere it is used. No pin gets on another net by that, or the name isn't changed.

use super::{Drawn, Named, Net, Says, aliases, nets, plain};
use crate::act::name;
use crate::bus::{Aliases, members};
use crate::field::set_field;
use crate::file::{File, Kind};
use crate::layout::quote;
use crate::place::Changes;
use crate::project::{Refused, Work};
use crate::sexpr::{List, parse};
use crate::sheets::{sheet_file, text_of};
use crate::text::Text;
use crate::tree::{set_setting, title, tree};
use serde::Serialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// What a new name changes.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Renamed {
    pub was: String,
    pub now: String,
    /// Each place where it is named. One in a file that is used twice is there twice.
    pub changes: Vec<Named>,
    /// Other names that the net has and keeps.
    pub stay: Vec<Named>,
    /// All nets that are called otherwise then, such as those of each place where a sheet is used.
    pub nets: Vec<(String, String)>,
    /// How many things on the board get the new name.
    pub on_board: usize,
    pub rules: Vec<Rule>,
}

/// What the project's settings say about the net by its name.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Rule {
    /// A name, or several with `*`.
    pub pattern: String,
    pub class: String,
    /// The pattern that it has then. None for one that counts for several nets, and no longer for this one.
    pub now: Option<String>,
}

fn no<T>(why: impl Into<String>) -> Result<T, Refused> {
    Err(Refused::Missing(why.into()))
}
/// As the user sees it.
fn shown(text: &str) -> String {
    text.replace("{slash}", "/")
}

/// The name as KiCad writes it in a label, if a net can have it.
fn checked(to: &str, aliases: &Aliases) -> Result<String, Refused> {
    let to = to.trim();
    if to.is_empty() {
        return no("A net has to have a name.");
    }
    if to.contains(char::is_control) || to.contains('"') {
        return no("A name is one line, without quotes.");
    }
    if to.contains("${") {
        return no("The name of a net can't have a variable in it here.");
    }
    if members(to, aliases).is_some() {
        return no(format!("{to} is the name of a bus."));
    }
    Ok(plain(to))
}

/// Where a name is to be changed.
#[derive(Default)]
struct Where {
    /// The labels and supplies that are connected by their name on a sheet, by its file.
    on: BTreeSet<PathBuf>,
    /// The pins of a sheet, wherever that is drawn on another, by its file.
    pins_of: BTreeSet<PathBuf>,
    everywhere: bool,
}

/// Gives a net another name. `text` is the one of its names that is changed: that of a label, without the sheets before it.
pub fn rename_net(work: &mut Work, project: &Path, net: &str, text: Option<&str>, to: &str) -> Result<Renamed, Refused> {
    let before = nets(project, work.files());
    let Some(own) = before.iter().find(|n| n.name == net) else { return no(format!("There is no net {} any more.", shown(net))) };
    // A file that no sheet uses has nothing to do with it.
    let used: HashSet<PathBuf> = tree(project, work.files()).into_iter().map(|s| s.file).collect();
    let sheets: Vec<(PathBuf, File)> = work.files().filter(|(p, _)| used.contains(*p)).map(|(p, f)| (p.into(), f.clone())).collect();
    let drawn: HashMap<&Path, Drawn> = sheets.iter().map(|(p, f)| (&**p, Drawn::read(p, f))).collect();
    let aliases = aliases(work.files().find(|(p, _)| *p == project).map(|(_, f)| f), drawn.values());
    let text = match text {
        Some(text) => plain(text),
        None => match own.said.iter().rev().find(|s| s.net == own.name) {
            Some(said) => said.text.clone(),
            None if own.said.is_empty() => return no(format!("{} has no name of its own. Put a label on it first.", shown(net))),
            None => return no(format!("{} has its name from a bus. Change the name of that.", shown(net))),
        },
    };
    let to = checked(to, &aliases)?;
    if !own.said.iter().any(|s| s.text == text) {
        return no(format!("{} isn't called {} any more.", shown(net), shown(&text)));
    }
    let whereabouts = all_places(own, &text, &sheets, &drawn)?;
    for (path, sheet) in &drawn {
        if !whereabouts.everywhere && !whereabouts.on.contains(*path) {
            continue;
        }
        for bus in sheet.labels.iter().map(|l| &l.text).chain(sheet.pins.iter().map(|p| &p.text)) {
            let Some(all) = members(bus, &aliases) else { continue };
            for name in [&text, &to] {
                if all.iter().any(|(_, m)| m == name) {
                    return no(format!("{} is in the bus {} on {}.", shown(name), shown(bus), file_name(path)));
                }
            }
        }
    }
    if text != to {
        change_all(work, &sheets, &whereabouts, &text, &to)?;
    }
    let after = nets(project, work.files());
    let pairs = same_nets(&before, &after)?;
    let names: Vec<(String, String)> = pairs.into_iter().filter(|(a, b)| a != b).collect();
    let on_board = rename_on_board(work, &names)?;
    let rules = rename_in_settings(work, project, &names)?;
    let is_changed = |s: &&Named| s.text == text && s.part.is_none() && whereabouts.has(s, &sheets);
    let changes = before.iter().flat_map(|n| &n.said).filter(is_changed).cloned().collect();
    let stay = own.said.iter().filter(|s| !is_changed(s)).cloned().collect();
    let now = names.iter().find(|(a, _)| a == net).map_or(net, |(_, b)| b).to_string();
    Ok(Renamed { was: net.into(), now, changes, stay, nets: names, on_board, rules })
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into()
}

impl Where {
    fn has(&self, said: &Named, sheets: &[(PathBuf, File)]) -> bool {
        match said.kind {
            Says::Global | Says::Power => self.everywhere,
            Says::Label | Says::Above | Says::Supply => self.on.contains(&said.file),
            Says::SheetPin => {
                let file = sheets.iter().find(|(p, _)| *p == said.file).map(|(_, f)| f);
                let piece = file.and_then(|f| f.pieces().iter().find(|p| name(p) == "sheet" && p.contains(&quote(&said.id))));
                piece.and_then(|p| sheet_file(p, &said.file, sheets.iter().map(|(p, f)| (&**p, f))).ok()).is_some_and(|f| self.pins_of.contains(&f))
            }
        }
    }
}

/// From the names that a net has to all that have to have the same one: a label for the sheet above and the pins of the
/// sheet belong together, also where the sheet is used once more.
fn all_places(own: &Net, text: &str, sheets: &[(PathBuf, File)], drawn: &HashMap<&Path, Drawn>) -> Result<Where, Refused> {
    let mut all = Where::default();
    for said in own.said.iter().filter(|s| s.text == text) {
        if let Some(part) = &said.part {
            return no(format!("{part} has a pin that is always connected to {}, so that this name has to stay.", shown(text)));
        }
        match said.kind {
            Says::Global | Says::Power => all.everywhere = true,
            Says::Label | Says::Above | Says::Supply => drop(all.on.insert(said.file.clone())),
            Says::SheetPin => {
                let (_, file) = sheets.iter().find(|(p, _)| *p == said.file).expect("it was read from there");
                let piece = file.pieces().iter().find(|p| name(p) == "sheet" && p.contains(&quote(&said.id))).expect("it was read from there");
                all.pins_of.insert(sheet_file(piece, &said.file, sheets.iter().map(|(p, f)| (&**p, f)))?);
            }
        }
    }
    loop {
        let was = (all.on.len(), all.pins_of.len(), all.everywhere);
        for (path, sheet) in drawn {
            let has = |is: &dyn Fn(Says) -> bool| {
                sheet.labels.iter().any(|l| l.text == text && is(l.kind)) || sheet.symbols.iter().any(|s| s.value == text && s.is_supply().is_some_and(is))
            };
            if all.on.contains(*path) && has(&|k| k == Says::Above) {
                all.pins_of.insert(path.to_path_buf());
            }
            if all.pins_of.contains(*path) && has(&|k| k == Says::Above) {
                all.on.insert(path.to_path_buf());
            }
            // On one sheet those for the project are connected with the others too.
            if has(&|k| k >= Says::Power) && (all.everywhere || all.on.contains(*path)) {
                all.everywhere = true;
                all.on.insert(path.to_path_buf());
            }
        }
        if was == (all.on.len(), all.pins_of.len(), all.everywhere) {
            return Ok(all);
        }
    }
}

fn change_all(work: &mut Work, sheets: &[(PathBuf, File)], places: &Where, text: &str, to: &str) -> Result<(), Refused> {
    let broken = |e: crate::Fault| Refused::Missing(e.to_string());
    for (path, file) in sheets {
        let on = places.on.contains(path);
        for (at, piece) in file.pieces().iter().enumerate() {
            let kind = name(piece);
            let now: Text = match kind {
                "label" | "hierarchical_label" if on => with_text(piece, text, to).map_err(broken)?,
                "global_label" if places.everywhere => with_text(piece, text, to).map_err(broken)?,
                "symbol" if on || places.everywhere => match supply(piece, file) {
                    Some(says) if (says == Says::Power && places.everywhere || says == Says::Supply && on) && value_of(piece).is_some_and(|v| plain(&v) == text) => {
                        set_field(piece, "Value", &shown(to)).unwrap_or_else(|| piece.clone())
                    }
                    _ => continue,
                },
                "sheet" => {
                    let Ok(below) = sheet_file(piece, path, sheets.iter().map(|(p, f)| (&**p, f))) else { continue };
                    if !places.pins_of.contains(&below) {
                        continue;
                    }
                    let list = parse(piece).map_err(broken)?;
                    let mut changes = Changes::default();
                    for pin in list.all("pin").filter_map(|p| p.atom(1)) {
                        if plain(&pin.value()) == to {
                            return no(format!("The sheet {} has a pin {} already.", title(piece), shown(to)));
                        }
                        if plain(&pin.value()) == text {
                            changes.atom(pin, quote(to));
                        }
                    }
                    changes.done(piece)
                }
                _ => continue,
            };
            if now != *piece {
                work.replace(path, at..at + 1, vec![now])?;
            }
        }
    }
    Ok(())
}

fn with_text(piece: &Text, text: &str, to: &str) -> Result<Text, crate::Fault> {
    let list = parse(piece)?;
    let Some(own) = list.atom(1).filter(|a| plain(&a.value()) == text) else { return Ok(piece.clone()) };
    let mut changes = Changes::default();
    changes.atom(own, quote(to));
    Ok(changes.done(piece))
}
fn value_of(piece: &str) -> Option<String> {
    crate::field::fields(piece).into_iter().find(|(n, _)| n == "Value").map(|(_, v)| v)
}
fn supply(piece: &str, file: &File) -> Option<Says> {
    let list = parse(piece).ok()?;
    let named = text_of(&list, "lib_name").or_else(|| text_of(&list, "lib_id"))?;
    let library = file.pieces().iter().find(|p| name(p) == "lib_symbols")?;
    let library = parse(library).ok()?;
    let power = library.all("symbol").find(|s| s.atom(1).is_some_and(|a| a.value() == named))?.get("power")?;
    Some(if power.atom(1).is_some_and(|a| a.text == "local") { Says::Supply } else { Says::Power })
}

/// What each net is called before and after, if the same pins and names belong to each.
fn same_nets(before: &[Net], after: &[Net]) -> Result<Vec<(String, String)>, Refused> {
    // A name is known by where it is: a sheet has many pins.
    type Key = (String, String, Option<(Says, [i64; 2])>);
    let keys = |n: &Net| -> BTreeSet<Key> {
        n.pins.iter().map(|(a, b)| (a.clone(), b.clone(), None)).chain(n.said.iter().map(|s| (s.place.clone(), s.id.clone(), Some((s.kind, s.at))))).collect()
    };
    let now: HashMap<Key, usize> = after.iter().enumerate().flat_map(|(i, n)| keys(n).into_iter().map(move |k| (k, i))).collect();
    let mut first: BTreeMap<usize, &Net> = BTreeMap::new();
    let mut pairs = Vec::new();
    // One that is only in the name of a bus has nothing that could go elsewhere.
    for net in before.iter().filter(|n| !keys(n).is_empty()) {
        let all: BTreeSet<Option<&usize>> = keys(net).iter().map(|k| now.get(k)).collect();
        let mut all = all.into_iter();
        let (Some(Some(to)), None) = (all.next(), all.next()) else { return no(format!("{} would come apart.", shown(&net.name))) };
        if let Some(other) = first.insert(*to, net) {
            // The one that isn't renamed is the one that is in the way.
            let there = if after[*to].name == net.name { net } else { other };
            return no(format!("There is a net {} already, and both would become one.", shown(&there.name)));
        }
        pairs.push((net.name.clone(), after[*to].name.clone()));
    }
    Ok(pairs)
}

fn rename_on_board(work: &mut Work, names: &[(String, String)]) -> Result<usize, Refused> {
    fn nets(list: &List, names: &HashMap<String, String>, changes: &mut Changes, count: &mut usize) {
        for l in list.lists() {
            let said = if l.name() == "net" { l.atom(1) } else { None };
            if let Some((atom, to)) = said.and_then(|a| Some((a, names.get(&*quote(&a.value()))?))) {
                changes.atom(atom, to);
                *count += 1;
            }
            nets(l, names, changes, count);
        }
    }
    let quoted: HashMap<String, String> = names.iter().map(|(a, b)| (quote(a), quote(b))).collect();
    let (mut new, mut count) = (Vec::new(), 0);
    for (path, file) in work.files().filter(|(_, f)| f.kind() == Kind::Board) {
        for (at, piece) in file.pieces().iter().enumerate() {
            if !quoted.keys().any(|k| piece.contains(&**k)) {
                continue;
            }
            let list = parse(piece).map_err(|e| Refused::Missing(e.to_string()))?;
            let (mut changes, was) = (Changes::default(), count);
            nets(&list, &quoted, &mut changes, &mut count);
            if count > was {
                new.push((path.to_path_buf(), at, changes.done(piece)));
            }
        }
    }
    new.into_iter().try_for_each(|(path, at, piece)| work.replace(&path, at..at + 1, vec![piece]))?;
    Ok(count)
}

fn rename_in_settings(work: &mut Work, project: &Path, names: &[(String, String)]) -> Result<Vec<Rule>, Refused> {
    let Some(settings) = work.files().find(|(p, _)| *p == project).map(|(_, f)| crate::json::read(f)) else { return Ok(Vec::new()) };
    let own = &settings["net_settings"];
    let renamed = |name: &str| names.iter().find(|(a, _)| a == name || shown(a) == name).map(|(a, b)| if a == name { b.clone() } else { shown(b) });
    let mut rules = Vec::new();
    if let Some(patterns) = own["netclass_patterns"].as_array() {
        let mut new = patterns.clone();
        for p in &mut new {
            let (Some(pattern), Some(class)) = (p["pattern"].as_str().map(str::to_string), p["netclass"].as_str().map(str::to_string)) else { continue };
            let now = renamed(&pattern);
            let was_for_it = names.iter().any(|(a, b)| counts_for(&pattern, a) && !counts_for(&pattern, b));
            if let Some(now) = &now {
                p["pattern"] = json!(now);
            }
            if now.is_some() || was_for_it {
                rules.push(Rule { pattern, class, now });
            }
        }
        if new != *patterns {
            set_setting(work, project, &["net_settings", "netclass_patterns"], &new.into())?;
        }
    }
    // By the name itself: its classes, and the colour that it is drawn in.
    for member in ["netclass_assignments", "net_colors"] {
        let Some(all) = own[member].as_object() else { continue };
        let mut new = serde_json::Map::new();
        for (name, value) in all {
            let now = renamed(name);
            if let (Some(now), "netclass_assignments") = (&now, member) {
                let classes = value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice);
                rules.extend(classes.iter().filter_map(|c| c.as_str()).map(|c| Rule { pattern: name.clone(), class: c.into(), now: Some(now.clone()) }));
            }
            new.insert(now.unwrap_or_else(|| name.clone()), value.clone());
        }
        if new != *all {
            set_setting(work, project, &["net_settings", member], &new.into())?;
        }
    }
    Ok(rules)
}

/// Whether a pattern with `*` and `?` is for a net.
fn counts_for(pattern: &str, name: &str) -> bool {
    fn from(p: &[char], n: &[char]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some(('*', rest)) => (0..=n.len()).any(|k| from(rest, &n[k..])),
            Some(('?', rest)) => !n.is_empty() && from(rest, &n[1..]),
            Some((c, rest)) => n.first() == Some(c) && from(rest, &n[1..]),
        }
    }
    let [p, n] = [pattern, &shown(name)].map(|t| t.chars().collect::<Vec<_>>());
    from(&p, &n)
}
