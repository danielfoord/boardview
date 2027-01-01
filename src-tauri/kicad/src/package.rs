//! Footprints from the measurements in a datasheet: of the part, for which IPC-7351 says how large its pads have to be, or of
//! the pads that the datasheet wants. And several pads from one, in rows, in a grid or around a circle.

use crate::check::{extent, outline};
use crate::footprint::{Mark, Pattern};
use crate::pins::natural;
use serde::{Deserialize, Serialize};

type P = [f64; 2];

/// The least and the most that something measures.
pub type Range = [f64; 2];

/// How exactly boards are made, and parts are put down on them.
const MADE: f64 = 0.1;
const PUT: f64 = 0.05;
/// How far copper is from the pad in the middle, and lines on the silkscreen from any pad.
const APART: f64 = 0.2;
const SILK: f64 = 0.12;
/// Letters that the rows of a grid of balls don't have.
const NO_ROW: &str = "IOQSXZ";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Measures {
    /// "two" ends, as a resistor has. "rows" and "sides" with leads at two and at four sides. "holes" for pins through the board, and "balls" for a grid of them.
    pub kind: String,
    /// All of them. Of holes and balls those in a column.
    pub pins: usize,
    /// At four sides how many are at the top, if that isn't as many as at the left. Of holes and balls how many columns.
    pub across: usize,
    pub pitch: f64,
    /// Of holes, how far the columns are apart.
    pub between: f64,
    /// Across and down.
    pub body: [Range; 2],
    /// From the end of a lead to the end of that at the other side, across and down. Nothing if leads end with the body.
    pub span: [Range; 2],
    /// How wide a lead is, and how much of it is soldered. Of holes and balls its diameter.
    pub lead: [Range; 2],
    /// The datasheet's own pads, if they are to be used: how wide they are and how long, and from middle to middle, across and down.
    pub pad: P,
    pub apart: P,
    /// The pad in the middle, if there is one.
    pub thermal: P,
    /// How many holes are in there, across and down, with the diameters of the hole and of its copper.
    pub vias: [usize; 2],
    pub via: P,
    /// The first end is marked, as that of a diode is.
    pub marked: bool,
    /// How holes are counted: "around", or else "across" from one column to the other.
    pub count: String,
    /// How many columns and rows have no balls, in the middle.
    pub empty: [usize; 2],
}

fn round(v: f64, to: f64) -> f64 {
    ((v / to).round() * to * 1e6).round() / 1e6 + 0.0
}
fn middle([a, b]: Range) -> f64 {
    (a + b) / 2.0
}
fn wide([a, b]: Range) -> f64 {
    b - a
}
/// Tolerances that have nothing to do with each other rarely all go the same way.
fn together(all: &[f64]) -> f64 {
    all.iter().map(|v| v * v).sum::<f64>().sqrt()
}

/// How much solder there is to be at the end of a lead, at its other end, and beside it.
type Solder = [f64; 3];

/// How long and how wide a pad is, and how far it is from that at the other side, from middle to middle.
fn land(span: Range, long: Range, lead: Range, [toe, heel, side]: Solder, least: f64) -> [f64; 3] {
    let outer = span[0] + 2.0 * toe + together(&[wide(span), MADE, PUT]);
    let inside = [span[0] - 2.0 * long[1], span[1] - 2.0 * long[0]];
    let likely = together(&[wide(span), wide(long), wide(long)]);
    let inner = inside[1] - (wide(inside) - likely) / 2.0 - 2.0 * heel - together(&[likely, MADE, PUT]);
    let across = lead[0] + 2.0 * side + together(&[wide(lead), MADE, PUT]);
    let (outer, inner) = (round(outer, 0.05), round(inner.max(least), 0.05));
    [(outer - inner) / 2.0, round(across, 0.05), (outer + inner) / 2.0]
}

