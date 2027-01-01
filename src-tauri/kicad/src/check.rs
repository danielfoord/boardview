//! What is probably wrong with a footprint, and the outlines of pads to measure between.

use crate::footprint::{Mark, Pattern};
use crate::pins::natural;
use crate::symbol::{Complaint, listed};
use std::collections::BTreeMap;

type P = [f64; 2];

/// Pads of different parts of a circuit that are closer than this are more than most makers of boards can keep apart.
const CLOSE: f64 = 0.1;
/// Lines of a courtyard that are this close meet.
const MEET: f64 = 0.01;
/// How many corners a whole circle gets.
const ROUND: usize = 48;

fn corner(all: &mut Vec<P>, [x, y]: P, r: f64, from: usize) {
    for n in 0..=ROUND / 4 {
        let a = (from * ROUND / 4 + n) as f64 * std::f64::consts::TAU / ROUND as f64;
        all.push([x + r * a.cos(), y + r * a.sin()]);
    }
}

/// A rectangle around its middle with round corners, with the clock from the bottom right. What is in `cut` is cut off straight.
fn rounded([w, h]: P, r: f64, chamfer: f64, cut: &[String]) -> Vec<P> {
    let (x, y, mut all) = (w / 2.0, h / 2.0, Vec::new());
    for (n, (name, [u, v])) in [("bottom_right", [x, y]), ("bottom_left", [-x, y]), ("top_left", [-x, -y]), ("top_right", [x, -y])].into_iter().enumerate() {
        let (a, b) = (u.signum(), v.signum());
        if chamfer > 0.0 && cut.iter().any(|c| c == name) {
            let ends = [[u, v - b * chamfer], [u - a * chamfer, v]];
            all.extend(if n % 2 == 0 { ends } else { [ends[1], ends[0]] });
        } else if r > 0.0 {
            corner(&mut all, [u - a * r, v - b * r], r, n);
        } else {
            all.push([u, v]);
        }
    }
    all
}

/// A line with a width as what is around it.
fn thick(points: &[P], width: f64) -> Vec<Vec<P>> {
    points
        .windows(2)
        .map(|ends| {
            let ([a, b], [c, d]) = (ends[0], ends[1]);
            let (long, turn) = ((c - a).hypot(d - b), (d - b).atan2(c - a));
            let all = rounded([long + width, width], width / 2.0, 0.0, &[]);
            all.into_iter().map(|[x, y]| [(a + c) / 2.0 + x * turn.cos() - y * turn.sin(), (b + d) / 2.0 + x * turn.sin() + y * turn.cos()]).collect()
        })
        .collect()
}

pub(crate) fn arc(points: &[P]) -> Vec<P> {
    let [[a, b], [c, d], [e, f]] = points else { return points.to_vec() };
    let twice = 2.0 * (a * (d - f) + c * (f - b) + e * (b - d));
    if twice.abs() < 1e-9 {
        return points.to_vec();
    }
    let [p, q, r] = [a * a + b * b, c * c + d * d, e * e + f * f];
    let [x, y] = [(p * (d - f) + q * (f - b) + r * (b - d)) / twice, (p * (e - c) + q * (a - e) + r * (c - a)) / twice];
    let tau = std::f64::consts::TAU;
    let turn = |[u, v]: P| (v - y).atan2(u - x);
    let from = turn(points[0]);
    let to = |p: P| (turn(p) - from).rem_euclid(tau);
    let all = if to(points[1]) < to(points[2]) { to(points[2]) } else { to(points[2]) - tau };
    let (r, n) = ((a - x).hypot(b - y), ((all.abs() / tau * ROUND as f64).ceil() as usize).max(2));
    (0..=n).map(|k| from + all * k as f64 / n as f64).map(|t| [x + r * t.cos(), y + r * t.sin()]).collect()
}

