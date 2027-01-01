//! Moving, turning and flipping: what KiCad changes in the text of a piece when it does the same. Found by having KiCad
//! do it, and `npm run referee` compares the two.

use crate::file::Kind;
use crate::layout::{number, quote, tidy};
use crate::picture::Look;

use crate::sexpr::{Atom, List, Node, parse};
use crate::text::Text;
use serde::Deserialize;
use std::ops::Range;

/// In nanometres, to the right and down. KiCad counts in them too.
pub(crate) type Point = [i64; 2];

pub(crate) fn nanometres(mm: [f64; 2]) -> Point {
    mm.map(|v| (v * 1e6).round() as i64)
}
pub(crate) fn millimetres(nm: i64) -> String {
    number(nm as f64 / 1e6)
}

/// One of them after the other. Lengths are in millimetres, and angles in degrees, against the clock.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Move([f64; 2]),
    Turn {
        about: [f64; 2],
        by: f64,
    },
    /// Left becomes right, or with `down` top becomes bottom. On a board it goes to the other side with that.
    Mirror {
        about: [f64; 2],
        down: bool,
    },
}

#[derive(Clone, Copy)]
enum Motion {
    Move(Point),
    Turn(Point, f64),
    /// Left and right only.
    Flip(Point),
}

/// A point turned about the origin.
pub(crate) fn turned([x, y]: Point, by: f64) -> Point {
    let quarters = by / 90.0;
    if quarters.fract() == 0.0 {
        return match (quarters as i64).rem_euclid(4) {
            0 => [x, y],
            1 => [y, -x],
            2 => [-x, -y],
            _ => [-y, x],
        };
    }
    let (sin, cos) = by.to_radians().sin_cos();
    let (x, y) = (x as f64, y as f64);
    [(y * sin + x * cos).round() as i64, (y * cos - x * sin).round() as i64]
}

impl Motion {
    fn point(self, [x, y]: Point) -> Point {
        match self {
            Motion::Move([right, down]) => [x + right, y + down],
            Motion::Turn([u, v], by) => {
                let [x, y] = turned([x - u, y - v], by);
                [u + x, v + y]
            }
            Motion::Flip([u, _]) => [2 * u - x, y],
        }
    }

    fn flips(self) -> bool {
        matches!(self, Motion::Flip(_))
    }
}