fn solder(it: &Measures) -> Solder {
    let bent = it.span.iter().zip(&it.body).any(|(s, b)| s[1] > b[1] + 0.2);
    match &*it.kind {
        "two" if middle(it.body[0]) < 1.6 => [0.2, -0.05, 0.0],
        "two" => [0.35, -0.05, 0.0],
        _ if !bent => [0.3, 0.0, -0.04],
        _ if it.pitch > 0.625 => [0.35, 0.35, 0.03],
        _ => [0.35, 0.35, -0.02],
    }
}

fn layers(all: &[&str]) -> Vec<String> {
    all.iter().map(|l| l.to_string()).collect()
}
fn rounded(sizes: P) -> f64 {
    // Large pads don't need corners that are as large.
    (0.25 / sizes[0].min(sizes[1]).max(1e-6)).min(0.25)
}
fn flat(number: impl ToString, at: P, sizes: P) -> Mark {
    Mark {
        kind: "pad".into(),
        number: number.to_string(),
        does: "smd".into(),
        shape: "roundrect".into(),
        points: vec![at.map(|v| round(v, 1e-4))],
        sizes: sizes.map(|v| round(v, 1e-4)),
        round: round(rounded(sizes), 1e-6),
        layers: layers(&["F.Cu", "F.Mask", "F.Paste"]),
        ..Mark::default()
    }
}
fn through(number: impl ToString, at: P, size: f64, hole: f64, first: bool) -> Mark {
    Mark {
        does: "thru_hole".into(),
        shape: if first { "rect" } else { "circle" }.into(),
        round: 0.0,
        hole: [hole; 2],
        layers: layers(&["*.Cu", "*.Mask"]),
        ..flat(number, at, [size; 2])
    }
}
fn line(a: P, b: P, width: f64, layer: &str) -> Mark {
    Mark {
        kind: "line".into(),
        points: vec![a, b].into_iter().map(|p| p.map(|v| round(v, 1e-3))).collect(),
        width,
        dash: "solid".into(),
        layers: layers(&[layer]),
        ..Mark::default()
    }
}

/// The name of a row of balls: A to Y without some, then AA.
fn letters(mut n: usize) -> String {
    let all: Vec<char> = ('A'..='Z').filter(|c| !NO_ROW.contains(*c)).collect();
    let mut name = vec![all[n % all.len()]];
    while n >= all.len() {
        n = n / all.len() - 1;
        name.insert(0, all[n % all.len()]);
    }
    name.into_iter().collect()
}