/// What is covered by a part of a custom pad.
fn part(it: &Mark) -> Vec<Vec<P>> {
    let filled = it.fill == "yes";
    let closed = |all: Vec<P>| {
        let mut line = all.clone();
        line.extend(all.first().copied());
        let mut covered = thick(&line, it.width.max(1e-6));
        if filled {
            covered.push(all);
        }
        covered
    };
    match (&*it.kind, &it.points[..]) {
        ("polygon", all) => closed(all.to_vec()),
        ("rectangle", [[a, b], [c, d]]) => closed(vec![[*a, *b], [*c, *b], [*c, *d], [*a, *d]]),
        ("circle", [[x, y]]) => closed((0..ROUND).map(|n| n as f64 * std::f64::consts::TAU / ROUND as f64).map(|t| [x + it.radius * t.cos(), y + it.radius * t.sin()]).collect()),
        ("arc", all) => thick(&arc(all), it.width),
        (_, all) => thick(all, it.width),
    }
}

/// What a pad covers, as polygons in the footprint.
pub fn outline(pad: &Mark) -> Vec<Vec<P>> {
    let [w, h] = pad.sizes;
    let short = w.min(h);
    let all = match &*pad.shape {
        "circle" => vec![rounded([w, w], w / 2.0, 0.0, &[])],
        "oval" => vec![rounded([w, h], short / 2.0, 0.0, &[])],
        "roundrect" => vec![rounded([w, h], short * pad.round.min(0.5), short * pad.chamfer.min(0.5), &pad.cut)],
        "trapezoid" => {
            let ([x, y], [u, v]) = ([w / 2.0, h / 2.0], [pad.slant[1] / 2.0, pad.slant[0] / 2.0]);
            vec![vec![[-x - v, y + u], [x + v, y - u], [x - v, -y + u], [-x + v, -y - u]]]
        }
        "custom" => {
            let mut all: Vec<_> = pad.parts.iter().flat_map(part).collect();
            all.push(if pad.anchor == "rect" { rounded([w, h], 0.0, 0.0, &[]) } else { rounded([w, w], w / 2.0, 0.0, &[]) });
            all
        }
        _ => vec![rounded([w, h], 0.0, 0.0, &[])],
    };
    let ([x, y], t) = (pad.points.first().copied().unwrap_or_default(), pad.angle.to_radians());
    let place = |[u, v]: P| {
        let [u, v] = [u + pad.beside[0], v + pad.beside[1]];
        [x + u * t.cos() + v * t.sin(), y - u * t.sin() + v * t.cos()]
    };
    all.into_iter().map(|one| one.into_iter().map(place).collect()).collect()
}

fn inside(all: &[P], [x, y]: P) -> bool {
    let mut is = false;
    for (n, [a, b]) in all.iter().enumerate() {
        let [c, d] = all[(n + 1) % all.len()];
        if (*b > y) != (d > y) && x < (c - a) * (y - b) / (d - b) + a {
            is = !is;
        }
    }
    is
}

fn to_line([x, y]: P, [a, b]: P, [c, d]: P) -> f64 {
    let (u, v) = (c - a, d - b);
    let long = u * u + v * v;
    let t = if long > 0.0 { (((x - a) * u + (y - b) * v) / long).clamp(0.0, 1.0) } else { 0.0 };
    (x - a - t * u).hypot(y - b - t * v)
}

fn cross(a: P, b: P, c: P, d: P) -> bool {
    let side = |[p, q]: P, [r, s]: P, [t, u]: P| (r - p) * (u - q) - (s - q) * (t - p);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// How far two polygons are apart. 0 if they touch.
fn apart(a: &[P], b: &[P]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return f64::MAX;
    }
    if inside(a, b[0]) || inside(b, a[0]) {
        return 0.0;
    }
    let sides = |all: &[P]| (0..all.len()).map(|n| (all[n], all[(n + 1) % all.len()])).collect::<Vec<_>>();
    let mut least = f64::MAX;
    for (p, q) in sides(a) {
        for (r, s) in sides(b) {
            if cross(p, q, r, s) {
                return 0.0;
            }
            least = least.min(to_line(p, r, s)).min(to_line(q, r, s)).min(to_line(r, p, q)).min(to_line(s, p, q));
        }
    }
    least
}

