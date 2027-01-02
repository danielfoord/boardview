//! Another name for a net, everywhere it is used. No pin gets on another net by that, or the name isn't changed.

use super::{Bus, Drawn, Named, Net, Says, Symbol, aliases, plain, wired};
use crate::act::name;
use crate::bus::{Aliases, Key, group_has, members, renamed};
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
    /// It is the name of a bus that is changed, and with it those of its members.
    pub is_bus: bool,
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

/// Each old name and its new one.
type Names = BTreeMap<String, String>;

/// The name as KiCad writes it in a label.
fn checked(to: &str) -> Result<String, Refused> {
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
    Ok(plain(to))
}

/// What a bus and its members are called with another name for it. They are the same ones by their place, or by their name if it
/// has both.
fn of_bus(text: &str, to: &str, aliases: &Aliases) -> Result<Names, Refused> {
    let old = members(text, aliases).expect("it is a bus");
    let Some(new) = members(to, aliases) else { return no(format!("{} isn't the name of a bus.", shown(to))) };
    if old.len() != new.len() {
        return no(format!("{} has {} members, and {} has {}.", shown(text), old.len(), shown(to), new.len()));
    }
    let has = |all: &[(Key, String)], key: &Key| all.iter().any(|(k, _)| k == key);
    let mut rest = new.iter().filter(|(k, _)| !has(&old, k));
    let mut names = Names::from([(text.into(), to.into())]);
    for (key, name) in &old {
        let now = new.iter().find(|(k, _)| k == key).or_else(|| rest.next()).expect("there are as many");
        names.insert(name.clone(), now.1.clone());
    }
    Ok(names)
}

/// Where names are to be changed.
#[derive(Default, PartialEq, Clone)]
struct Where {
    /// The labels and supplies that are connected by their name on a sheet, by its file.
    on: BTreeSet<PathBuf>,
    /// The pins of a sheet, wherever that is drawn on another, by its file.
    pins_of: BTreeSet<PathBuf>,
    everywhere: bool,
}

/// Gives a net another name. `text` is the one of its names that is changed: that of a label, without the sheets before it, or
/// that of a bus that it is in. All members of that have others then.
pub fn rename_net(work: &mut Work, project: &Path, net: &str, text: Option<&str>, to: &str) -> Result<Renamed, Refused> {
    let (before, buses) = wired(project, work.files());
    let Some(at) = before.iter().position(|n| n.name == net) else { return no(format!("There is no net {} any more.", shown(net))) };
    let own = &before[at];
    // A file that no sheet uses has nothing to do with it.
    let used: HashSet<PathBuf> = tree(project, work.files()).into_iter().map(|s| s.file).collect();
    let sheets: Vec<(PathBuf, File)> = work.files().filter(|(p, _)| used.contains(*p)).map(|(p, f)| (p.into(), f.clone())).collect();
    let drawn: HashMap<&Path, Drawn> = sheets.iter().map(|(p, f)| (&**p, Drawn::read(p, f))).collect();
    let all = Sheets { aliases: aliases(work.files().find(|(p, _)| *p == project).map(|(_, f)| f), drawn.values()), files: &sheets, drawn, buses: &buses };
    let text = match text {
        Some(text) => plain(text),
        None => match own.said.iter().rev().find(|s| s.net == own.name).map(|s| s.text.clone()).or_else(|| all.in_a_bus(at, &own.name)) {
            Some(text) => text,
            None => return no(format!("{} has no name of its own. Put a label on it first.", shown(net))),
        },
    };
    let to = checked(to)?;
    let is_bus = all.members(&text).is_some();
    let mut nets = BTreeSet::from([at]);
    let mut names = if is_bus {
        let with = buses.iter().filter(|b| b.members.iter().any(|m| m.net == Some(at)) && b.said.iter().any(|s| s.text == text));
        nets.extend(with.flat_map(|b| &b.members).filter_map(|m| m.net));
        of_bus(&text, &to, &all.aliases)?
    } else if all.members(&to).is_some() {
        return no(format!("{} is the name of a bus.", shown(&to)));
    } else {
        Names::from([(text.clone(), to.clone())])
    };
    let places = all.places(&before, &nets, &mut names)?;
    if places == Where::default() {
        return no(format!("{} isn't called {} any more.", shown(net), shown(&text)));
    }
    all.goes_on(&nets, &names)?;
    names.retain(|a, b| a != b);
    change_all(work, &sheets, &places, &names)?;
    let (after, buses_after) = wired(project, work.files());
    let mut pairs = same_nets(&before, &after)?;
    pairs.extend(only_in_buses((&before, &buses), (&after, &buses_after)));
    let renamed: Vec<(String, String)> = pairs.into_iter().filter(|(a, b)| a != b).collect();
    let on_board = rename_on_board(work, &renamed)?;
    let rules = rename_in_settings(work, project, &renamed)?;
    let is_changed = |s: &&Named| (names.contains_key(&s.text) || s.text == text) && s.part.is_none() && places.has(s, &sheets);
    let changes = before.iter().flat_map(|n| &n.said).chain(buses.iter().flat_map(|b| &b.said)).filter(is_changed).cloned().collect();
    let stay = own.said.iter().filter(|s| !is_changed(s)).cloned().collect();
    let now = renamed.iter().find(|(a, _)| a == net).map_or(net, |(_, b)| b).to_string();
    Ok(Renamed { was: net.into(), now, changes, stay, nets: renamed, on_board, rules, is_bus })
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

/// All sheets that are used.
struct Sheets<'a> {
    files: &'a [(PathBuf, File)],
    drawn: HashMap<&'a Path, Drawn<'a>>,
    buses: &'a [Bus],
    aliases: Aliases,
}