/// The pads for the leads, in the order of their numbers.
fn pads(it: &Measures) -> Vec<Mark> {
    let least = |axis: usize| if it.thermal[axis] > 0.0 { it.thermal[axis] + 2.0 * APART } else { 0.0 };
    // A side's pads, from the first one on: how far from the middle, how long and how wide.
    let side = |axis: usize| {
        if it.pad[0] > 0.0 && it.pad[1] > 0.0 {
            return [it.pad[1], it.pad[0], it.apart[axis]];
        }
        let span = if it.span[axis][1] > 0.0 { it.span[axis] } else { it.body[axis] };
        land(span, it.lead[1], it.lead[0], solder(it), least(axis))
    };
    let along = |n: usize, of: usize| (n as f64 - (of as f64 - 1.0) / 2.0) * it.pitch;
    match &*it.kind {
        "two" => {
            let [long, wide, apart] = side(0);
            [-1.0, 1.0].iter().enumerate().map(|(n, s)| flat(n + 1, [s * apart / 2.0, 0.0], [long, wide])).collect()
        }
        "rows" => {
            let ([long, wide, apart], left) = (side(0), it.pins.div_ceil(2));
            (0..it.pins)
                .map(|n| if n < left { [-apart / 2.0, along(n, left)] } else { [apart / 2.0, -along(n - left, it.pins - left)] })
                .enumerate()
                .map(|(n, at)| flat(n + 1, at, [long, wide]))
                .collect()
        }
        "sides" => {
            let across = if it.across > 0 { it.across } else { it.pins / 4 };
            let down = it.pins.saturating_sub(2 * across) / 2;
            let ([long, wide, apart], [high, narrow, over]) = (side(0), side(1));
            let left = (0..down).map(|n| ([-apart / 2.0, along(n, down)], [long, wide]));
            let bottom = (0..across).map(|n| ([along(n, across), over / 2.0], [narrow, high]));
            let right = (0..down).map(|n| ([apart / 2.0, -along(n, down)], [long, wide]));
            let top = (0..across).map(|n| ([-along(n, across), -over / 2.0], [narrow, high]));
            left.chain(bottom).chain(right).chain(top).enumerate().map(|(n, (at, sizes))| flat(n + 1, at, sizes)).collect()
        }
        "holes" => {
            let (rows, columns) = (it.pins.max(1), it.across.max(1));
            // Room for the thickest pin to go in easily, and a ring around that.
            let hole = round(it.lead[0][1] + 0.2, 0.05);
            let size = if it.pad[0] > 0.0 { it.pad[0] } else { round((hole + 0.7).min(it.pitch - 0.25).max(hole + 0.3), 0.05) };
            let between = if it.between > 0.0 { it.between } else { it.pitch };
            let mut all = Vec::new();
            for column in 0..columns {
                for row in 0..rows {
                    let number = if it.count == "around" && columns == 2 { if column == 0 { row + 1 } else { 2 * rows - row } } else { row * columns + column + 1 };
                    all.push(through(number, [column as f64 * between, row as f64 * it.pitch], size, hole, number == 1));
                }
            }
            all
        }
        _ => {
            let (rows, columns) = (it.pins.max(1), it.across.max(1));
            // Pads are smaller than the balls that melt around them.
            let ball = middle(it.lead[0]);
            let size = if it.pad[0] > 0.0 { it.pad[0] } else { round(ball * if ball > 0.35 { 0.8 } else { 0.85 }, 0.01) };
            let gap = |n: usize, of: usize, none: usize| n >= (of - none.min(of)).div_ceil(2) && n < (of - none.min(of)).div_ceil(2) + none;
            let mut all = Vec::new();
            for row in 0..rows {
                for column in (0..columns).filter(|c| !(gap(*c, columns, it.empty[0]) && gap(row, rows, it.empty[1]))) {
                    let round =
                        Mark { shape: "circle".into(), round: 0.0, ..flat(format!("{}{}", letters(row), column + 1), [along(column, columns), along(row, rows)], [size; 2]) };
                    all.push(round);
                }
            }
            all
        }
    }
}

/// The pad in the middle, with solder paste on about two thirds of it, so that the part doesn't float, and holes for the heat.
fn thermal(it: &Measures, number: &str) -> Vec<Mark> {
    let [w, h] = it.thermal;
    if w <= 0.0 || h <= 0.0 {
        return vec![];
    }
    let heat = |mark: Mark| Mark { property: "pad_prop_heatsink".into(), ..mark };
    let plain = |sizes: P, on: &[&str]| heat(Mark { shape: "rect".into(), round: 0.0, zone: Some(2), layers: layers(on), ..flat(number, [0.0; 2], sizes) });
    let mut all = vec![plain(it.thermal, &["F.Cu", "F.Mask"])];
    let windows = it.thermal.map(|v| ((v / 1.25).ceil() as usize).clamp(1, 10));
    let cells = [w / windows[0] as f64, h / windows[1] as f64];
    let place = |n: usize, of: usize, cell: f64| (n as f64 - (of as f64 - 1.0) / 2.0) * cell;
    for x in 0..windows[0] {
        for y in 0..windows[1] {
            let window = flat("", [place(x, windows[0], cells[0]), place(y, windows[1], cells[1])], cells.map(|c| round(c * 0.65f64.sqrt(), 0.01)));
            all.push(Mark { layers: layers(&["F.Paste"]), ..window });
        }
    }
    // The smallest hole that KiCad allows on a board unless it is told otherwise.
    let ([nx, ny], hole) = (it.vias, if it.via[0] > 0.0 { it.via[0] } else { 0.3 });
    let size = if it.via[1] > hole { it.via[1] } else { hole + 0.3 };
    if nx > 0 && ny > 0 {
        // All of their copper is on that of the pad.
        let step = [(w, nx), (h, ny)].map(|(long, n)| if n > 1 { round((long - size) / (n as f64 - 1.0), 0.01).min((long - size) / (n as f64 - 1.0)) } else { 0.0 });
        for x in 0..nx {
            for y in 0..ny {
                let via = through(number, [place(x, nx, step[0]), place(y, ny, step[1])], size, hole, false);
                all.push(heat(Mark { layers: layers(&["*.Cu"]), zone: Some(2), ..via }));
            }
        }
        all.push(plain(it.thermal, &["B.Cu"]));
    }
    all
}