pub(crate) fn extent<'a>(all: impl IntoIterator<Item = &'a P>) -> Option<[f64; 4]> {
    all.into_iter().fold(None, |e: Option<[f64; 4]>, [x, y]| Some(e.map_or([*x, *y, *x, *y], |[a, b, c, d]| [a.min(*x), b.min(*y), c.max(*x), d.max(*y)])))
}

fn sides(pad: &Mark) -> [bool; 2] {
    ["F.Cu", "B.Cu"].map(|side| pad.layers.iter().any(|l| l == side || l == "*.Cu"))
}

/// Whether the lines of a courtyard go all around: each end is that of another one.
fn is_closed(all: &[&Mark]) -> bool {
    let ends: Vec<P> = all.iter().filter(|m| matches!(&*m.kind, "line" | "arc")).flat_map(|m| m.points.first().into_iter().chain(m.points.last())).copied().collect();
    ends.iter().enumerate().all(|(n, [x, y])| ends.iter().enumerate().any(|(k, [u, v])| n != k && (x - u).hypot(y - v) <= MEET))
}

/// What KiCad's own check would say, and what else is probably wrong.
pub fn faults(it: &Pattern) -> Vec<Complaint> {
    let mut all: Vec<Complaint> = Vec::new();
    let pads: Vec<_> = it.pads().collect();
    let copper: Vec<_> = pads.iter().copied().filter(|(_, p)| sides(p) != [false; 2] && p.does != "np_thru_hole").collect();
    let name = |p: &Mark| if p.number.is_empty() { "without a number".to_string() } else { p.number.clone() };
    let mut about = |which: Vec<(usize, &Mark)>, one: &str, more: &str| {
        if !which.is_empty() {
            let mut names: Vec<_> = which.iter().map(|(_, p)| name(p)).collect();
            names.sort_by(|a, b| natural(a, b));
            names.dedup();
            let what = if which.len() == 1 { format!("Pad {} {one}", names[0]) } else { format!("Pads {} {more}", listed(&names)) };
            all.push(Complaint { what, items: which.iter().map(|(n, _)| *n).collect() });
        }
    };
    let none: Vec<_> = copper.iter().copied().filter(|(_, p)| p.number.is_empty() && p.property != "pad_prop_mechanical").collect();
    let count = none.len();
    about(pads.iter().copied().filter(|(_, p)| p.does.contains("thru_hole") && (p.hole[0] <= 0.0 || p.hole[1] <= 0.0)).collect(), "has no hole.", "have no hole.");
    about(
        pads.iter().copied().filter(|(_, p)| !p.does.contains("thru_hole") && p.hole[0] > 0.0).collect(),
        "has a hole, and its type says that it has none.",
        "have a hole, and their type says that they have none.",
    );
    about(pads.iter().copied().filter(|(_, p)| p.sizes[0] <= 0.0 || p.sizes[1] <= 0.0).collect(), "has no size.", "have no size.");
    let thin = |p: &Mark| {
        p.does == "thru_hole"
            && p.shape != "custom"
            && p.beside == [0.0; 2]
            && p.hole[0] > 0.0
            && (p.hole[0] >= p.sizes[0] || p.hole[1] >= p.sizes[1])
            && p.property != "pad_prop_castellated"
    };
    about(copper.iter().copied().filter(|(_, p)| thin(p)).collect(), "has a hole that is as large as its copper.", "have holes that are as large as their copper.");
    if count > 0 {
        let what = if count == 1 { "A pad has no number.".into() } else { format!("{count} pads have no number.") };
        all.push(Complaint { what, items: none.iter().map(|(n, _)| *n).collect() });
    }

    // Which ones are too close, by pairs of numbers.
    let shapes: Vec<_> = copper.iter().map(|(_, p)| outline(p)).map(|o| (extent(o.iter().flatten()).unwrap_or_default(), o)).collect();
    let tied = |a: &str, b: &str| it.ties.iter().any(|t| [a, b].iter().all(|n| t.split(',').any(|o| o.trim() == *n)));
    let (mut close, mut touch) = (BTreeMap::new(), Vec::new());
    for (n, (i, a)) in copper.iter().enumerate() {
        for (k, (j, b)) in copper.iter().enumerate().skip(n + 1) {
            let (p, q) = (shapes[n].0, shapes[k].0);
            let beside = p[0] - CLOSE >= q[2] || q[0] - CLOSE >= p[2] || p[1] - CLOSE >= q[3] || q[1] - CLOSE >= p[3];
            let meets = sides(a).iter().zip(sides(b)).any(|(x, y)| *x && y);
            if beside || !meets || a.number == b.number || tied(&a.number, &b.number) {
                continue;
            }
            let far = shapes[n].1.iter().flat_map(|x| shapes[k].1.iter().map(|y| apart(x, y))).fold(f64::MAX, f64::min);
            if far <= 1e-6 {
                touch.extend([(*i, *a), (*j, *b)]);
            } else if far < CLOSE - 1e-6 {
                close.entry((far * 1000.0).round() as i64).or_insert_with(Vec::new).extend([(*i, *a), (*j, *b)]);
            }
        }
    }
    let once = |mut all: Vec<(usize, &Mark)>| {
        all.sort_by_key(|(n, _)| *n);
        all.dedup_by_key(|(n, _)| *n);
        let mut names: Vec<_> = all.iter().map(|(_, p)| name(p)).collect();
        names.sort_by(|a, b| natural(a, b));
        names.dedup();
        (listed(&names), all.iter().map(|(n, _)| *n).collect::<Vec<_>>())
    };
    if !touch.is_empty() {
        let (names, items) = once(touch);
        all.push(Complaint { what: format!("Pads {names} touch each other."), items });
    }
    if let Some((least, _)) = close.iter().next() {
        let least = *least as f64 / 1000.0;
        let (names, items) = once(close.into_values().flatten().collect());
        all.push(Complaint { what: format!("Pads {names} are only {least} mm apart."), items });
    }

    // KiCad looks at what the part is soldered with. Pads for its heat, and those of its housing, don't count.
    let counts =
        |p: &&(usize, &Mark)| !["pad_prop_heatsink", "pad_prop_castellated", "pad_prop_mechanical", "pad_prop_fiducial_glob", "pad_prop_fiducial_loc"].contains(&&*p.1.property);
    let (holes, flat) = (copper.iter().filter(counts).any(|(_, p)| p.does == "thru_hole"), copper.iter().filter(counts).any(|(_, p)| p.does == "smd"));
    let wanted = if holes {
        "through_hole"
    } else if flat {
        "smd"
    } else {
        ""
    };
    if !wanted.is_empty() && !it.mount.is_empty() && it.mount != wanted {
        let what = if holes {
            "It says that it is surface-mounted, and has pads with holes. Pads that are only for heat can say so."
        } else {
            "It says that it has pins through the board, and no pad has a hole."
        };
        all.push(Complaint { what: what.into(), items: vec![] });
    }
    let yards: Vec<Vec<&Mark>> = ["F.CrtYd", "B.CrtYd"]
        .iter()
        .map(|side| it.items.iter().filter(|m| m.layers.first().is_some_and(|l| l == side) && !matches!(&*m.kind, "text" | "property")).collect())
        .collect();
    if yards.iter().all(|y| y.is_empty()) {
        if !it.flags.iter().any(|f| f == "allow_missing_courtyard") && !pads.is_empty() {
            all.push(Complaint { what: "It has no courtyard, the room that it takes on the board.".into(), items: vec![] });
        }
    } else if let Some(open) = yards.iter().find(|y| !is_closed(y)) {
        let items = it.items.iter().enumerate().filter(|(_, m)| open.iter().any(|o| std::ptr::eq(*o, *m))).map(|(n, _)| n).collect();
        all.push(Complaint { what: "The courtyard isn't closed.".into(), items });
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(number: &str, x: f64) -> Mark {
        let layers = ["F.Cu", "F.Mask", "F.Paste"].map(String::from).to_vec();
        Mark { kind: "pad".into(), number: number.into(), does: "smd".into(), shape: "rect".into(), points: vec![[x, 0.0]], sizes: [1.0, 1.0], layers, ..Mark::default() }
    }

    #[test]
    fn what_is_probably_wrong_with_a_footprint_is_said() {
        let yard = |points: &[P]| Mark { kind: "line".into(), points: points.to_vec(), width: 0.05, layers: vec!["F.CrtYd".into()], ..Mark::default() };
        let said =
            |items: &[Mark], more: Pattern| faults(&Pattern { mount: "smd".into(), items: items.to_vec(), ..more }).into_iter().map(|c| (c.what, c.items)).collect::<Vec<_>>();
        let around = [[-2.0, -2.0], [9.0, -2.0], [9.0, 2.0], [-2.0, 2.0], [-2.0, -2.0]];
        let closed: Vec<Mark> = around.windows(2).map(yard).collect();
        let with = |pads: &[Mark]| [&closed[..], pads].concat();
        let none = Pattern::default;

        assert_eq!(said(&with(&[pad("1", 0.0), pad("2", 1.1)]), none()), []);
        let close = vec![("Pads 1 and 2 are only 0.05 mm apart.".to_string(), vec![4, 5])];
        assert_eq!(said(&with(&[pad("1", 0.0), pad("2", 1.05)]), none()), close);
        let touch = vec![("Pads 1 and 2 touch each other.".to_string(), vec![4, 5])];
        assert_eq!(said(&with(&[pad("1", 0.0), pad("2", 0.9), pad("3", 4.0)]), none()), touch);
        // The same number, another side, or tied on purpose.
        assert_eq!(said(&with(&[pad("1", 0.0), pad("1", 0.9)]), none()), []);
        let back = Mark { layers: vec!["B.Cu".into()], ..pad("2", 0.9) };
        assert_eq!(said(&with(&[pad("1", 0.0), back]), none()), []);
        assert_eq!(said(&with(&[pad("1", 0.0), pad("2", 0.9)]), Pattern { ties: vec!["1, 2".into()], ..none() }), []);

        assert_eq!(said(&with(&[pad("", 0.0)]), none()), [("A pad has no number.".to_string(), vec![4])]);
        let all = vec!["*.Cu".to_string()];
        let pin = Mark { does: "thru_hole".into(), hole: [1.0, 1.0], layers: all, ..pad("1", 0.0) };
        let wrong = said(&with(std::slice::from_ref(&pin)), none());
        assert_eq!(wrong[0], ("Pad 1 has a hole that is as large as its copper.".to_string(), vec![4]));
        assert!(wrong[1].0.starts_with("It says that it is surface-mounted"), "{wrong:?}");
        assert_eq!(said(&with(&[Mark { hole: [0.0; 2], ..pin }]), none())[0].0, "Pad 1 has no hole.");

        let missing = "It has no courtyard, the room that it takes on the board.";
        assert_eq!(said(&[pad("1", 0.0)], none()), [(missing.to_string(), vec![])]);
        assert_eq!(said(&[pad("1", 0.0)], Pattern { flags: vec!["allow_missing_courtyard".into()], ..none() }), []);
        let open = [&closed[1..], &[pad("1", 0.0)]].concat();
        assert_eq!(said(&open, none()), [("The courtyard isn't closed.".to_string(), vec![0, 1, 2])]);
    }
}