impl Sheets<'_> {
    fn members(&self, text: &str) -> Option<Vec<(Key, String)>> {
        members(text, &self.aliases)
    }
    /// What a net is called in a bus that it has its name from.
    fn in_a_bus(&self, net: usize, name: &str) -> Option<String> {
        let all = self.buses.iter().flat_map(|b| &b.members).filter(|m| m.net == Some(net)).map(|m| &m.name);
        all.filter(|m| name.strip_suffix(m.as_str()).is_some_and(|sheets| sheets.is_empty() || sheets.ends_with('/'))).max().cloned()
    }

    /// Whether a name is to be changed: one of those in `names`, or that of a bus with one of them, which comes to them.
    fn has(&self, text: &str, path: &Path, names: &mut Names) -> Result<bool, Refused> {
        if names.contains_key(text) {
            return Ok(true);
        }
        let all = self.members(text).unwrap_or_default();
        let Some((_, first)) = all.iter().find(|(_, m)| names.get(m).is_some_and(|now| now != m)) else { return Ok(false) };
        match renamed(text, names, &self.aliases) {
            Some(now) => names.insert(text.into(), now),
            None => {
                let whole = format!("{} is in the bus {} on {}", shown(first), shown(text), file_name(path));
                return no(match self.aliases.keys().find(|a| group_has(text, a)) {
                    Some(group) => format!("{whole}, by the group {group}. Change it there."),
                    None => format!("{whole}. Change the name of that."),
                });
            }
        };
        Ok(true)
    }
    /// A bus goes on under another name by the names of its members, so that each of its names has to have the same ones.
    fn goes_on(&self, nets: &BTreeSet<usize>, names: &Names) -> Result<(), Refused> {
        for bus in self.buses.iter().filter(|b| b.members.iter().any(|m| m.net.is_some_and(|n| nets.contains(&n)))) {
            let mut keys: HashMap<Key, (Key, &Named)> = HashMap::new();
            for s in &bus.said {
                let of = |text: &str| self.members(text).unwrap_or_default().into_iter().map(|(k, _)| k);
                for (was, now) in of(&s.text).zip(of(names.get(&s.text).unwrap_or(&s.text))) {
                    let Some((other, at)) = keys.insert(was.clone(), (now.clone(), s)) else { continue };
                    let stays = if was == now { s } else { at };
                    if let (Key::Name(name), true) = (was, other != now) {
                        let file = file_name(&s.file);
                        return no(format!("The bus goes on as {} on {file}, by the names of its members, so that {} has to stay.", shown(&stays.text), shown(&name)));
                    }
                }
            }
        }
        Ok(())
    }
    /// The file of the sheet with a pin.
    fn below(&self, pin: &Named) -> Result<PathBuf, Refused> {
        let (_, file) = self.files.iter().find(|(p, _)| *p == pin.file).expect("it was read from there");
        let piece = file.pieces().iter().find(|p| name(p) == "sheet" && p.contains(&quote(&pin.id))).expect("it was read from there");
        sheet_file(piece, &pin.file, self.files.iter().map(|(p, f)| (&**p, f)))
    }

    /// From the names that nets have to all that have to have the same ones: a label for the sheet above and the pins of the
    /// sheet belong together, also where the sheet is used once more.
    fn places(&self, before: &[Net], nets: &BTreeSet<usize>, names: &mut Names) -> Result<Where, Refused> {
        let mut all = Where::default();
        let buses = self.buses.iter().filter(|b| b.members.iter().any(|m| m.net.is_some_and(|n| nets.contains(&n))));
        let said: Vec<&Named> = nets.iter().flat_map(|n| &before[*n].said).chain(buses.flat_map(|b| &b.said)).collect();
        loop {
            let was = (all.clone(), names.len());
            for s in &said {
                if !self.has(&s.text, &s.file, names)? {
                    continue;
                }
                if let Some(part) = &s.part {
                    return no(format!("{part} has a pin that is always connected to {}, so that this name has to stay.", shown(&s.text)));
                }
                match s.kind {
                    Says::Global | Says::Power => all.everywhere = true,
                    Says::Label | Says::Above | Says::Supply => drop(all.on.insert(s.file.clone())),
                    Says::SheetPin => drop(all.pins_of.insert(self.below(s)?)),
                }
            }
            for (path, sheet) in &self.drawn {
                let on = all.on.contains(*path);
                for l in &sheet.labels {
                    let counts = if l.kind == Says::Global { on || all.everywhere } else { on };
                    if !counts || !self.has(&l.text, path, names)? {
                        continue;
                    }
                    match l.kind {
                        Says::Above => drop(all.pins_of.insert(path.to_path_buf())),
                        // On one sheet those for the project are connected with the others too.
                        Says::Global => (all.everywhere, _) = (true, all.on.insert(path.to_path_buf())),
                        _ => {}
                    }
                }
                let is_power = |s: &&Symbol| names.contains_key(&s.value) && s.is_supply() == Some(Says::Power);
                if (on || all.everywhere) && sheet.symbols.iter().any(|s| is_power(&s)) {
                    all.everywhere = true;
                    all.on.insert(path.to_path_buf());
                }
            }
            if was == (all.clone(), names.len()) {
                break;
            }
        }
        // A new name can be that of another net, which only a bus has.
        for (path, sheet) in self.drawn.iter().filter(|(p, _)| all.everywhere || all.on.contains(**p)) {
            for bus in sheet.labels.iter().map(|l| &l.text).chain(sheet.pins.iter().map(|p| &p.text)) {
                for (_, member) in self.members(bus).unwrap_or_default() {
                    if names.iter().any(|(a, b)| a != b && *b == member) && !names.contains_key(&member) {
                        return no(format!("{} is in the bus {} on {}.", shown(&member), shown(bus), file_name(path)));
                    }
                }
            }
        }
        Ok(all)
    }
}

