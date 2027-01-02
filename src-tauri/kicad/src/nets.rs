//! Which pins of a project are connected by its schematic, across all of its sheets, and what KiCad calls each net.
//!
//! What touches is worked out for each place where a sheet is used. Names do the rest: on one sheet all labels with the
//! same text are connected, also with the supplies of that name, and those for the whole project are on all sheets.

mod groups;
mod rename;
pub use groups::{Group, groups, members_of, set_groups};
pub use rename::{Renamed, Rule, rename_net};

use crate::act::{id_of, name};
use crate::bus::{Aliases, Key, members};
use crate::field::fields;
use crate::file::{File, Kind};
use crate::json;
use crate::place::{Point, atoms, point, value};
use crate::place_sheet::turned_symbol;
use crate::sexpr::{List, parse};
use crate::sheets::text_of;
use crate::tree::{Sheet, title, tree};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// What gives a net its name, the strongest last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Says {
    /// The pin of a sheet, on the one above it.
    SheetPin,
    /// A label for the sheet above.
    Above,
    Label,
    /// A supply for its own sheet.
    Supply,
    /// One for the whole project, or a pin of a part that is always connected to one.
    Power,
    Global,
}

/// A place where a net is named.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Named {
    pub kind: Says,
    /// Where a slash is `{slash}`.
    pub text: String,
    /// What the net is called after it.
    pub net: String,
    pub file: PathBuf,
    /// The sheet that it is on: the ids down to it, and its names, such as `/Left/`.
    pub place: String,
    pub sheet: String,
    /// The id of the label, of the symbol, or of the sheet with the pin.
    pub id: String,
    /// In nanometres.
    pub at: Point,
    /// The part, for a pin that is always connected to a supply.
    pub part: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub name: String,
    /// References and numbers.
    pub pins: BTreeSet<(String, String)>,
    pub said: BTreeSet<Named>,
    /// The wires and dots, each with the sheet that it is on.
    pub lines: BTreeSet<(String, String)>,
}

/// One of the nets in a bus.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// What the bus calls it.
    pub name: String,
    /// Its place in the list of nets. None if it goes nowhere.
    pub net: Option<usize>,
}

/// A bus on one sheet. With the same name somewhere else it is another one, with the same nets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bus {
    /// The ids down to the sheet.
    pub place: String,
    /// Its labels, and then the pins of sheets that it goes to. Its members are called after the first.
    pub said: Vec<Named>,
    /// The ids of its pieces.
    pub lines: BTreeSet<String>,
    pub members: Vec<Member>,
}

/// The nets of a project with at least one pin or a name, in the order of their names.
pub fn nets<'f>(project: &Path, files: impl Iterator<Item = (&'f Path, &'f File)>) -> Vec<Net> {
    wired(project, files).0
}

/// The same, and the buses on all sheets.
pub fn wired<'f>(project: &Path, files: impl Iterator<Item = (&'f Path, &'f File)>) -> (Vec<Net>, Vec<Bus>) {
    let files: HashMap<&Path, &File> = files.filter(|(_, f)| matches!(f.kind(), Kind::Sheet | Kind::Project)).collect();
    let sheets = tree(project, files.iter().map(|(p, f)| (*p, *f)));
    let drawn: HashMap<&Path, Drawn> = sheets.iter().filter_map(|s| files.get_key_value(&*s.file)).map(|(p, f)| (*p, Drawn::read(p, f))).collect();
    let mut all = All { aliases: aliases(files.get(project).copied(), drawn.values()), ..Default::default() };
    let names = names_down(&sheets);
    // Those that are on others come after them.
    let mut pins_to: HashMap<(usize, &str), Vec<(&SheetPin, usize)>> = HashMap::new();
    for (n, sheet) in sheets.iter().enumerate() {
        let Some(drawn) = drawn.get(&*sheet.file) else { continue };
        all.sheet(n, sheet, &names[n], drawn, &mut pins_to);
    }
    for (n, sheet) in sheets.iter().enumerate() {
        let (Some(on), Some(drawn)) = (sheet.on, drawn.get(&*sheet.file)) else { continue };
        let id = &sheet.path[sheet.path.rfind('/').map_or(0, |n| n + 1)..];
        for (pin, node) in pins_to.get(&(on, id)).into_iter().flatten() {
            all.down(n, drawn, pin, *node);
        }
    }
    all.done(&names)
}