/// The parts of a line that aren't on a pad, or too close to one.
fn beside(a: P, b: P, rooms: &[[f64; 4]]) -> Vec<(P, P)> {
    let axis = if a[1] == b[1] { 0 } else { 1 };
    let (from, to, across) = (a[axis].min(b[axis]), a[axis].max(b[axis]), a[1 - axis]);
    let mut taken: Vec<P> = rooms.iter().filter(|r| r[1 - axis] < across && across < r[3 - axis]).map(|r| [r[axis], r[axis + 2]]).collect();
    taken.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let (mut all, mut at) = (Vec::new(), from);
    for [start, end] in taken.into_iter().chain([[to, to]]) {
        if start.min(to) - at > 0.1 {
            let put = |v: f64| if axis == 0 { [v, across] } else { [across, v] };
            all.push((put(at), put(start.min(to))));
        }
        at = at.max(end);
    }
    all
}

/// The room that it takes on a board: a rectangle around everything.
fn courtyard(all: [f64; 4], more: f64) -> Mark {
    // Outwards to a hundredth.
    let [a, b, c, d] = [all[0] - more, all[1] - more, all[2] + more, all[3] + more];
    let (down, up) = (|v: f64| (v * 100.0 + 1e-6).floor() / 100.0, |v: f64| (v * 100.0 - 1e-6).ceil() / 100.0);
    Mark {
        kind: "rectangle".into(),
        points: vec![[down(a), down(b)], [up(c), up(d)]],
        width: 0.05,
        dash: "solid".into(),
        fill: "no".into(),
        layers: layers(&["F.CrtYd"]),
        ..Mark::default()
    }
}

/// A courtyard around what is there, in the place of the one that it has.
pub fn with_courtyard(it: &Pattern, more: f64) -> Pattern {
    let own = |m: &Mark| m.layers.iter().any(|l| l.ends_with(".CrtYd"));
    let mut points: Vec<P> = it.pads().flat_map(|(_, p)| outline(p)).flatten().collect();
    for m in it.items.iter().filter(|m| m.kind != "pad" && !own(m) && !matches!(&*m.kind, "text" | "property" | "text_box") && m.layers.iter().any(|l| l.ends_with(".Fab"))) {
        match (&*m.kind, m.points.first()) {
            ("circle", Some([x, y])) => points.extend([[x - m.radius, y - m.radius], [x + m.radius, y + m.radius]]),
            ("arc", _) => points.extend(crate::check::arc(&m.points)),
            _ => points.extend(&m.points),
        }
    }
    let mut new = it.clone();
    if let Some(all) = extent(&points) {
        new.items.retain(|m| !own(m));
        new.items.push(courtyard(all, more));
    }
    new
}

fn short(v: f64) -> String {
    crate::layout::number(round(v, 0.01))
}