/// From 0 up to 360.
fn round(angle: f64) -> f64 {
    angle.rem_euclid(360.0)
}
/// KiCad writes ten digits of an angle.
fn degrees(angle: f64) -> String {
    let digits = 9 - angle.abs().max(1.0).log10().floor() as usize;
    let text = format!("{angle:.digits$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}
fn right_angle(angle: f64) -> bool {
    angle % 90.0 == 0.0
}

/// A text with other text in some places.
#[derive(Default)]
pub(crate) struct Changes(Vec<(Range<usize>, String)>);

impl Changes {
    /// Of several for the same place the last one counts, and one for a whole list instead of those inside it.
    pub fn set(&mut self, at: Range<usize>, with: impl Into<String>) {
        self.0.push((at, with.into()));
    }

    pub fn atom(&mut self, atom: &Atom, with: impl Into<String>) {
        self.set(atom.range(), with);
    }

    /// Lays it out as KiCad does, where there is something new in it.
    pub fn done(mut self, piece: &Text) -> Text {
        self.0.reverse();
        self.0.sort_by_key(|(at, _)| (at.start, std::cmp::Reverse(at.end)));
        let (mut text, mut from) = (String::with_capacity(piece.len() + 64), 0);
        for (at, with) in self.0 {
            if at.start < from {
                continue;
            }
            text.push_str(&piece[from..at.start]);
            text.push_str(&with);
            from = at.end;
        }
        text.push_str(&piece[from..]);
        if text == **piece {
            return piece.clone();
        }
        let space = text.len() - text.trim_start().len();
        let tidied = tidy(&text[space..], 1).expect("what was read before can be read again");
        Text::from(format!("{}{tidied}", &text[..space]))
    }
}

pub(crate) fn value(list: &List, n: usize) -> Option<f64> {
    list.atom(n)?.text.parse().ok()
}
pub(crate) fn point(list: &List) -> Option<Point> {
    Some(nanometres([value(list, 1)?, value(list, 2)?]))
}
/// What is in a list after its name.
pub(crate) fn atoms<'l, 'a>(list: &'l List<'a>) -> impl Iterator<Item = &'l Atom<'a>> {
    list.items.iter().skip(1).filter_map(|n| if let Node::Atom(a) = n { Some(a) } else { None })
}
fn xy(name: &str, [x, y]: Point) -> String {
    format!("({name} {} {})", millimetres(x), millimetres(y))
}
fn says(list: &List, name: &str) -> bool {
    list.get(name).and_then(|l| l.atom(1)).is_some_and(|a| a.text == "yes")
}

pub(crate) fn is_locked(piece: &str) -> bool {
    piece.contains("(locked yes)") && parse(piece).is_ok_and(|l| says(&l, "locked"))
}

/// What counts of the file that a piece is in.
pub(crate) struct On<'a> {
    pub kind: Kind,
    /// How many layers of copper a board has.
    pub copper: usize,
    /// The symbols that a sheet has, as they are drawn.
    pub library: Option<List<'a>>,
}

/// The piece after the steps, or why BoardView can't do that.
pub(crate) fn place(piece: &Text, on: &On, steps: &[Step]) -> Result<Text, String> {
    let mut piece = piece.clone();
    for step in steps {
        let motions = match (*step, on.kind) {
            (Step::Move(by), _) => vec![Motion::Move(nanometres(by))],
            (Step::Turn { about, by }, _) => vec![Motion::Turn(nanometres(about), by)],
            (Step::Mirror { about, down: false }, _) => vec![Motion::Flip(nanometres(about))],
            (Step::Mirror { about, down: true }, _) => vec![Motion::Flip(nanometres(about)), Motion::Turn(nanometres(about), 180.0)],
        };
        if on.kind == Kind::Sheet {
            piece = crate::place_sheet::place(&piece, *step, on.library.as_ref())?;
            continue;
        }
        for motion in motions {
            let mut to = Board { copper: on.copper, motion, new: Changes::default() };
            let list = parse(&piece).map_err(|e| e.to_string())?;
            to.piece(&list)?;
            let (flips, zone) = (motion.flips(), list.name() == "zone");
            let sides = flips && matches!(list.name(), "footprint" | "table");
            piece = to.new.done(&piece);
            if flips && zone {
                piece = sort_fills(piece);
            }
            if sides {
                piece = other_sides(&piece, on.copper)?;
            }
        }
    }
    Ok(piece)
}

/// KiCad counts the front, the back, and then those inside. A via goes from `back` being the last one.
fn number_of(layer: &str, back: usize) -> usize {
    match layer {
        "F.Cu" => 0,
        "B.Cu" => back,
        _ => layer.trim_start_matches("In").trim_end_matches(".Cu").parse::<usize>().map_or(usize::MAX, |n| n + 1),
    }
}

/// The fills of a zone in the order of their layers.
fn sort_fills(piece: Text) -> Text {
    let Ok(list) = parse(&piece) else { return piece };
    let fills: Vec<_> = list.all("filled_polygon").collect();
    let layer = |l: &List| l.get("layer").and_then(|l| l.atom(1)).map_or(0, |a| number_of(&a.value(), 1));
    let mut sorted = fills.clone();
    sorted.sort_by_key(|l| layer(l));
    let mut new = Changes::default();
    for (at, with) in fills.iter().zip(sorted) {
        new.set(at.at.clone(), &piece[with.at.clone()]);
    }
    new.done(&piece)
}

/// What changes places in what was flipped: the copper on both sides of a pad, and the columns of a table.
fn other_sides(piece: &Text, copper: usize) -> Result<Text, String> {
    let list = parse(piece).map_err(|e| e.to_string())?;
    let mut new = Changes::default();
    for l in list.lists().chain([&list]) {
        match l.name() {
            "pad" => crate::stack::swap(&mut new, l, piece, |name| other_side(name, copper))?,
            "table" => crate::cells::sort_columns(&mut new, l, piece).ok_or("A table can't be read, so it can't be flipped.")?,
            _ => {}
        }
    }
    Ok(new.done(piece))
}

/// The layer on the other side.
fn other_side(name: &str, copper: usize) -> Option<String> {
    let inner = |n: usize| (n + 1 < copper).then(|| copper - 1 - n);
    Some(match name.split_once('.')? {
        ("F", rest) => format!("B.{rest}"),
        ("B", rest) => format!("F.{rest}"),
        (inside, "Cu") => format!("In{}.Cu", inner(inside.strip_prefix("In")?.parse().ok()?)?),
        _ => return None,
    })
}

struct Board {
    /// How many layers of copper the board has.
    copper: usize,
    motion: Motion,
    new: Changes,
}

/// What the points of something in a footprint become. Turning the footprint leaves them as they are.
type Map<'m> = &'m dyn Fn(Point) -> Point;

impl Board {
    fn piece(&mut self, list: &List) -> Result<(), String> {
        let motion = self.motion;
        let to = |p: Point| motion.point(p);
        match list.name() {
            "footprint" => self.footprint(list)?,
            "zone" => self.zone(list)?,
            "dimension" => self.dimension(list, false)?,
            "table" => self.table(list, &to, None)?,
            // Its members are moved.
            "group" => {}
            "image" => self.picture(list)?,
            "barcode" => self.barcode(list),
            "generated" => self.tuned(list),
            "gr_text_box" => self.text_box(list, &to, 0.0),
            "gr_text" => self.board_text(list, &to),
            "via" => {
                self.points(list, &to);
                self.copper(list, usize::MAX);
            }
            "segment" | "arc" | "target" | "point" | "gr_line" | "gr_arc" | "gr_circle" | "gr_rect" | "gr_poly" | "gr_curve" => {
                self.shape(list, &to, 0.0);
            }
            other => return Err(format!("BoardView can't move a {} yet.", other.replace('_', " "))),
        }
        Ok(())
    }

    fn put(&mut self, list: &List, [x, y]: Point) {
        if let (Some(a), Some(b)) = (list.atom(1), list.atom(2)) {
            self.new.atom(a, millimetres(x));
            self.new.atom(b, millimetres(y));
        }
    }

    /// Every point that is directly in it or in its lists of points.
    fn points(&mut self, list: &List, to: Map) {
        for l in list.lists() {
            match l.name() {
                "at" | "start" | "mid" | "end" | "center" | "xy" | "origin" => {
                    if let Some(p) = point(l) {
                        self.put(l, to(p));
                    }
                }
                "pts" | "polygon" | "filled_polygon" | "arc" => self.points(l, to),
                _ => {}
            }
        }
    }

    fn other_side(&self, name: &str) -> Option<String> {
        other_side(name, self.copper)
    }

    /// It is on the board, also in a footprint, and its pixels are as it is seen. It only turns by 90°.
    fn picture(&mut self, list: &List) -> Result<(), String> {
        let motion = self.motion;
        self.layers(list);
        self.points(list, &|p| motion.point(p));
        let look = match motion {
            Motion::Flip(_) => Look::Mirror,
            Motion::Turn(_, by) if right_angle(by) => Look::Turn((by / 90.0) as i64),
            _ => return Ok(()),
        };
        if let Some(data) = list.get("data")
            && let Some(new) = crate::picture::seen(data, look)?
        {
            self.new.set(data.at.clone(), new);
        }
        Ok(())
    }

    /// That too is on the board in a footprint. From behind it is seen as from the front.
    fn barcode(&mut self, list: &List) {
        self.layers(list);
        let Some(at) = list.get("at") else { return };
        let (Some(p), was) = (point(at), value(at, 3).unwrap_or(0.0)) else { return };
        let now = if let Motion::Turn(_, by) = self.motion { round(was + by) } else { was };
        self.at(at, self.motion.point(p), now, at.atom(3).is_some());
    }

    /// A track with its length tuned: the line that it goes along. The track itself is beside it, as in a group.
    fn tuned(&mut self, list: &List) {
        let motion = self.motion;
        self.layers(list);
        for l in list.lists().filter(|l| matches!(l.name(), "origin" | "end" | "base_line" | "base_line_coupled")) {
            self.points(l, &|p| motion.point(p));
        }
        if let Some(side) = list.get("initial_side").and_then(|s| s.atom(1)).filter(|_| motion.flips()) {
            match &*side.value() {
                "left" => self.new.atom(side, "\"right\""),
                "right" => self.new.atom(side, "\"left\""),
                _ => {}
            }
        }
    }

    /// Whether it has one on a side.
    fn layers(&mut self, list: &List) -> bool {
        let mut sided = false;
        for l in list.lists().filter(|l| matches!(l.name(), "layer" | "layers")) {
            for a in atoms(l) {
                if let Some(other) = self.other_side(&a.value()).filter(|_| self.motion.flips()) {
                    sided = true;
                    self.new.atom(a, format!("\"{other}\""));
                }
            }
        }
        sided
    }

    /// Several layers of copper, in their order. Whether they are others than before.
    fn copper(&mut self, list: &List, back: usize) -> bool {
        let Some(layers) = list.get("layers").filter(|_| self.motion.flips()) else { return self.motion.flips() };
        let mut names: Vec<String> = atoms(layers).map(|a| self.other_side(&a.value()).unwrap_or_else(|| a.value().into())).collect();
        names.sort_by_key(|n| number_of(n, back));
        self.new.set(layers.at.clone(), format!("(layers {})", names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(" ")));
        atoms(layers).any(|a| !names.iter().any(|n| *n == a.value()))
    }

    /// Has the text read from the other side, and the other way around if it would be upside down.
    fn justify(&mut self, list: &List, mirror: bool, around: bool) {
        let Some(effects) = list.get("effects").filter(|_| mirror || around) else { return };
        let old = effects.get("justify");
        let mut words: Vec<&str> = old.map(|j| atoms(j).map(|a| a.text).collect()).unwrap_or_default();
        if around {
            words.iter_mut().for_each(|w| {
                *w = match *w {
                    "left" => "right",
                    "right" => "left",
                    other => other,
                }
            });
        }
        if mirror {
            if words.contains(&"mirror") { words.retain(|w| *w != "mirror") } else { words.push("mirror") }
        }
        let new = if words.is_empty() { String::new() } else { format!("(justify {})", words.join(" ")) };
        match old {
            Some(old) => self.new.set(old.at.clone(), new),
            None => self.new.set(effects.at.end - 1..effects.at.end - 1, new),
        }
    }

    fn at(&mut self, list: &List, to: Point, angle: f64, always: bool) {
        let [x, y] = to.map(millimetres);
        let angle = if angle == 0.0 && !always { String::new() } else { format!(" {}", degrees(angle)) };
        self.new.set(list.at.clone(), format!("(at {x} {y}{angle})"));
    }

    fn board_text(&mut self, list: &List, to: Map) {
        let sided = self.layers(list);
        self.justify(list, sided, false);
        let Some(at) = list.get("at") else { return };
        let (Some(p), angle) = (point(at), value(at, 3).unwrap_or(0.0)) else { return };
        let angle = match self.motion {
            Motion::Move(_) => angle,
            Motion::Turn(_, by) => round(angle + by),
            Motion::Flip(_) => -angle,
        };
        self.at(at, to(p), angle, true);
        self.drawn(list, angle);
    }

    /// The outlines that KiCad keeps of a text in a font of the system. They are on the board, also in a footprint.
    fn drawn(&mut self, list: &List, angle: f64) {
        let motion = self.motion;
        if let Some(cache) = list.get("render_cache") {
            self.points(cache, &|p| motion.point(p));
            if let Some(a) = cache.atom(2) {
                self.new.atom(a, degrees(round(angle)));
            }
        }
    }

    /// `angle` is how far what it is in was turned before.
    fn shape(&mut self, list: &List, to: Map, angle: f64) {
        self.layers(list);
        let (start, end) = (list.get("start"), list.get("end"));
        if list.name().ends_with("_rect")
            && let Motion::Turn(_, by) = self.motion
            && !right_angle(by)
            && let Some((a, b)) = start.and_then(point).zip(end.and_then(point))
        {
            let name = list.atom(0).expect("it has a name");
            self.new.atom(name, name.text.replace("rect", "poly"));
            self.new.set(start.expect("it is there").at.clone(), corners(a, b, angle, to));
            self.new.set(end.expect("it is there").at.clone(), "");
            return;
        }
        self.points(list, to);
        // Seen from behind, the same arc goes the other way around.
        if self.motion.flips()
            && list.name().ends_with("_arc")
            && let Some((a, b)) = start.zip(end)
            && let Some((p, q)) = point(a).zip(point(b))
        {
            self.put(a, to(q));
            self.put(b, to(p));
            if let Some((mid, m)) = list.get("mid").and_then(|m| Some((m, point(m)?))) {
                self.put(mid, to(middle(p, m, q)));
            }
        }
    }

    fn text_box(&mut self, list: &List, to: Map, angle: f64) {
        let sided = self.layers(list);
        self.justify(list, sided, false);
        let old = list.get("angle");
        let was = old.and_then(|a| value(a, 1)).unwrap_or(0.0);
        // In a footprint it is that in the footprint.
        let inside = list.name().starts_with("fp_");
        let now = match self.motion {
            Motion::Move(_) => was,
            Motion::Turn(..) if inside => was,
            Motion::Turn(_, by) => round(was + by),
            Motion::Flip(_) if inside => round(180.0 - was),
            Motion::Flip(_) => -was,
        };
        let text = if now == 0.0 { String::new() } else { format!("(angle {})", degrees(now)) };
        let (start, end) = (list.get("start"), list.get("end"));
        match old {
            Some(old) if now != was => self.new.set(old.at.clone(), text),
            None if now != was => {
                let after = list.get("span").or(list.get("margins")).or(end).or(list.get("pts")).map_or(list.at.end - 1, |l| l.at.end);
                self.new.set(after..after, text);
            }
            _ => {}
        }
        match (self.motion, start.and_then(point).zip(end.and_then(point))) {
            (Motion::Turn(_, by), Some((a, b))) if !right_angle(by) => {
                self.new.set(start.expect("it is there").at.clone(), corners(a, b, angle, to));
                self.new.set(end.expect("it is there").at.clone(), "");
            }
            _ => self.points(list, to),
        }
        self.drawn(list, now);
    }

    fn zone(&mut self, list: &List) -> Result<(), String> {
        let motion = self.motion;
        self.layers(list);
        let others = self.copper(list, 1);
        self.points(list, &|p| motion.point(p));
        if !motion.flips() {
            return Ok(());
        }
        for l in list.lists() {
            match l.name() {
                "filled_polygon" => _ = self.layers(l),
                // KiCad forgets that it was filled, unless it is on the same layers as before.
                "fill" if others => {
                    if let Some(a) = l.atom(1).filter(|a| a.text == "yes") {
                        self.new.set(l.at.start + 5..a.range().end, "");
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// `inside` is how far the footprint was turned that it is in.
    fn table(&mut self, list: &List, to: Map, inside: Option<f64>) -> Result<(), String> {
        let motion = self.motion;
        self.layers(list);
        for cell in list.get("cells").into_iter().flat_map(|c| c.all("table_cell")) {
            let sided = self.layers(cell);
            self.justify(cell, sided, false);
            let was = cell.get("angle").and_then(|a| value(a, 1)).unwrap_or(0.0);
            let now = match (motion, inside) {
                (Motion::Move(_), _) | (Motion::Turn(..), Some(_)) => was,
                (Motion::Turn(_, by), None) => round(was + by),
                (Motion::Flip(_), None) => round(-was),
                // From where its footprint is turned to then.
                (Motion::Flip(_), Some(by)) => round(-was - by) - (180.0 - by.rem_euclid(360.0)),
            };
            if now != was {
                crate::cells::angle(&mut self.new, cell, &if now == 0.0 { String::new() } else { format!("(angle {})", degrees(now)) });
            }
            let ([a, b, c, d], points) = crate::cells::corners(cell, was).ok_or("A table can't be read.")?;
            // The text begins at the other end.
            let corners = if motion.flips() { [b, a, d, c] } else { [a, b, c, d] }.map(to);
            crate::cells::place(&mut self.new, cell, corners, points || matches!(motion, Motion::Turn(_, by) if !right_angle(by)));
            let on_board = was + inside.unwrap_or(0.0);
            self.drawn(
                cell,
                match motion {
                    Motion::Move(_) => on_board,
                    Motion::Turn(_, by) => on_board + by,
                    Motion::Flip(_) => -on_board,
                },
            );
        }
        Ok(())
    }

    /// `inside`: whether it is in a footprint.
    fn dimension(&mut self, list: &List, inside: bool) -> Result<(), String> {
        let motion = self.motion;
        let kind = list.get("type").and_then(|t| t.atom(1)).map_or("", |a| a.text);
        let to = |p: Point| motion.point(p);
        let sided = self.layers(list);
        self.points(list, &to);
        let (height, orientation) = (list.get("height").and_then(|h| h.atom(1)), list.get("orientation").and_then(|o| o.atom(1)));
        let mut over = false;
        match (motion, kind) {
            (Motion::Turn(_, by), "orthogonal") if !right_angle(by) => return self.level(list, by),
            (Motion::Turn(_, by), "orthogonal") => {
                // How far its line is from the first point, to the right or down.
                if let Some((h, o)) = height.zip(orientation)
                    && let Ok(far) = h.text.parse::<f64>()
                {
                    let far = (far * 1e6).round() as i64;
                    let [x, y] = turned(if o.text == "1" { [far, 0] } else { [0, far] }, by);
                    self.new.atom(h, millimetres(x + y));
                    if (by / 90.0) % 2.0 != 0.0 {
                        self.new.atom(o, if o.text == "1" { "0" } else { "1" });
                    }
                }
            }
            (Motion::Flip(_), _) => {
                if let Some(h) = height
                    && let Ok(far) = h.text.parse::<f64>()
                    && (kind != "orthogonal" || orientation.is_some_and(|o| o.text == "1"))
                {
                    self.new.atom(h, number(-far));
                }
            }
            _ => {}
        }
        let Some(text) = list.get("gr_text") else { return Ok(()) };
        self.layers(text);
        self.justify(text, sided, false);
        let Some(at) = text.get("at") else { return Ok(()) };
        let (Some(p), was) = (point(at), value(at, 3).unwrap_or(0.0)) else { return Ok(()) };
        let style = list.get("style");
        let along = style.is_some_and(|s| says(s, "keep_text_aligned")) && matches!(kind, "aligned" | "orthogonal");
        let mut now = match motion {
            Motion::Move(_) => was,
            Motion::Turn(_, by) => was + by,
            Motion::Flip(_) if inside && !along => round(180.0 - was),
            Motion::Flip(_) => -was,
        };
        if along && !matches!(motion, Motion::Move(_)) {
            // The text stays upright, and above its line.
            now = (now + 180.0).rem_euclid(360.0) - 180.0;
            over = !(now > -90.0 && now <= 90.0);
            if over {
                now += if now > 0.0 { -180.0 } else { 180.0 };
            }
        } else if let Motion::Turn(..) = motion {
            now = round(now);
        }
        let mut p = to(p);
        let by_hand = style.and_then(|s| s.get("text_position_mode")).and_then(|m| m.atom(1)).is_some_and(|a| a.text == "2");
        if !by_hand
            && matches!(kind, "aligned" | "orthogonal")
            && !matches!(motion, Motion::Move(_))
            && let Some(line) = self.line(list, kind)
            && if along { over } else { below(p, line) }
        {
            p = across(p, line);
        }
        // KiCad has it point at the bend of the line, in whole degrees.
        if kind == "radial"
            && !matches!(motion, Motion::Move(_))
            && style.is_some_and(|s| says(s, "keep_text_aligned"))
            && let Some(bend) = self.bend(list)
        {
            let [x, y] = [p[0] - bend[0], p[1] - bend[1]].map(|v| v as f64);
            let angle = (-y).atan2(x).to_degrees();
            now = (if angle > 90.0 {
                angle - 180.0
            } else if angle <= -90.0 {
                angle + 180.0
            } else {
                angle
            })
            .round();
        }
        self.at(at, p, now, true);
        Ok(())
    }

    /// One that is level or upright stays so, however it is turned. So it measures something else then.
    fn level(&mut self, list: &List, by: f64) -> Result<(), String> {
        let motion = self.motion;
        let Some(text) = list.get("gr_text") else { return Ok(()) };
        let ends: Vec<Point> = list.get("pts").into_iter().flat_map(|p| p.all("xy")).filter_map(point).collect();
        let (Ok([a, b]), Some(height)) = (<[Point; 2]>::try_from(ends), list.get("height").and_then(|h| value(h, 1))) else { return Err("A dimension can't be read.".into()) };
        let i = usize::from(list.get("orientation").and_then(|o| o.atom(1)).is_some_and(|o| o.text == "1"));
        let (now, far) = ([motion.point(a), motion.point(b)], |[a, b]: [Point; 2]| (b[i] - a[i]).abs());
        // The middle of its line, which the text goes by.
        let middle = |[a, b]: [Point; 2]| {
            let mut p = [0; 2];
            (p[i], p[1 - i]) = ((a[i] + b[i]).div_euclid(2), a[1 - i] + (height * 1e6).round() as i64);
            p
        };
        if let Some(format) = list.get("format").filter(|f| f.get("override_value").is_none())
            && let Some(said) = text.atom(1)
        {
            self.new.atom(said, quote(&length(format, &said.value(), far([a, b]), far(now))));
        }
        if let Some(at) = text.get("at")
            && let Some(p) = point(at)
        {
            let style = |name: &str| list.get("style").and_then(|s| s.get(name)).and_then(|m| m.atom(1)).map_or("", |a| a.text);
            let (from, to) = (middle([a, b]), middle(now));
            let p = if style("text_position_mode") == "2" { motion.point(p) } else { [p[0] + to[0] - from[0], p[1] + to[1] - from[1]] };
            let was = value(at, 3).unwrap_or(0.0);
            self.at(at, p, if style("keep_text_aligned") == "yes" { was } else { round(was + by) }, true);
        }
        Ok(())
    }

    /// Two points of a dimension's line, where it is now.
    fn line(&self, list: &List, kind: &str) -> Option<(Point, Point)> {
        let pts = list.get("pts")?;
        let mut ends = pts.all("xy").filter_map(point);
        let (a, b) = (ends.next()?, ends.next()?);
        let height = value(list.get("height")?, 1)? * 1e6;
        let (a, b) = if kind == "orthogonal" {
            let upright = list.get("orientation").and_then(|o| o.atom(1)).is_some_and(|o| o.text == "1");
            let h = height.round() as i64;
            if upright { ([a[0] + h, a[1]], [a[0] + h, a[1] + 1_000_000]) } else { ([a[0], a[1] + h], [a[0] + 1_000_000, a[1] + h]) }
        } else {
            let (x, y) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64);
            let far = x.hypot(y);
            let off = [(-y / far * height).round() as i64, (x / far * height).round() as i64];
            ([a[0] + off[0], a[1] + off[1]], [b[0] + off[0], b[1] + off[1]])
        };
        Some((self.motion.point(a), self.motion.point(b)))
    }

    /// Where the line of a radius turns to its text.
    fn bend(&self, list: &List) -> Option<Point> {
        let mut ends = list.get("pts")?.all("xy").filter_map(point).map(|p| self.motion.point(p));
        let (a, b) = (ends.next()?, ends.next()?);
        let (x, y) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64);
        let more = value(list.get("leader_length")?, 1)? * 1e6 / x.hypot(y);
        Some([b[0] + (x * more).round() as i64, b[1] + (y * more).round() as i64])
    }

    fn footprint(&mut self, list: &List) -> Result<(), String> {
        let motion = self.motion;
        let Some((at, place)) = list.get("at").and_then(|at| Some((at, point(at)?))) else { return Err("A footprint has no place.".into()) };
        let was = value(at, 3).unwrap_or(0.0);
        let by = if let Motion::Turn(_, by) = motion { by } else { 0.0 };
        let now = match motion {
            Motion::Flip(_) => 180.0 - was,
            _ => was + by,
        };
        // From -180, which is left out, to 180.
        let now = 180.0 - (180.0 - now).rem_euclid(360.0);
        self.at(at, motion.point(place), now, false);
        // Turned by what the footprint is turned, the other side of it is upside down.
        let inside = |p: Point| if motion.flips() { [p[0], -p[1]] } else { p };
        self.layers(list);
        for l in list.lists() {
            match l.name() {
                "property" | "fp_text" => self.part_text(l, &inside, by),
                "pad" => self.pad(l, &inside, by)?,
                "fp_text_box" => self.text_box(l, &inside, was),
                "fp_line" | "fp_rect" | "fp_circle" | "fp_arc" | "fp_poly" | "fp_curve" => self.shape(l, &inside, was),
                "point" => self.shape(l, &|p| motion.point(p), 0.0),
                "zone" => self.zone(l)?,
                "dimension" => self.dimension(l, true)?,
                "image" => self.picture(l)?,
                "barcode" => self.barcode(l),
                "table" => self.table(l, &inside, Some(was))?,
                _ => {}
            }
        }
        Ok(())
    }

    fn part_text(&mut self, list: &List, to: Map, by: f64) {
        let sided = self.layers(list);
        let Some(at) = list.get("at") else { return };
        let (Some(p), was) = (point(at), value(at, 3).unwrap_or(0.0)) else { return };
        let mut now = round(if self.motion.flips() { -was } else { was + by });
        // KiCad keeps it from being upside down, unless it was told not to.
        let around = now >= 180.0 && !matches!(self.motion, Motion::Move(_)) && !says(list, "unlocked");
        if around {
            now -= 180.0;
        }
        self.justify(list, sided, around);
        self.at(at, to(p), now, true);
        self.drawn(list, now);
    }

    fn pad(&mut self, list: &List, to: Map, by: f64) -> Result<(), String> {
        let Some((at, p)) = list.get("at").and_then(|at| Some((at, point(at)?))) else { return Ok(()) };
        let was = value(at, 3).unwrap_or(0.0);
        let now = round(if self.motion.flips() { 180.0 - was } else { was + by });
        self.at(at, to(p), now, false);
        if !self.motion.flips() {
            return Ok(());
        }
        self.layers(list);
        self.copper_of_pad(list, to);
        for l in list.get("padstack").into_iter().flat_map(|s| s.all("layer")) {
            self.copper_of_pad(l, to);
        }
        Ok(())
    }

    /// What it looks like from behind. What is on which side comes after that.
    fn copper_of_pad(&mut self, list: &List, to: Map) {
        for l in list.lists() {
            match l.name() {
                "offset" => {
                    if let Some(p) = point(l) {
                        self.put(l, to(p));
                    }
                }
                "drill" => {
                    if let Some((offset, p)) = l.get("offset").and_then(|o| Some((o, point(o)?))) {
                        self.put(offset, to(p));
                    }
                }
                "rect_delta" => {
                    if let Some(p) = point(l) {
                        self.put(l, to(p));
                    }
                }
                "chamfer" => {
                    let cut: Vec<_> = atoms(l).map(|a| if a.text.starts_with("top") { a.text.replacen("top", "bottom", 1) } else { a.text.replacen("bottom", "top", 1) }).collect();
                    let all = ["top_left", "top_right", "bottom_left", "bottom_right"].into_iter().filter(|c| cut.iter().any(|x| x == c));
                    self.new.set(l.at.clone(), format!("(chamfer {})", all.collect::<Vec<_>>().join(" ")));
                }
                "primitives" => l.lists().for_each(|shape| self.shape(shape, to, 0.0)),
                _ => {}
            }
        }
    }
}

/// What a dimension says of a length, in nanometres. `said` is what it says of `was` now.
fn length(format: &List, said: &str, was: i64, now: i64) -> String {
    let number = |name: &str| format.get(name).and_then(|l| value(l, 1)).unwrap_or(0.0) as usize;
    let words = |name: &str| format.get(name).and_then(|l| l.atom(1)).map(|a| a.value().into_owned()).unwrap_or_default();
    let (units, digits) = (number("units"), number("precision"));
    let text = |units: usize, far: i64| {
        let (each, name, fewer) = [(25.4, "in", 4), (0.0254, "mils", 7), (1.0, "mm", 5)][units];
        // From 6 on it depends on the unit how many there are.
        let digits = if digits < 6 { digits } else { digits.saturating_sub(fewer) };
        let mut text = format!("{:.digits$}", far as f64 / 1e6 / each);
        if says(format, "suppress_zeroes") && text.contains('.') {
            text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
        }
        let unit = [String::new(), format!(" {name}"), format!(" ({name})")][number("units_format").min(2)].clone();
        format!("{}{text}{unit}{}", words("prefix"), words("suffix"))
    };
    // One that is in the unit of the program can be told by what it says.
    let units = if units < 3 { units } else { [2, 0, 1].into_iter().find(|u| text(*u, was) == said).unwrap_or(2) };
    text(units, now)
}

/// The corners of a rectangle as a list of points, for one that no longer is level. `angle` is how far it was turned
/// before: the first corner is the one at the top left as it was seen.
fn corners(a: Point, b: Point, angle: f64, to: Map) -> String {
    let ([x, y], [u, v]) = (turned(a, angle), turned(b, angle));
    let (left, top, right, bottom) = (x.min(u), y.min(v), x.max(u), y.max(v));
    let all = [[left, top], [right, top], [right, bottom], [left, bottom]];
    corner_list(all.map(|p| to(turned(p, -angle))))
}
pub(crate) fn corner_list(all: [Point; 4]) -> String {
    format!("(pts {})", all.map(|p| xy("xy", p)).join(" "))
}

/// The point of an arc that is as far from one end as from the other.
fn middle(a: Point, mid: Point, b: Point) -> Point {
    let [x, y, u, v] = [mid[0] - a[0], mid[1] - a[1], b[0] - a[0], b[1] - a[1]].map(|v| v as f64);
    let side = x * v - y * u;
    if side == 0.0 {
        return mid;
    }
    let (p, q) = (x * x + y * y, u * u + v * v);
    // The centre, and from there at a right angle to the line between the ends, to the side of the old one.
    let (cx, cy) = ((v * p - y * q) / (2.0 * side), (x * q - u * p) / (2.0 * side));
    let out = cx.hypot(cy) / u.hypot(v) * side.signum();
    [a[0] + (cx + v * out).round() as i64, a[1] + (cy - u * out).round() as i64]
}

/// Whether a point is below a line, or to the right of one that is upright.
fn below(p: Point, (a, b): (Point, Point)) -> bool {
    let (mut x, mut y) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64);
    if x < 0.0 || (x == 0.0 && y > 0.0) {
        (x, y) = (-x, -y);
    }
    ((p[1] - a[1]) as f64 * x - (p[0] - a[0]) as f64 * y) / x.hypot(y) > 1.0
}

/// The point on the other side of a line.
fn across(p: Point, (a, b): (Point, Point)) -> Point {
    let [x, y, u, v] = [p[0] - a[0], p[1] - a[1], b[0] - a[0], b[1] - a[1]].map(|v| v as f64);
    let along = (x * u + y * v) / (u * u + v * v);
    [(2.0 * along * u - x).round() as i64 + a[0], (2.0 * along * v - y).round() as i64 + a[1]]
}