/// Names of the sheets down to each, such as `/Left/`.
fn names_down(sheets: &[Sheet]) -> Vec<String> {
    let several = sheets.iter().filter(|s| s.on.is_none()).count() > 1;
    let mut names: Vec<String> = Vec::new();
    for s in sheets {
        names.push(match s.on {
            Some(on) => format!("{}{}/", names[on], s.name),
            None if several => format!("/{}/", s.name),
            None => "/".into(),
        });
    }
    names
}

fn aliases<'d, 'a: 'd>(project: Option<&File>, drawn: impl Iterator<Item = &'d Drawn<'a>>) -> Aliases {
    // Older files have them on the sheets.
    let mut all: Aliases = drawn.flat_map(|d| d.aliases.iter().cloned()).collect();
    let settings = project.map(json::read).unwrap_or_default();
    for (name, members) in settings["schematic"]["bus_aliases"].as_object().into_iter().flatten() {
        all.insert(name.clone(), members.as_array().into_iter().flatten().filter_map(|m| m.as_str()).map(str::to_string).collect());
    }
    all
}

struct Line {
    ends: [Point; 2],
    bus: bool,
    id: String,
}
struct Label {
    kind: Says,
    text: String,
    at: Point,
    id: String,
}
struct SheetPin {
    text: String,
    at: Point,
    block: String,
    /// What the sheet is called.
    title: String,
}
struct Symbol<'a> {
    list: List<'a>,
    id: String,
    value: String,
    library: Option<List<'a>>,
}

/// What is on a sheet, wherever that is used.
#[derive(Default)]
struct Drawn<'a> {
    path: PathBuf,
    lines: Vec<Line>,
    dots: Vec<Point>,
    crosses: Vec<Point>,
    entries: Vec<[Point; 2]>,
    labels: Vec<Label>,
    pins: Vec<SheetPin>,
    symbols: Vec<Symbol<'a>>,
    aliases: Vec<(String, Vec<String>)>,
    /// Before that version `~` was no text.
    tilde: bool,
}

/// Since this version `~` is the text that it looks like.
const TILDE: u32 = 20250318;

impl<'a> Drawn<'a> {
    fn is_on_bus(&self, p: Point) -> bool {
        self.lines.iter().any(|l| l.bus && (l.ends.map(near).contains(&near(p)) || inside(p, l.ends)))
    }

    fn read(path: &Path, file: &'a File) -> Self {
        let mut to = Drawn { path: path.into(), tilde: file.saved_as() >= TILDE, ..Default::default() };
        let mut library: HashMap<String, &'a str> = HashMap::new();
        if let Some(piece) = file.pieces().iter().find(|p| name(p) == "lib_symbols")
            && let Ok(list) = parse(piece)
        {
            library = list.all("symbol").filter_map(|s| Some((s.atom(1)?.value().into_owned(), &piece[s.at.clone()]))).collect();
        }
        for piece in file.pieces() {
            let kind = match name(piece) {
                "wire" | "bus" | "junction" | "no_connect" | "bus_entry" | "sheet" | "symbol" | "bus_alias" => None,
                "label" => Some(Says::Label),
                "global_label" => Some(Says::Global),
                "hierarchical_label" => Some(Says::Above),
                _ => continue,
            };
            let Ok(list) = parse(piece) else { continue };
            let at = list.get("at").and_then(point);
            if let (Some(kind), Some(at)) = (kind, at) {
                let text = list.atom(1).map(|a| plain(&a.value())).unwrap_or_default();
                to.labels.push(Label { kind, text, at, id: id_of(piece).unwrap_or_default() });
                continue;
            }
            match list.name() {
                "wire" | "bus" => {
                    let points: Vec<Point> = list.get("pts").into_iter().flat_map(|p| p.all("xy")).filter_map(point).collect();
                    to.lines.extend(points.windows(2).map(|w| Line { ends: [w[0], w[1]], bus: list.name() == "bus", id: id_of(piece).unwrap_or_default() }));
                }
                "junction" => to.dots.extend(at),
                "no_connect" => to.crosses.extend(at),
                "bus_entry" => {
                    if let (Some([x, y]), Some([w, h])) = (at, list.get("size").and_then(point)) {
                        to.entries.push([[x, y], [x + w, y + h]]);
                    }
                }
                "bus_alias" => {
                    let members = list.get("members").into_iter().flat_map(atoms).map(|a| a.value().into_owned());
                    to.aliases.push((list.atom(1).map(|a| a.value().into_owned()).unwrap_or_default(), members.collect()));
                }
                "sheet" => {
                    let (block, title) = (id_of(piece).unwrap_or_default(), title(piece));
                    to.pins.extend(
                        list.all("pin").filter_map(|p| Some(SheetPin { text: plain(&p.atom(1)?.value()), at: point(p.get("at")?)?, block: block.clone(), title: title.clone() })),
                    );
                }
                _ => {
                    let named = text_of(&list, "lib_name").or_else(|| text_of(&list, "lib_id"));
                    let library = named.and_then(|n| parse(library.get(&n)?).ok());
                    let value = fields(piece).into_iter().find(|(n, _)| n == "Value").map(|(_, v)| plain(&v)).unwrap_or_default();
                    to.symbols.push(Symbol { id: id_of(piece).unwrap_or_default(), value, library, list });
                }
            }
        }
        to
    }
}