/// What KiCad's own would be called about.
pub fn proposed_name(it: &Measures) -> String {
    let [w, h] = it.body.map(middle).map(short);
    let (pitch, pins) = (short(it.pitch), it.pins);
    let middle_pad =
        if it.thermal[0] > 0.0 { format!("_EP{}x{}mm{}", short(it.thermal[0]), short(it.thermal[1]), if it.vias[0] > 0 { "_ThermalVias" } else { "" }) } else { String::new() };
    let one = if it.thermal[0] > 0.0 { "-1EP" } else { "" };
    let bent = solder(it)[1] > 0.0;
    match &*it.kind {
        "two" => format!("{}_{w}x{h}mm", if it.marked { "D" } else { "Chip" }),
        "rows" => format!("{}-{pins}{one}_{w}x{h}mm_P{pitch}mm{middle_pad}", if bent { "SO" } else { "DFN" }),
        "sides" => format!("{}-{pins}{one}_{w}x{h}mm_P{pitch}mm{middle_pad}", if bent { "QFP" } else { "QFN" }),
        "holes" if it.count == "around" && it.across == 2 => format!("DIP-{}_W{}mm", 2 * pins, short(it.between)),
        "holes" => format!("Pins_{}x{pins:02}_P{pitch}mm", it.across.max(1)),
        _ => format!("BGA-{}_{w}x{h}mm_Layout{}x{pins}_P{pitch}mm", pads(it).len(), it.across.max(1)),
    }
}

/// Not more than there is on any part, whatever was typed.
fn within_reason(it: &Measures) -> Measures {
    let most = if matches!(&*it.kind, "holes" | "balls") { 200 } else { 2000 };
    Measures { pins: it.pins.min(most), across: it.across.min(500), vias: it.vias.map(|v| v.min(20)), empty: it.empty.map(|v| v.min(200)), ..it.clone() }
}

