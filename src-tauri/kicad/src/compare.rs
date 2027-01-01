//! What is another in a library than in the design that uses it, and what the design has of its own.

use crate::footprint::Mark;
use crate::item::words;
use crate::picture;
use crate::pins::natural;
use crate::sexpr::{List, Node};
use crate::symbol::{Draft, Item, listed};
use std::collections::BTreeMap;

/// KiCad counts in nanometres, and rounds them each time that something is turned.
const NEAR: f64 = 5.1e-6;
/// The middle of an arc is counted anew when it is turned.
const ARC: f64 = 1e-4;

pub(crate) fn same(a: f64, b: f64, near: f64) -> bool {
    (a - b).abs() < near
}
fn all_same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(*a, *b, NEAR))
}
fn angles(a: f64, b: f64) -> bool {
    let off = (a - b).rem_euclid(360.0);
    off.min(360.0 - off) < 2e-4
}

/// Lists without the order of what was drawn first, and without what doesn't count: an id, a net, and what is no more than usual.
pub(crate) fn alike(a: &List, b: &List, without: &[&str]) -> bool {
    // KiCad says that there is nothing to say of the zones on a layer once a pad was on the back.
    let usual = |l: &List| l.items.len() == 2 && l.atom(1).is_some_and(|a| a.text == "no" || (a.text == "-1" && l.name() == "zone_connect"));
    let counts = |n: &&Node| match n {
        Node::List(l) => !matches!(l.name(), "uuid" | "tstamp" | "locked") && !without.contains(&l.name()) && !usual(l),
        _ => true,
    };
    // Those of a part that was flipped are in another order.
    if a.name() == "layers" {
        return sorted(words(a)) == sorted(words(b));
    }
    // A picture that was turned or flipped is packed anew.
    if a.name() == "data" && b.name() == "data" {
        return picture::same(a, b);
    }
    let (mut x, mut y) = (a.items.iter().filter(counts), b.items.iter().filter(counts));
    loop {
        match (x.next(), y.next()) {
            (None, None) => return true,
            (Some(Node::List(a)), Some(Node::List(b))) if alike(a, b, without) => {}
            (Some(Node::Atom(a)), Some(Node::Atom(b))) if a.value() == b.value() => {}
            (Some(Node::Atom(a)), Some(Node::Atom(b))) if a.text.parse().ok().zip(b.text.parse().ok()).is_some_and(|(a, b)| same(a, b, NEAR)) => {}
            _ => return false,
        }
    }
}

/// A rectangle that was turned by 45° with its footprint is a polygon from then on.
fn box_of(it: &Mark) -> Option<[f64; 4]> {
    let (xs, ys): (Vec<f64>, Vec<f64>) = it.points.iter().map(|p| (p[0], p[1])).unzip();
    let ends = |all: &[f64]| all.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let ((left, right), (top, bottom)) = (ends(&xs), ends(&ys));
    let corner = |[x, y]: [f64; 2]| (same(x, left, NEAR) || same(x, right, NEAR)) && (same(y, top, NEAR) || same(y, bottom, NEAR));
    let level = |n: usize| {
        let ([a, b], [c, d]) = (it.points[n], it.points[(n + 1) % it.points.len()]);
        same(a, c, NEAR) != same(b, d, NEAR)
    };
    match &*it.kind {
        "rectangle" => Some([left, top, right, bottom]),
        "polygon" if it.points.len() == 4 && it.points.iter().all(|p| corner(*p)) && (0..4).all(level) => Some([left, top, right, bottom]),
        _ => None,
    }
}

pub(crate) fn sorted(mut all: Vec<String>) -> Vec<String> {
    all.sort();
    all
}

fn same_layers(a: &Mark, b: &Mark) -> bool {
    a.layers == b.layers || (a.layers.len() == b.layers.len() && sorted(a.layers.clone()) == sorted(b.layers.clone()))
}

fn plain_dash(dash: &str) -> &str {
    if matches!(dash, "" | "default") { "solid" } else { dash }
}
fn plain_fill(fill: &str) -> &str {
    match fill {
        "" | "none" => "no",
        "solid" => "yes",
        other => other,
    }
}

/// The places of something drawn, also if it was begun at its other end.
fn same_points(a: &Mark, b: &Mark) -> bool {
    if let (Some(a), Some(b)) = (box_of(a), box_of(b)) {
        return all_same(&a, &b);
    }
    if a.kind != b.kind || a.points.len() != b.points.len() {
        return false;
    }
    let near = if a.kind == "arc" { ARC } else { NEAR };
    let meet = |p: &[f64; 2], q: &[f64; 2]| same(p[0], q[0], near) && same(p[1], q[1], near);
    let both = |mut pairs: Box<dyn Iterator<Item = (&[f64; 2], &[f64; 2])> + '_>| pairs.all(|(p, q)| meet(p, q));
    both(Box::new(a.points.iter().zip(&b.points))) || (matches!(&*a.kind, "line" | "arc") && both(Box::new(a.points.iter().zip(b.points.iter().rev()))))
}