/// A pin of a symbol, as it is on a sheet.
struct Pin {
    at: Point,
    name: String,
    /// Several for one that stands for them all.
    numbers: Vec<String>,
    /// Whether its unit has others with that name.
    shared: bool,
    does: String,
    hidden: bool,
}

/// A slash stands for a sheet in the name of a net, so that KiCad writes one in a label as `{slash}`. Older files don't.
fn plain(text: &str) -> String {
    text.replace('/', "{slash}")
}

/// The letter of a unit: A to Z, and then AA.
fn letter(unit: u32) -> String {
    let (n, mut all) = (unit.max(1) - 1, String::new());
    if n >= 26 {
        all.push_str(&letter(n / 26));
    }
    all.push((b'A' + (n % 26) as u8) as char);
    all
}

/// `[1,3-5]` stands for four pins in one place.
fn numbers(text: &str) -> Vec<String> {
    let Some(inside) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) else { return vec![text.into()] };
    let mut all = Vec::new();
    for part in inside.split(',').map(str::trim) {
        let split = |t: &str| {
            let start = t.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            Some((t[..start].to_string(), t[start..].parse::<u32>().ok()?))
        };
        let ends = part.split_once('-').and_then(|(a, b)| Some((split(a.trim())?, split(b.trim())?)));
        match ends {
            Some(((a, from), (b, to))) if a == b && from <= to && to - from < 4096 => all.extend((from..=to).map(|n| format!("{a}{n}"))),
            _ => all.push(part.into()),
        }
    }
    all
}

impl Symbol<'_> {
    /// Its reference and its unit in a place. Files that don't say have them in their fields.
    fn used_in(&self, place: &str) -> Option<(String, u32)> {
        let all = || self.list.get("instances").into_iter().flat_map(|i| i.lists()).flat_map(|p| p.all("path"));
        let here = all().find(|p| p.atom(1).is_some_and(|a| a.value() == place));
        let unit = |l: &List| l.get("unit").and_then(|u| value(u, 1)).map_or(1, |v| v as u32);
        if let Some(here) = here {
            return Some((text_of(here, "reference")?, unit(here)));
        }
        let own = self.list.all("property").find(|p| p.atom(1).is_some_and(|a| a.value() == "Reference"))?;
        Some((own.atom(2)?.value().into_owned(), unit(&self.list)))
    }

    /// Whether it is for a net, and whether only for that of its sheet.
    fn is_supply(&self) -> Option<Says> {
        let power = self.library.as_ref()?.get("power")?;
        Some(if power.atom(1).is_some_and(|a| a.text == "local") { Says::Supply } else { Says::Power })
    }

    /// Whether it is drawn in several units.
    fn has_units(&self) -> bool {
        let unit = |s: &List| s.atom(1)?.value().rsplit('_').nth(1)?.parse::<u32>().ok();
        self.library.as_ref().is_some_and(|l| l.all("symbol").filter_map(unit).any(|u| u > 1))
    }

    fn pins(&self, unit: u32, tilde: bool) -> Vec<Pin> {
        let (Some(library), Some([right, down]), Some([x, y])) = (&self.library, turned_symbol(&self.list), self.list.get("at").and_then(point)) else { return Vec::new() };
        let style = self.list.get("body_style").or_else(|| self.list.get("convert")).and_then(|s| value(s, 1)).map_or(1, |v| v as u32);
        // What a pin does can have been chosen on the sheet.
        let chosen: HashMap<String, String> = self.list.all("pin").filter_map(|p| Some((p.atom(1)?.value().into_owned(), text_of(p, "alternate")?))).collect();
        let (mut all, mut count): (Vec<Pin>, HashMap<String, usize>) = Default::default();
        let mut seen = BTreeSet::new();
        for sub in library.all("symbol") {
            let Some(own) = sub.atom(1).map(|a| a.value().into_owned()) else { continue };
            let mut parts = own.rsplitn(3, '_');
            let (Some(s), Some(u)) = (parts.next().and_then(|t| t.parse::<u32>().ok()), parts.next().and_then(|t| t.parse::<u32>().ok())) else { continue };
            for pin in sub.all("pin").filter(|_| s == 0 || s == style) {
                let (Some(mut does), Some(at), Some(number)) = (pin.atom(1).map(|a| a.text.to_string()), pin.get("at").and_then(point), text_of(pin, "number")) else { continue };
                let mut called = text_of(pin, "name").unwrap_or_default();
                if let Some(other) = chosen.get(&number)
                    && let Some(a) = pin.all("alternate").find(|a| a.atom(1).is_some_and(|n| n.value() == *other))
                {
                    called = other.clone();
                    does = a.atom(2).map_or(does, |a| a.text.to_string());
                }
                if !tilde && called == "~" || called == number {
                    called.clear();
                }
                // Each unit has those that all of them share.
                if u != 0 && u != unit {
                    continue;
                }
                if seen.insert((number.clone(), called.clone())) {
                    *count.entry(called.clone()).or_default() += 1;
                }
                let [px, py] = [at[0], -at[1]];
                let hidden = pin.get("hide").map_or_else(|| atoms(pin).any(|a| a.text == "hide"), |h| h.atom(1).is_none_or(|a| a.text == "yes"));
                all.push(Pin { at: [x + right[0] * px + down[0] * py, y + right[1] * px + down[1] * py], name: called, numbers: numbers(&number), shared: false, does, hidden });
            }
        }
        for pin in &mut all {
            pin.shared = count[&pin.name] > 1;
        }
        all
    }
}