/// The footprint with these measurements. Its name, its words and its models stay.
pub fn package(draft: &Pattern, it: &Measures) -> Pattern {
    let it = &within_reason(it);
    let leads = pads(it);
    let last = leads.iter().map(|p| &*p.number).max_by(|a, b| natural(a, b)).unwrap_or("0");
    let number = if it.kind == "balls" { "EP".into() } else { (last.parse::<usize>().unwrap_or(0) + 1).to_string() };
    let (holes, mut items) = (it.kind == "holes", leads);
    if !holes {
        items.extend(thermal(it, &number));
    }
    let around = extent(items.iter().filter_map(|p| p.points.first())).unwrap_or_default();
    // Pins through the board count from the first one, and everything else from the middle.
    let center = if holes { [(around[0] + around[2]) / 2.0, (around[1] + around[3]) / 2.0] } else { [0.0; 2] };
    let body = it.body.map(middle);
    let room = |p: &Mark, more: f64| extent(outline(p).iter().flatten()).map(|[a, b, c, d]| [a - more, b - more, c + more, d + more]).unwrap_or_default();
    let copper: Vec<_> = items.iter().filter(|p| p.layers.iter().any(|l| l != "F.Paste")).cloned().collect();

    let mut drawn = Vec::new();
    let first = copper.first().cloned().unwrap_or_default();
    if body[0] > 0.0 && body[1] > 0.0 {
        let (l, t, r, b) = (center[0] - body[0] / 2.0, center[1] - body[1] / 2.0, center[0] + body[0] / 2.0, center[1] + body[1] / 2.0);
        // The body, without the corner where it begins.
        let cut = if it.kind == "two" && !it.marked { 0.0 } else { (body[0].min(body[1]) * 0.25).min(1.0) };
        let mut points = vec![[l + cut, t], [r, t], [r, b], [l, b], [l, t + cut]];
        points.dedup();
        points.iter_mut().for_each(|p| *p = p.map(|v| round(v, 1e-3)));
        drawn.push(Mark { kind: "polygon".into(), points, width: 0.1, dash: "solid".into(), fill: "no".into(), layers: layers(&["F.Fab"]), ..Mark::default() });

        // Around that on the silkscreen, where there is no pad.
        let (out, rooms) = (0.11, copper.iter().map(|p| room(p, APART + SILK / 2.0)).collect::<Vec<_>>());
        let (l, t, r, b) = (l - out, t - out, r + out, b + out);
        let pad = room(&first, APART + SILK / 2.0);
        if it.kind == "two" {
            let (top, bottom) = (t.min(if it.marked { pad[1] } else { t }), b.max(if it.marked { pad[3] } else { b }));
            let [from, to] = if it.marked { [pad[0], r] } else { [l, r] };
            for y in [top, bottom] {
                drawn.extend(beside([from, y], [to, y], if it.marked { &rooms[1..] } else { &rooms }).into_iter().map(|(a, b)| line(a, b, SILK, "F.SilkS")));
            }
            if it.marked {
                drawn.push(line([pad[0], top], [pad[0], bottom], SILK, "F.SilkS"));
            }
        } else {
            // An arrow at the first one: above it if it is out there, or at the corner.
            let at = first.points.first().copied().unwrap_or_default();
            let tip = if matches!(&*it.kind, "rows" | "sides") && at[0] < l - 0.24 && pad[1] > t + 0.4 { [at[0], pad[1]] } else { [l, t] };
            for (a, b) in [([l, t], [r, t]), ([r, t], [r, b]), ([l, b], [r, b]), ([l, t], [l, b])] {
                // At four sides the arrow has that corner to itself.
                let free = |(a, _): &(P, P)| it.kind != "sides" || *a != [l, t];
                drawn.extend(beside(a, b, &rooms).into_iter().filter(free).map(|(a, b)| line(a, b, SILK, "F.SilkS")));
            }
            let points = vec![tip, [tip[0] - 0.24, tip[1] - 0.33], [tip[0] + 0.24, tip[1] - 0.33]].into_iter().map(|p| p.map(|v| round(v, 1e-3))).collect();
            drawn.push(Mark { kind: "polygon".into(), points, width: SILK, dash: "solid".into(), fill: "yes".into(), layers: layers(&["F.SilkS"]), ..Mark::default() });
        }
    }
    let size = if body[0] > 0.0 { round((body[0].min(body[1]) * 0.25).clamp(0.25, 1.0), 0.01) } else { 1.0 };
    let text = Mark {
        kind: "text".into(),
        name: "user".into(),
        said: "${REFERENCE}".into(),
        points: vec![center],
        size,
        wide: size,
        thick: round(size * 0.15, 0.001),
        layers: layers(&["F.Fab"]),
        ..Mark::default()
    };
    drawn.push(text);

    let mut new = Pattern { items: items.into_iter().chain(drawn).collect(), mount: if holes { "through_hole" } else { "smd" }.into(), ..draft.clone() };
    let more = match &*it.kind {
        "two" if body[0] < 1.6 => 0.15,
        "balls" | "holes" => 0.5,
        _ => 0.25,
    };
    new = with_courtyard(&new, more);
    let yard = new.items.last().filter(|m| m.kind == "rectangle").map(|m| [m.points[0][1], m.points[1][1]]).unwrap_or([-1.0, 1.0]);
    for (name, y) in [("Reference", yard[0] - 1.0), ("Value", yard[1] + 1.0)] {
        if let Some(f) = new.fields.iter_mut().find(|f| f.name == name) {
            f.points = vec![[center[0], round(y, 1e-3)]];
        }
    }
    new
}

/// How a pad is repeated.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Repeat {
    /// "grid", or "circle". A row is a grid with one column.
    pub kind: String,
    pub columns: usize,
    pub rows: usize,
    pub pitch: P,
    /// Of a circle, and where on it the first one is, in degrees from the right against the clock.
    pub radius: f64,
    pub from: f64,
    /// Each one points away from the middle.
    pub turn: bool,
    /// With the clock.
    pub back: bool,
    /// "down" a column and then the next, "across" a row and then the next, "around" for two columns, or "letters" for A1, A2, B1.
    pub count: String,
}