/// Something drawn, without its texts.
pub(crate) fn same_drawn(a: &Mark, b: &Mark) -> bool {
    same_layers(a, b)
        && same_points(a, b)
        && all_same(&[a.radius, a.width], &[b.radius, b.width])
        && plain_dash(&a.dash) == plain_dash(&b.dash)
        && plain_fill(&a.fill) == plain_fill(&b.fill)
}

/// Where a text is and how it looks.
pub(crate) fn same_look(a: &Mark, b: &Mark) -> bool {
    let list = |m: &Mark| [m.size, m.wide, m.thick];
    let place = |m: &Mark| m.points.iter().flatten().copied().collect::<Vec<_>>();
    same_layers(a, b)
        && all_same(&place(a), &place(b))
        && angles(a.angle, b.angle)
        && all_same(&list(a), &list(b))
        && (a.bold, a.italic, a.hidden, &a.justify) == (b.bold, b.italic, b.hidden, &b.justify)
}

/// What is another about a pad.
pub(crate) fn pad_differs(here: &Mark, there: &Mark, more: bool) -> Vec<&'static str> {
    let (a, b) = (here, there);
    let parts = a.parts.len() == b.parts.len() && a.parts.iter().zip(&b.parts).all(|(a, b)| same_drawn(a, b));
    let shape =
        (&a.shape, &a.cut, &a.anchor) == (&b.shape, &b.cut, &b.anchor) && all_same(&[a.round, a.chamfer, a.slant[0], a.slant[1]], &[b.round, b.chamfer, b.slant[0], b.slant[1]]);
    [
        ("place", same_points(a, b) && angles(a.angle, b.angle)),
        ("size", all_same(&a.sizes, &b.sizes)),
        ("shape", shape && parts),
        ("hole", all_same(&[a.hole, a.beside].concat(), &[b.hole, b.beside].concat()) && a.does == b.does),
        ("layers", same_layers(a, b)),
        ("rules", a.property == b.property && !more),
    ]
    .into_iter()
    .filter(|(_, same)| !same)
    .map(|(what, _)| what)
    .collect()
}

/// "place, size and shape"
pub(crate) fn joined(all: &[&str]) -> String {
    listed(&all.iter().map(|a| a.to_string()).collect::<Vec<_>>())
}

/// What is said about pads or pins, those with the same difference together.
#[derive(Default)]
pub(crate) struct Ends {
    pub new: Vec<String>,
    pub gone: Vec<String>,
    pub other: BTreeMap<Vec<&'static str>, Vec<String>>,
}

impl Ends {
    pub fn said(self, one: &str, many: &str) -> Vec<String> {
        let named = |mut all: Vec<String>| {
            all.sort_by(|a, b| natural(a, b));
            all.dedup();
            all.retain(|n| !n.is_empty());
            (all.len(), listed(&all))
        };
        let say = |all: Vec<String>, is: &str, are: &str| match named(all.clone()) {
            _ if all.is_empty() => None,
            (0, _) if all.len() == 1 => Some(format!("A {} without a number {is}.", one.to_lowercase())),
            (0, _) => Some(format!("{} {} without a number {are}.", all.len(), many.to_lowercase())),
            (1, name) => Some(format!("{one} {name} {is}.")),
            (_, names) => Some(format!("{many} {names} {are}.")),
        };
        let other = self.other.into_iter().filter_map(|(what, which)| {
            let (what, a) = (joined(&what), if what[0] == "rules" || what[0] == "layers" { "other" } else { "another" });
            say(which, &format!("has {a} {what}"), &format!("have {a} {what}"))
        });
        let mut all: Vec<String> = other.collect();
        all.extend(say(self.new, "is new", "are new"));
        all.extend(say(self.gone, "isn't there any more", "aren't there any more"));
        all
    }
}

/// The pairs of what is on both sides, with how far they are apart, the nearest first. Each is in one pair.
pub(crate) fn nearest<A, B>(here: &[A], there: &[B], far: impl Fn(&A, &B) -> Option<f64>) -> Vec<(usize, usize)> {
    let mut all: Vec<(f64, usize, usize)> = Vec::new();
    for (n, a) in here.iter().enumerate() {
        all.extend(there.iter().enumerate().filter_map(|(k, b)| Some((far(a, b)?, n, k))));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let (mut a, mut b) = (vec![false; here.len()], vec![false; there.len()]);
    let mut pairs = Vec::new();
    for (_, n, k) in all {
        if !a[n] && !b[k] {
            (a[n], b[k]) = (true, true);
            pairs.push((n, k));
        }
    }
    pairs
}
pub(crate) fn distance(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
    a.first().zip(b.first()).map_or(0.0, |(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]))
}