/// A name that a net can have from a pin. Those without the number of the pin are better.
type FromPin = (bool, String);

/// How strong a name is. The first sheet comes before those below it, and then the first in the alphabet.
type Best = (Says, std::cmp::Reverse<usize>, std::cmp::Reverse<String>);

/// A member of a bus, as the pin of a sheet calls it.
struct OnlyPin {
    sheet: usize,
    bus: usize,
    name: String,
    slot: usize,
}

/// A label on a bus.
struct OnBus {
    sheet: usize,
    bus: usize,
    text: String,
    kind: Says,
}
/// What a label on a bus calls one of its members.
struct Called {
    sheet: usize,
    bus: usize,
    name: String,
    slot: usize,
    kind: Says,
}

#[derive(Default)]
struct All {
    aliases: Aliases,
    parents: Vec<usize>,
    /// All of one sheet with the same text, and all for the whole project.
    local: HashMap<(usize, String), usize>,
    global: HashMap<String, usize>,
    /// The members of a bus, by one of its nodes.
    slots: HashMap<(usize, Key), usize>,
    /// By the sheet and the text of a label for the one above.
    above: HashMap<(usize, String), Vec<usize>>,
    said: Vec<(usize, usize, Named)>,
    lines: Vec<(usize, String, String)>,
    pins: Vec<(usize, FromPin, String, Vec<String>, String)>,
    crossed: Vec<usize>,
    /// The members of a bus that has its name from the pin of a sheet.
    only_pins: Vec<OnlyPin>,
    /// Buses with a label on them, also with one that is no name of a bus.
    labelled: Vec<OnBus>,
    /// The members of rows, each with a node of the bus and what it is called.
    rows: Vec<(usize, usize, String)>,
    /// Members of a bus have a name too, and no place of their own.
    named: Vec<Called>,
    /// The pieces of buses, and what says their names.
    bus_lines: Vec<(usize, String, String)>,
    bus_said: Vec<(usize, Named)>,
    /// The labels of buses, for what is on the bus itself.
    like_wires: Vec<(usize, Named)>,
}

impl All {
    fn node(&mut self) -> usize {
        self.parents.push(self.parents.len());
        self.parents.len() - 1
    }
    fn root(&mut self, mut n: usize) -> usize {
        while self.parents[n] != n {
            self.parents[n] = self.parents[self.parents[n]];
            n = self.parents[n];
        }
        n
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parents[a.max(b)] = a.min(b);
    }
    fn called(&mut self, sheet: usize, text: &str) -> usize {
        if let Some(n) = self.local.get(&(sheet, text.to_string())) {
            return *n;
        }
        let n = self.node();
        self.local.insert((sheet, text.into()), n);
        n
    }
    fn everywhere(&mut self, text: &str) -> usize {
        if let Some(n) = self.global.get(text) {
            return *n;
        }
        let n = self.node();
        self.global.insert(text.into(), n);
        n
    }