fn change_all(work: &mut Work, sheets: &[(PathBuf, File)], places: &Where, names: &Names) -> Result<(), Refused> {
    let broken = |e: crate::Fault| Refused::Missing(e.to_string());
    for (path, file) in sheets {
        let on = places.on.contains(path);
        for (at, piece) in file.pieces().iter().enumerate() {
            let kind = name(piece);
            let now: Text = match kind {
                "label" | "hierarchical_label" if on => with_text(piece, names).map_err(broken)?,
                "global_label" if places.everywhere => with_text(piece, names).map_err(broken)?,
                "symbol" if on || places.everywhere => match supply(piece, file) {
                    Some(says) if says == Says::Power && places.everywhere || says == Says::Supply && on => {
                        let to = value_of(piece).and_then(|v| names.get(&plain(&v)));
                        to.and_then(|to| set_field(piece, "Value", &shown(to))).unwrap_or_else(|| piece.clone())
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
                    let pins: Vec<_> = list.all("pin").filter_map(|p| p.atom(1)).map(|a| (a, plain(&a.value()))).collect();
                    for (pin, own) in &pins {
                        let Some(to) = names.get(own) else { continue };
                        if pins.iter().any(|(_, other)| other != own && names.get(other).unwrap_or(other) == to) {
                            return no(format!("The sheet {} has a pin {} already.", title(piece), shown(to)));
                        }
                        changes.atom(pin, quote(to));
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

fn with_text(piece: &Text, names: &Names) -> Result<Text, crate::Fault> {
    let list = parse(piece)?;
    let Some((own, to)) = list.atom(1).and_then(|a| Some((a, names.get(&plain(&a.value()))?))) else { return Ok(piece.clone()) };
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

/// The same for those that have neither a pin nor a label by themselves. They are known by their place in a bus.
fn only_in_buses((nets, buses): (&[Net], &[Bus]), (nets_after, buses_after): (&[Net], &[Bus])) -> BTreeSet<(String, String)> {
    let is_bare = |n: &usize| nets[*n].pins.is_empty() && nets[*n].said.is_empty();
    let places = |b: &Bus| -> BTreeSet<(String, String, [i64; 2])> { b.said.iter().map(|s| (s.place.clone(), s.id.clone(), s.at)).collect() };
    let mut pairs = BTreeSet::new();
    for bus in buses.iter().filter(|b| b.members.iter().filter_map(|m| m.net).any(|n| is_bare(&n))) {
        let own = places(bus);
        let Some(now) = buses_after.iter().find(|b| b.members.len() == bus.members.len() && places(b) == own) else { continue };
        for (was, now) in bus.members.iter().zip(&now.members) {
            if let (Some(was), Some(now)) = (was.net.filter(is_bare), now.net) {
                pairs.insert((nets[was].name.clone(), nets_after[now].name.clone()));
            }
        }
    }
    pairs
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