/// Several like this one. It is the first one of a grid, and the middle of a circle.
pub fn repeated(pad: &Mark, how: &Repeat) -> Vec<Mark> {
    let [x, y] = pad.points.first().copied().unwrap_or_default();
    let digits = pad.number.len() - pad.number.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (before, from) = pad.number.split_at(pad.number.len() - digits);
    let from: usize = from.parse().unwrap_or(1);
    let like = |number: String, at: P, angle: f64| Mark {
        number,
        points: vec![at.map(|v| round(v, 1e-6))],
        angle: round(angle.rem_euclid(360.0), 1e-3),
        text: String::new(),
        ..pad.clone()
    };
    if how.kind == "circle" {
        let n = how.rows.max(1);
        return (0..n)
            .map(|k| how.from + 360.0 * k as f64 / n as f64 * if how.back { -1.0 } else { 1.0 })
            .enumerate()
            .map(|(k, degrees)| {
                let t = degrees.to_radians();
                like(format!("{before}{}", from + k), [x + how.radius * t.cos(), y - how.radius * t.sin()], if how.turn { pad.angle + degrees } else { pad.angle })
            })
            .collect();
    }
    let (columns, rows) = (how.columns.max(1), how.rows.max(1));
    let mut all = Vec::new();
    for column in 0..columns {
        for row in 0..rows {
            let number = match &*how.count {
                "across" => format!("{before}{}", from + row * columns + column),
                "around" if columns == 2 && column == 1 => format!("{before}{}", from + 2 * rows - 1 - row),
                "letters" => format!("{}{}", letters(row), from + column),
                _ => format!("{before}{}", from + column * rows + row),
            };
            all.push(like(number, [x + column as f64 * how.pitch[0], y + row as f64 * how.pitch[1]], pad.angle));
        }
    }
    all.sort_by(|a, b| natural(&a.number, &b.number));
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::faults;

    fn qfn() -> Measures {
        Measures {
            kind: "sides".into(),
            pins: 16,
            pitch: 0.5,
            body: [[2.9, 3.1]; 2],
            lead: [[0.18, 0.3], [0.3, 0.5]],
            thermal: [1.7, 1.7],
            vias: [3, 3],
            via: [0.2, 0.5],
            ..Measures::default()
        }
    }

    fn pad<'a>(it: &'a Pattern, number: &str) -> &'a Mark {
        it.pads().map(|(_, p)| p).find(|p| p.number == number).unwrap()
    }

    #[test]
    fn pads_are_as_large_as_those_of_kicads_librarians_for_the_same_measurements() {
        let it = package(&Pattern::new("Q"), &qfn());
        // KiCad's QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm_ThermalVias.
        assert_eq!((pad(&it, "1").points[0], pad(&it, "1").sizes), ([-1.4625, -0.75], [0.825, 0.25]));
        assert_eq!((pad(&it, "5").points[0], pad(&it, "5").sizes), ([-0.75, 1.4625], [0.25, 0.825]));
        assert_eq!((pad(&it, "9").points[0], pad(&it, "16").points[0]), ([1.4625, 0.75], [-0.75, -1.4625]));
        let via = it.pads().map(|(_, p)| p).find(|p| p.does == "thru_hole").unwrap();
        assert_eq!((via.points[0], via.number.as_str()), ([-0.6, -0.6], "17"));
        assert_eq!(it.pads().filter(|(_, p)| p.number.is_empty()).map(|(_, p)| p.sizes).collect::<Vec<_>>(), [[0.69, 0.69]; 4]);
        assert_eq!(faults(&it), []);
        // And its SOIC-8_3.9x4.9mm_P1.27mm.
        let so = Measures {
            kind: "rows".into(),
            pins: 8,
            pitch: 1.27,
            body: [[3.8, 4.0], [4.8, 5.0]],
            span: [[5.8, 6.2], [0.0; 2]],
            lead: [[0.31, 0.51], [0.4, 1.27]],
            ..Measures::default()
        };
        let it = package(&Pattern::new("S"), &so);
        assert_eq!((pad(&it, "1").points[0], pad(&it, "1").sizes), ([-2.475, -1.905], [1.95, 0.6]));
        assert_eq!(pad(&it, "8").points[0], [2.475, -1.905]);
        assert_eq!((faults(&it), proposed_name(&so).as_str()), (vec![], "SO-8_3.9x4.9mm_P1.27mm"));
        assert_eq!(proposed_name(&qfn()), "QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm_ThermalVias");
    }

    #[test]
    fn others_are_made_without_a_complaint_and_keep_what_the_user_said() {
        let mut draft = Pattern::new("Mine");
        draft.about = "From the datasheet".into();
        let two = Measures { kind: "two".into(), body: [[1.5, 1.7], [0.7, 0.9]], lead: [[0.7, 0.9], [0.2, 0.5]], marked: true, ..Measures::default() };
        let dip = Measures {
            kind: "holes".into(),
            pins: 4,
            across: 2,
            pitch: 2.54,
            between: 7.62,
            body: [[6.35, 6.35], [9.27, 9.27]],
            lead: [[0.36, 0.56], [0.0; 2]],
            count: "around".into(),
            ..Measures::default()
        };
        let balls = Measures { kind: "balls".into(), pins: 8, across: 8, pitch: 0.8, body: [[9.0, 9.0]; 2], lead: [[0.4, 0.5], [0.0; 2]], empty: [2, 2], ..Measures::default() };
        let given = Measures { kind: "rows".into(), pins: 6, pitch: 0.95, body: [[1.6, 1.6], [2.9, 2.9]], pad: [0.6, 1.1], apart: [2.6, 0.0], ..Measures::default() };
        for (measures, pads, name) in [(two, 2, "D_1.6x0.8mm"), (dip, 8, "DIP-8_W7.62mm"), (balls, 60, "BGA-60_9x9mm_Layout8x8_P0.8mm"), (given, 6, "DFN-6_1.6x2.9mm_P0.95mm")] {
            let it = package(&draft, &measures);
            assert_eq!((it.pads().count(), faults(&it)), (pads, vec![]), "{name}");
            assert_eq!((it.about.as_str(), proposed_name(&measures).as_str()), ("From the datasheet", name));
            assert_eq!(Pattern::read("Mine", &it.text().unwrap()).unwrap().pads().count(), pads);
        }
    }

    #[test]
    fn a_pad_is_repeated_in_a_grid_or_around_a_circle() {
        let one = flat("3", [1.0, 1.0], [0.5, 1.0]);
        let places = |all: &[Mark]| all.iter().map(|p| (p.number.clone(), p.points[0], p.angle)).collect::<Vec<_>>();
        let grid = repeated(&one, &Repeat { kind: "grid".into(), columns: 2, rows: 2, pitch: [5.0, 1.0], count: "around".into(), ..Repeat::default() });
        assert_eq!(places(&grid), [("3".into(), [1.0, 1.0], 0.0), ("4".into(), [1.0, 2.0], 0.0), ("5".into(), [6.0, 2.0], 0.0), ("6".into(), [6.0, 1.0], 0.0)]);
        let circle = repeated(&one, &Repeat { kind: "circle".into(), rows: 4, radius: 2.0, from: 90.0, turn: true, back: true, ..Repeat::default() });
        assert_eq!(places(&circle)[..2], [("3".into(), [1.0, -1.0], 90.0), ("4".into(), [3.0, 1.0], 0.0)]);
        assert_eq!([0, 18, 19, 20].map(letters), ["A", "W", "Y", "AA"]);
    }
}