    fn sheet<'d>(&mut self, n: usize, sheet: &Sheet, names: &str, drawn: &'d Drawn, pins_to: &mut HashMap<(usize, &'d str), Vec<(&'d SheetPin, usize)>>) {
        let mut on = Touching::default();
        // A bus has members, and it is also like a wire for a pin that is on it. Where a wire and a bus only meet, they have
        // nothing to do with each other.
        for l in &drawn.lines {
            if l.bus {
                let [a, b] = l.ends.map(|p| on.at(self, p, As::BusItself));
                self.join(a, b);
            }
            let [a, b] = l.ends.map(|p| on.at(self, p, if l.bus { As::Bus } else { As::Wire }));
            self.join(a, b);
            if l.bus { &mut self.bus_lines } else { &mut self.lines }.push((a, sheet.path.clone(), l.id.clone()));
        }
        // A dot and a label join all that goes through there, also a wire with a bus. A pin only joins what ends there, and
        // what a wire and a bus are then is an error in KiCad's check.
        for p in drawn.dots.iter().chain(drawn.labels.iter().map(|l| &l.at)) {
            for l in drawn.lines.iter().filter(|l| inside(*p, l.ends)) {
                let kinds: &[As] = if l.bus { &[As::Bus, As::BusItself] } else { &[As::Wire] };
                for kind in kinds {
                    let (here, line) = (on.at(self, *p, *kind), on.at(self, l.ends[0], *kind));
                    self.join(here, line);
                }
            }
            on.pin(self, *p);
        }
        let said = |kind, text: &str, id: &str, at, part| {
            let net = if kind >= Says::Power { text.to_string() } else { format!("{names}{text}") };
            Named { kind, text: text.into(), net, file: drawn.path.clone(), place: sheet.path.clone(), sheet: names.into(), id: id.into(), at, part }
        };
        for s in &drawn.symbols {
            let Some((reference, unit)) = s.used_in(&sheet.path) else { continue };
            let supply = s.is_supply();
            let unit_of = if s.has_units() { format!("{reference}{}", letter(unit)) } else { reference.clone() };
            for pin in s.pins(unit, drawn.tilde) {
                let node = on.pin(self, pin.at);
                let is_input = pin.does == "power_in";
                if let Some(kind) = supply.filter(|_| is_input) {
                    self.says(n, node, said(kind, &s.value, &s.id, pin.at, None));
                } else if is_input && pin.hidden && !pin.name.is_empty() {
                    self.says(n, node, said(Says::Power, &pin.name, &s.id, pin.at, Some(reference.clone())));
                }
                if reference.starts_with('#') {
                    continue;
                }
                let number = &pin.numbers[0];
                let (short, long) = if pin.name.is_empty() {
                    (String::new(), format!("{reference}-Pad{number}"))
                } else {
                    (format!("{unit_of}-{}", pin.name), format!("{unit_of}-{}-Pad{number}", pin.name))
                };
                let padded = pin.shared || pin.name.is_empty();
                self.pins.push((node, (padded, if padded { long.clone() } else { short }), long, pin.numbers, reference.clone()));
            }
        }
        for l in &drawn.labels {
            let bus = members(&l.text, &self.aliases);
            let wire = on.pin(self, l.at);
            let node = if bus.is_some() { on.at(self, l.at, As::Bus) } else { wire };
            if l.kind == Says::Above {
                self.above.entry((n, l.text.clone())).or_default().push(node);
            }
            if bus.is_some() || drawn.is_on_bus(l.at) {
                let bus = on.at(self, l.at, As::Bus);
                self.labelled.push(OnBus { sheet: n, bus, text: l.text.clone(), kind: l.kind });
            }
            if let Some(members) = bus {
                let said = said(l.kind, &l.text, &l.id, l.at, None);
                self.like_wires.push((wire, said.clone()));
                self.bus_said.push((node, said));
                self.carries(n, node, members, Some(l.kind));
            } else {
                self.says(n, node, said(l.kind, &l.text, &l.id, l.at, None));
            }
        }
        for p in &drawn.pins {
            let bus = members(&p.text, &self.aliases);
            let node = if bus.is_some() { on.at(self, p.at, As::Bus) } else { on.pin(self, p.at) };
            match bus {
                // Two sheets can have pins with one name that have nothing to do with each other.
                Some(members) => {
                    self.bus_said.push((node, said(Says::SheetPin, &p.text, &p.block, p.at, None)));
                    self.carries(n, node, members, None);
                }
                // It is called as on the sheet that it is a pin of.
                None => self.said.push((node, n, Named { net: format!("{names}{}/{}", p.title, p.text), ..said(Says::SheetPin, &p.text, &p.block, p.at, None) })),
            }
            pins_to.entry((n, &p.block)).or_default().push((p, node));
        }
        for p in &drawn.crosses {
            let node = on.pin(self, *p);
            self.crossed.push(node);
        }
        // An entry to a bus connects nothing by itself. One without a bus is like a wire.
        for [a, b] in drawn.entries.iter().filter(|e| !e.iter().any(|p| drawn.is_on_bus(*p))) {
            if let (Some(a), Some(b)) = (on.get(*a, As::Wire), on.get(*b, As::Wire)) {
                self.join(a, b);
            }
        }
    }

    /// Joins a node with everything that has the same name.
    fn says(&mut self, sheet: usize, node: usize, said: Named) {
        let here = self.called(sheet, &said.text);
        self.join(node, here);
        if matches!(said.kind, Says::Global | Says::Power) {
            let all = self.everywhere(&said.text);
            self.join(node, all);
        }
        self.said.push((node, sheet, said));
    }

    /// The members of a bus. Without a kind they have no names on this sheet.
    fn carries(&mut self, sheet: usize, node: usize, members: Vec<(Key, String)>, kind: Option<Says>) {
        for (key, name) in members {
            let is_row = matches!(key, Key::Place(_));
            let slot = self.slot(node, key);
            if is_row {
                self.rows.push((node, slot, name.clone()));
            }
            let Some(kind) = kind else {
                self.only_pins.push(OnlyPin { sheet, bus: node, name, slot });
                continue;
            };
            let here = self.called(sheet, &name);
            self.join(slot, here);
            if kind == Says::Global {
                let all = self.everywhere(&name);
                self.join(slot, all);
            }
            self.named.push(Called { sheet, bus: node, name, slot, kind });
        }
    }
    fn slot(&mut self, node: usize, key: Key) -> usize {
        if let Some(n) = self.slots.get(&(node, key.clone())) {
            return *n;
        }
        let n = self.node();
        self.slots.insert((node, key), n);
        n
    }

    /// From the pin of a sheet to the labels for it on that sheet.
    fn down(&mut self, sheet: usize, drawn: &Drawn, pin: &SheetPin, node: usize) {
        let inner = self.above.get(&(sheet, pin.text.clone())).cloned().unwrap_or_default();
        debug_assert!(inner.len() <= drawn.labels.len());
        let bus = members(&pin.text, &self.aliases);
        for label in inner {
            match &bus {
                Some(members) => {
                    for (key, _) in members {
                        let (a, b) = (self.slot(node, key.clone()), self.slot(label, key.clone()));
                        self.join(a, b);
                    }
                }
                None => self.join(node, label),
            }
        }
    }

    fn done(mut self, names: &[String]) -> (Vec<Net>, Vec<Bus>) {
        // A bus can have several names, and go to several sheets: what is the same member there is one net.
        let slots: Vec<((usize, Key), usize)> = self.slots.clone().into_iter().collect();
        let mut of_bus: HashMap<(usize, Key), usize> = HashMap::new();
        for ((node, key), slot) in slots {
            let root = self.root(node);
            match of_bus.get(&(root, key.clone())) {
                Some(first) => self.join(*first, slot),
                None => drop(of_bus.insert((root, key), slot)),
            }
        }
        // A row and a group have the same members by their names.
        for (node, slot, name) in std::mem::take(&mut self.rows) {
            if let Some(other) = of_bus.get(&(self.root(node), Key::Name(name))) {
                self.join(slot, *other);
            }
        }
        // Pins that are on buses themselves are one net where the buses have one name.
        let with_pins: HashSet<usize> = self.pins.iter().map(|p| p.0).collect::<Vec<_>>().into_iter().map(|n| self.root(n)).collect();
        let like_wires = std::mem::take(&mut self.like_wires);
        let mut by_name: HashMap<String, usize> = HashMap::new();
        for (node, said) in &like_wires {
            if with_pins.contains(&self.root(*node)) {
                let first = *by_name.entry(said.net.clone()).or_insert(*node);
                self.join(first, *node);
            }
        }
        let depth = |n: usize| names[n].matches('/').count();
        let full = |kind: Says, sheet: usize, text: &str| if kind >= Says::Power { text.to_string() } else { format!("{}{text}", names[sheet]) };
        let strong = |kind: Says, sheet: usize, name: String| (kind, std::cmp::Reverse(depth(sheet)), std::cmp::Reverse(name));
        // A bus without a label is called as in the sheet that it goes to. What has the name of a member on this sheet is
        // joined with that, and is called so too.
        let labels = std::mem::take(&mut self.labelled);
        let mut kinds: HashMap<(usize, &str), Says> = HashMap::new();
        for l in &labels {
            let kind = kinds.entry((l.sheet, &l.text)).or_insert(l.kind);
            *kind = l.kind.max(*kind);
        }
        // Whether a bus has a name that counts everywhere, or is called like one that has.
        let mut labelled: HashMap<usize, bool> = HashMap::new();
        for l in &labels {
            *labelled.entry(self.root(l.bus)).or_default() |= kinds[&(l.sheet, &*l.text)] == Says::Global;
        }
        let mut below: HashMap<usize, Best> = HashMap::new();
        let (mut own, mut everywhere) = (HashSet::new(), HashSet::new());
        for n in 0..self.named.len() {
            let Called { sheet, bus, name, slot, kind } = &self.named[n];
            let (bus, slot, here, name) = (*bus, *slot, (*sheet, name.clone()), strong(*kind, *sheet, full(*kind, *sheet, name)));
            let is_everywhere = labelled[&self.root(bus)];
            if is_everywhere { &mut everywhere } else { &mut own }.insert(here);
            let root = self.root(slot);
            if below.get(&root).is_none_or(|b| *b < name) {
                below.insert(root, name);
            }
        }
        let mut leads: Vec<(usize, Best)> = Vec::new();
        for pin in std::mem::take(&mut self.only_pins) {
            let here = (pin.sheet, pin.name);
            if labelled.contains_key(&self.root(pin.bus)) || everywhere.contains(&here) && !own.contains(&here) {
                continue;
            }
            if let Some(same) = self.local.get(&here).copied() {
                let name = below.get(&self.root(pin.slot)).cloned();
                leads.extend(name.map(|name| (pin.slot, name)));
                self.join(pin.slot, same);
            }
        }
        #[derive(Default)]
        struct Made {
            net: Net,
            best: Option<Best>,
            /// What it is called in a bus. That comes before the labels for a sheet on its wires.
            from_bus: Option<Best>,
            /// The same, from the sheet that a bus without a label goes to. That comes before both.
            lead: Option<Best>,
            from_pin: Option<FromPin>,
            single: Option<String>,
            crossed: bool,
        }
        let mut made: BTreeMap<usize, Made> = BTreeMap::new();
        for (node, sheet, said) in std::mem::take(&mut self.said) {
            let to = made.entry(self.root(node)).or_default();
            to.best = to.best.take().max(Some(strong(said.kind, sheet, said.net.clone())));
            to.net.said.insert(said);
        }
        for (node, place, id) in std::mem::take(&mut self.lines) {
            made.entry(self.root(node)).or_default().net.lines.insert((place, id));
        }
        for Called { sheet, name, slot, kind, .. } in std::mem::take(&mut self.named) {
            let to = made.entry(self.root(slot)).or_default();
            let (name, here) = (full(kind, sheet, &name), (sheet, name));
            // Of two buses on a sheet that one counts that is only for the sheet.
            if kind < Says::Global || !own.contains(&here) {
                to.from_bus = to.from_bus.take().max(Some(strong(kind, sheet, name)));
            }
        }
        for (node, name) in leads {
            let to = made.entry(self.root(node)).or_default();
            to.lead = to.lead.take().max(Some(name));
        }
        for (node, short, long, numbers, reference) in std::mem::take(&mut self.pins) {
            let to = made.entry(self.root(node)).or_default();
            if to.from_pin.as_ref().is_none_or(|p| short < *p) {
                to.from_pin = Some(short);
            }
            to.single = if to.net.pins.is_empty() { Some(long) } else { None };
            to.net.pins.extend(numbers.into_iter().map(|n| (reference.clone(), n)));
        }
        for (node, said) in like_wires {
            if let Some(to) = made.get_mut(&self.root(node)).filter(|m| !m.net.pins.is_empty()) {
                to.best = to.best.take().max(Some((said.kind, std::cmp::Reverse(said.sheet.matches('/').count()), std::cmp::Reverse(said.net))));
            }
        }
        for node in std::mem::take(&mut self.crossed) {
            made.entry(self.root(node)).or_default().crossed = true;
        }
        let mut all: Vec<(usize, Net)> = made
            .into_iter()
            .filter(|(_, m)| m.best.is_some() || m.from_bus.is_some() || !m.net.pins.is_empty())
            .map(|(root, Made { mut net, best, from_bus, lead, from_pin, single, crossed })| {
                let best = if best.as_ref().is_some_and(|b| b.0 > Says::Label) { best } else { lead.or(from_bus).or(best) };
                net.name = match (best, single, from_pin) {
                    (Some((.., name)), ..) => name.0,
                    (_, Some(single), _) => format!("unconnected-({single})"),
                    (_, _, Some((_, name))) => format!("{}-({name})", if crossed { "unconnected" } else { "Net" }),
                    _ => String::new(),
                };
                (root, net)
            })
            .collect();
        all.sort_by(|a, b| a.1.name.cmp(&b.1.name));
        let places: HashMap<usize, usize> = all.iter().enumerate().map(|(n, (root, _))| (*root, n)).collect();
        let buses = self.buses(&places);
        (all.into_iter().map(|(_, net)| net).collect(), buses)
    }

    /// `places` has where each net is in the list, by its root.
    fn buses(&mut self, places: &HashMap<usize, usize>) -> Vec<Bus> {
        let mut all: BTreeMap<usize, (Bus, Vec<(usize, Named)>)> = BTreeMap::new();
        for (node, place, id) in std::mem::take(&mut self.bus_lines) {
            let (bus, _) = all.entry(self.root(node)).or_default();
            bus.place = place;
            bus.lines.insert(id);
        }
        for (node, said) in std::mem::take(&mut self.bus_said) {
            let (bus, all) = all.entry(self.root(node)).or_default();
            bus.place.clone_from(&said.place);
            all.push((node, said));
        }
        let mut done = Vec::new();
        for (mut bus, mut said) in all.into_values() {
            said.sort_by(|(_, a), (_, b)| b.kind.cmp(&a.kind).then_with(|| (&a.text, &a.id).cmp(&(&b.text, &b.id))));
            for (node, named) in said {
                for (key, name) in members(&named.text, &self.aliases).unwrap_or_default() {
                    let slot = self.slot(node, key);
                    let net = places.get(&self.root(slot)).copied();
                    // Another name of the bus has the same ones once more.
                    if !bus.members.iter().any(|m| m.name == name || net.is_some() && m.net == net) {
                        bus.members.push(Member { name, net });
                    }
                }
                bus.said.push(named);
            }
            done.push(bus);
        }
        done
    }
}