/// Something drawn in a symbol, without texts of its own that are fields.
pub(crate) fn same_item(a: &Item, b: &Item) -> bool {
    let list = |i: &Item| [i.angle, i.radius, i.width, i.length, i.size, i.number_size];
    let places = |i: &Item| i.points.iter().flatten().copied().collect::<Vec<_>>();
    let said = |i: &Item| (i.kind.clone(), i.unit, i.style, i.name.clone(), i.number.clone(), i.said.clone(), i.does.clone(), i.shape.clone(), i.justify.clone(), i.others.clone());
    said(a) == said(b)
        && all_same(&list(a), &list(b))
        && all_same(&places(a), &places(b))
        && (plain_dash(&a.dash), plain_fill(&a.fill)) == (plain_dash(&b.dash), plain_fill(&b.fill))
        && (a.bold, a.italic, a.hidden) == (b.bold, b.italic, b.hidden)
}

pub(crate) fn pin_differs(a: &Item, b: &Item) -> Vec<&'static str> {
    let others = a.others == b.others;
    [
        ("name", a.name == b.name),
        ("type", a.does == b.does && others),
        ("place", all_same(&a.points.concat(), &b.points.concat()) && angles(a.angle, b.angle)),
        ("look", a.shape == b.shape && a.hidden == b.hidden && all_same(&[a.length, a.size, a.number_size], &[b.length, b.size, b.number_size])),
    ]
    .into_iter()
    .filter(|(_, same)| !same)
    .map(|(what, _)| what)
    .collect()
}

/// What is another about the symbol that a sheet has, in the library. Both are whole ones.
pub(crate) fn symbol_differs(here: &Draft, there: &Draft) -> Vec<String> {
    let pins = |d: &Draft| d.items.iter().filter(|i| i.kind == "pin").cloned().collect::<Vec<_>>();
    let (a, b) = (pins(here), pins(there));
    let pairs = nearest(&a, &b, |a, b| ((&a.number, a.unit, a.style) == (&b.number, b.unit, b.style)).then(|| distance(&a.points, &b.points)));
    let mut ends = Ends::default();
    for (n, k) in &pairs {
        let what = pin_differs(&a[*n], &b[*k]);
        if !what.is_empty() {
            ends.other.entry(what).or_default().push(a[*n].number.clone());
        }
    }
    let left = |all: &[Item], used: Vec<usize>| all.iter().enumerate().filter(|(n, _)| !used.contains(n)).map(|(_, p)| p.number.clone()).collect();
    ends.gone = left(&a, pairs.iter().map(|p| p.0).collect());
    ends.new = left(&b, pairs.iter().map(|p| p.1).collect());
    let mut all = ends.said("Pin", "Pins");
    let (only_a, only_b) = only(&here.items, &there.items, same_item);
    let drawn = |all: &[Item], which: &[usize]| which.iter().any(|n| all[*n].kind != "pin");
    let shown = |d: &Draft| (d.numbers_hidden, d.names_hidden, d.names_hidden || d.names_offset == 0.0, d.power.clone(), d.demorgan, d.styles.clone());
    if drawn(&here.items, &only_a) || drawn(&there.items, &only_b) || shown(here) != shown(there) || !same(here.names_offset, there.names_offset, NEAR) {
        all.push("It is drawn in another way.".into());
    }
    let said = |d: &Draft, name: &str| d.fields.iter().find(|f| f.name == name).map(|f| f.said.clone()).unwrap_or_default();
    let mut names: Vec<&str> = there.fields.iter().chain(&here.fields).map(|f| &*f.name).filter(|n| said(here, n) != said(there, n)).collect();
    let mut seen = std::collections::HashSet::new();
    names.retain(|n| seen.insert(*n));
    let called = names
        .iter()
        .map(|n| match *n {
            "ki_keywords" => "keywords",
            "ki_fp_filters" => "footprints that fit",
            "ki_description" => "Description",
            other => other,
        })
        .collect::<Vec<_>>();
    match called.len() {
        0 => {}
        1 => all.push(format!("It says something else in {}.", called[0])),
        _ => all.push(format!("It says something else in {}.", joined(&called))),
    }
    let usual = |d: &Draft| [d.exclude_from_sim.unwrap_or(false), d.in_bom.unwrap_or(true), d.on_board.unwrap_or(true), d.in_pos_files.unwrap_or(true), d.jumpers.unwrap_or(false)];
    if usual(here) != usual(there) {
        all.push("It has other rules for the parts list, the board or the simulation.".into());
    }
    all
}

/// The ones that only one of the sides has.
pub(crate) fn only<T>(here: &[T], there: &[T], same: impl Fn(&T, &T) -> bool) -> (Vec<usize>, Vec<usize>) {
    let mut left: Vec<usize> = (0..there.len()).collect();
    let mut gone = Vec::new();
    for (n, a) in here.iter().enumerate() {
        match left.iter().position(|k| same(a, &there[*k])) {
            Some(at) => _ = left.remove(at),
            None => gone.push(n),
        }
    }
    (gone, left)
}

/// What KiCad says about a whole footprint, without what belongs to the design: whether it is in the parts list, for one.
pub(crate) const OF_DESIGN: [&str; 4] = ["exclude_from_pos_files", "exclude_from_bom", "board_only", "dnp"];
pub(crate) fn attributes(list: &List) -> (Vec<String>, Vec<String>) {
    list.get("attr").map(words).unwrap_or_default().into_iter().partition(|w| OF_DESIGN.contains(&&**w))
}