/// Where something is on a sheet.
#[derive(Default)]
struct Touching {
    points: HashMap<(Point, As), usize>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum As {
    Wire,
    /// With its members.
    Bus,
    /// Like a wire.
    BusItself,
}
impl Touching {
    fn at(&mut self, all: &mut All, p: Point, kind: As) -> usize {
        *self.points.entry((near(p), kind)).or_insert_with(|| all.node())
    }
    /// What holds on to a wire that ends there, and to a bus.
    fn pin(&mut self, all: &mut All, p: Point) -> usize {
        let node = self.at(all, p, As::Wire);
        if let Some(bus) = self.get(p, As::BusItself) {
            all.join(node, bus);
        }
        node
    }
    fn get(&self, p: Point, kind: As) -> Option<usize> {
        self.points.get(&(near(p), kind)).copied()
    }
}
/// KiCad counts in tenths of a micrometre here.
fn near(p: Point) -> Point {
    p.map(|v| (v as f64 / 100.0).round() as i64)
}
/// Whether it is on a line, and not at its ends.
fn inside(p: Point, [a, b]: [Point; 2]) -> bool {
    let ([x, y], [x1, y1], [x2, y2]) = (near(p), near(a), near(b));
    let between = |v: i64, a: i64, b: i64| a.min(b) <= v && v <= a.max(b);
    (x, y) != (x1, y1)
        && (x, y) != (x2, y2)
        && between(x, x1, x2)
        && between(y, y1, y2)
        && ((x - x1) * (y2 - y1) - (y - y1) * (x2 - x1)).abs() <= (x2 - x1).abs().max((y2 - y1).abs()) / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_go_on_with_two_letters() {
        assert_eq!([1, 26, 27, 52, 53].map(letter), ["A", "Z", "AA", "AZ", "BA"]);
    }

    #[test]
    fn a_pin_can_stand_for_several() {
        assert_eq!(numbers("7"), ["7"]);
        assert_eq!(numbers("[1, 3-5,B9-B10]"), ["1", "3", "4", "5", "B9", "B10"]);
        assert_eq!(numbers("[A1-B2]"), ["A1-B2"]);
    }
}
