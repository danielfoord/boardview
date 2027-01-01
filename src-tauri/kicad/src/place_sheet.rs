//! The same as `place.rs` for what is on a sheet of a schematic, where things are turned by 90° only.

use crate::arrange::arrange;
use crate::picture::{Look, seen};
use crate::place::{Changes, Point, Step, atoms, millimetres, nanometres, point, value};
use crate::sexpr::{List, parse};
use crate::text::Text;

/// `library` has the symbols as they are drawn.
pub(crate) fn place(piece: &Text, step: Step, library: Option<&List>) -> Result<Text, String> {
    let (about, way) = match step {
        Step::Move(by) => (nanometres(by), Way::Move),
        Step::Turn { by, .. } if by % 90.0 != 0.0 => return Err("On a sheet things are turned by 90°.".into()),
        Step::Turn { about, by } => (nanometres(about), Way::Turn(((by / 90.0) as i64).rem_euclid(4))),
        Step::Mirror { about, down } => (nanometres(about), Way::Mirror { down }),
    };
    let mut to = Sheet { about, way, new: Changes::default() };
    let list = parse(piece).map_err(|e| e.to_string())?;
    to.piece(&list)?;
    let placed = to.new.done(piece);
    Ok(if list.name() == "symbol" && way != Way::Move { arrange(placed, library) } else { placed })
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Move,
    /// Quarters, against the clock.
    Turn(i64),
    Mirror {
        down: bool,
    },
}

impl Way {
    /// What becomes of a direction.
    fn vector(self, [x, y]: Point) -> Point {
        match self {
            Way::Move | Way::Turn(0) => [x, y],
            Way::Turn(1) => [y, -x],
            Way::Turn(2) => [-x, -y],
            Way::Turn(_) => [-y, x],
            Way::Mirror { down: false } => [-x, y],
            Way::Mirror { down: true } => [x, -y],
        }
    }

    /// The same for an angle of a label: 0 is to the right, and 90 up.
    fn angle(self, angle: i64) -> i64 {
        let was = [[1, 0], [0, -1], [-1, 0], [0, 1]];
        let now = self.vector(was[(angle / 90).rem_euclid(4) as usize]);
        90 * was.iter().position(|w| *w == now).expect("it is one of the four") as i64
    }
}

/// How a symbol is turned and mirrored: what the directions to the right and down on its own sheet become.
pub(crate) type Turned = [Point; 2];
pub(crate) fn turned_symbol(symbol: &List) -> Option<Turned> {
    let angle = value(symbol.get("at")?, 3).unwrap_or(0.0) as i64;
    Some(symbol_turned(angle, symbol.get("mirror").and_then(|m| m.atom(1)).map_or("", |a| a.text)))
}
fn symbol_turned(angle: i64, mirror: &str) -> Turned {
    let turn = Way::Turn((angle / 90).rem_euclid(4));
    [[1, 0], [0, 1]].map(|v| {
        let [x, y] = turn.vector(v);
        match mirror {
            "x" => [x, -y],
            "y" => [-x, y],
            _ => [x, y],
        }
    })
}
/// KiCad writes one of these for each of the eight ways a symbol can be.
const SYMBOLS: [(i64, &str); 8] = [(0, ""), (90, ""), (180, ""), (270, ""), (0, "x"), (0, "y"), (90, "x"), (270, "x")];

struct Sheet {
    /// For a move how far.
    about: Point,
    way: Way,
    new: Changes,
}

impl Sheet {
    fn point(&self, [x, y]: Point) -> Point {
        let [u, v] = self.about;
        if self.way == Way::Move {
            return [x + u, y + v];
        }
        let [right, down] = self.way.vector([x - u, y - v]);
        [u + right, v + down]
    }

    fn moves(&self) -> bool {
        self.way == Way::Move
    }

    fn put(&mut self, list: &List, [x, y]: Point) {
        if let (Some(a), Some(b)) = (list.atom(1), list.atom(2)) {
            self.new.set(a.range(), millimetres(x));
            self.new.set(b.range(), millimetres(y));
        }
    }

    fn points(&mut self, list: &List) {
        for l in list.lists() {
            match l.name() {
                "at" | "start" | "mid" | "end" | "center" | "xy" => {
                    if let Some(p) = point(l) {
                        self.put(l, self.point(p));
                    }
                }
                "pts" | "polyline" => self.points(l),
                _ => {}
            }
        }
    }

    fn angle(&mut self, at: &List, angle: i64) {
        if let Some(a) = at.atom(3) {
            self.new.set(a.range(), angle.to_string());
        } else if let Some(y) = at.atom(2).filter(|_| angle != 0) {
            self.new.set(y.range().end..y.range().end, format!(" {angle}"));
        }
    }

    fn piece(&mut self, list: &List) -> Result<(), String> {
        match list.name() {
            // Its members are moved.
            "group" => {}
            "wire" | "bus" | "polyline" | "junction" | "no_connect" | "arc" | "circle" | "rectangle" | "bezier" | "rule_area" => self.points(list),
            "bus_entry" => {
                self.points(list);
                self.size(list);
            }
            "label" | "global_label" | "hierarchical_label" | "netclass_flag" | "directive_label" => self.label(list),
            "text" => self.text(list, None),
            "symbol" => self.symbol(list),
            "sheet" => self.sheet(list),
            "text_box" => self.text_box(list),
            "image" => self.picture(list)?,
            "table" => self.table(list),
            other => return Err(format!("BoardView can't move a {} yet.", other.replace('_', " "))),
        }
        Ok(())
    }

    /// A size with a direction.
    fn size(&mut self, list: &List) {
        if let Some((size, p)) = list.get("size").and_then(|s| Some((s, point(s)?))) {
            self.put(size, self.way.vector(p));
        }
    }

    fn picture(&mut self, list: &List) -> Result<(), String> {
        self.points(list);
        let look = match self.way {
            Way::Move => return Ok(()),
            Way::Turn(n) => Look::Turn(n),
            Way::Mirror { down: false } => Look::Mirror,
            Way::Mirror { down: true } => Look::Over,
        };
        if let Some(data) = list.get("data")
            && let Some(new) = seen(data, look)?
        {
            self.new.set(data.at.clone(), new);
        }
        Ok(())
    }

    /// It goes to where it is turned or mirrored to, and is read from the left or from below there. KiCad leaves one that is
    /// mirrored where it is, whatever it is mirrored with.
    fn table(&mut self, list: &List) {
        let mut cells = vec![];
        for cell in list.get("cells").into_iter().flat_map(|c| c.all("table_cell")) {
            let Some((at, size)) = cell.get("at").zip(cell.get("size")) else { continue };
            let (Some([x, y]), Some([w, h])) = (point(at), point(size)) else { continue };
            // KiCad counts the height of one that is upright from below.
            cells.push((at, size, [x.min(x + w), y.min(y + h)], [w.abs(), h.abs()]));
        }
        let Some(first) = cells.first() else { return };
        let angle = value(first.0, 3).unwrap_or(0.0) as i64;
        let ends = |i: usize| (cells.iter().map(|c| c.2[i]).min().unwrap_or(0), cells.iter().map(|c| c.2[i] + c.3[i]).max().unwrap_or(0));
        let ((left, right), (top, bottom)) = (ends(0), ends(1));
        let ([x, y], [_, below]) = self.corners([left, top], [right - left, bottom - top]);
        let (was, is) = (angle.rem_euclid(180) == 90, matches!(self.way, Way::Turn(n) if n % 2 == 1) != (angle.rem_euclid(180) == 90));
        for (at, size, [a, b], [w, h]) in cells {
            // How far along its row and its column, and how large that way.
            let (along, down, long, high) = if was { (bottom - b - h, a - left, h, w) } else { (a - left, b - top, w, h) };
            let (place, room) = if is { ([x + down, below - along - long], [high, long]) } else { ([x + along, y + down], [long, high]) };
            self.put(at, place);
            self.put(size, room);
            if !self.moves() {
                self.angle(at, if is { 90 } else { 0 });
            }
        }
    }

    /// Has a text begin or end at its place, and have its top or bottom there.
    fn justify(&mut self, list: &List, change: impl Fn(&str) -> Option<&'static str>) {
        for a in list.get("effects").and_then(|e| e.get("justify")).into_iter().flat_map(atoms) {
            if let Some(new) = change(a.text) {
                self.new.set(a.range(), new);
            }
        }
    }

    fn label(&mut self, list: &List) {
        let Some((at, p)) = list.get("at").and_then(|a| Some((a, point(a)?))) else { return };
        self.put(at, self.point(p));
        let angle = self.way.angle(value(at, 3).unwrap_or(0.0) as i64);
        if !self.moves() {
            self.angle(at, angle);
            // It reads away from its place, and always from the left or from below.
            let side = if angle < 180 { "left" } else { "right" };
            self.justify(list, |w| matches!(w, "left" | "right").then_some(side));
        }
        for p in list.all("property") {
            self.text(p, None);
        }
    }

    /// One that stays the right way up. `place`: where it goes, if that isn't where it would be turned to.
    fn text(&mut self, list: &List, place: Option<Point>) {
        let Some((at, p)) = list.get("at").and_then(|a| Some((a, point(a)?))) else { return };
        self.put(at, place.unwrap_or_else(|| self.point(p)));
        if self.moves() || place.is_some() {
            return;
        }
        let upright = (value(at, 3).unwrap_or(0.0) as i64).rem_euclid(180) == 90;
        // Where its words go and where its letters point.
        let (along, up) = if upright { ([0, -1], [-1, 0]) } else { ([1, 0], [0, -1]) };
        let (along, up) = (self.way.vector(along), self.way.vector(up));
        let upright = along[0] == 0;
        self.angle(at, if upright { 90 } else { 0 });
        let (back, over) = (along == [-1, 0] || along == [0, 1], up == [0, 1] || up == [1, 0]);
        self.justify(list, |w| match w {
            "left" if back => Some("right"),
            "right" if back => Some("left"),
            "top" if over => Some("bottom"),
            "bottom" if over => Some("top"),
            _ => None,
        });
    }

    fn symbol(&mut self, list: &List) {
        let Some((at, p)) = list.get("at").and_then(|a| Some((a, point(a)?))) else { return };
        self.put(at, self.point(p));
        // The places of its texts are those on the sheet, and their angles those on the symbol.
        for l in list.all("property").filter_map(|p| p.get("at")) {
            if let Some(p) = point(l) {
                self.put(l, self.point(p));
            }
        }
        if self.moves() {
            return;
        }
        let mirror = list.get("mirror");
        let Some(was) = turned_symbol(list) else { return };
        let now = was.map(|v| self.way.vector(v));
        let (angle, mirrored) = SYMBOLS.into_iter().find(|(a, m)| symbol_turned(*a, m) == now).expect("it is one of the eight");
        self.angle(at, angle);
        let text = if mirrored.is_empty() { String::new() } else { format!("(mirror {mirrored})") };
        match mirror {
            Some(old) => self.new.set(old.at.clone(), text),
            None => self.new.set(at.at.end..at.at.end, text),
        }
    }

    /// The corners at the top left and at the bottom right.
    fn corners(&self, [x, y]: Point, [w, h]: Point) -> (Point, Point) {
        let ([a, b], [c, d]) = (self.point([x, y]), self.point([x + w, y + h]));
        ([a.min(c), b.min(d)], [a.max(c), b.max(d)])
    }

    fn text_box(&mut self, list: &List) {
        let Some((at, size)) = list.get("at").zip(list.get("size")) else { return };
        let (Some(p), Some(s)) = (point(at), point(size)) else { return };
        let (a, b) = self.corners(p, s);
        self.text(list, Some(a));
        self.put(size, [b[0] - a[0], b[1] - a[1]]);
        if let Way::Turn(by) = self.way {
            let was = value(at, 3).unwrap_or(0.0) as i64;
            self.angle(at, (was + 90 * by).rem_euclid(180));
        }
    }

    fn sheet(&mut self, list: &List) {
        let Some((at, size)) = list.get("at").zip(list.get("size")) else { return };
        let (Some(p), Some(s)) = (point(at), point(size)) else { return };
        let (a, b) = self.corners(p, s);
        self.put(at, a);
        self.put(size, [b[0] - a[0], b[1] - a[1]]);
        for l in list.all("property") {
            let Some([x, y]) = l.get("at").and_then(point) else { continue };
            // What is above it stays above, and what is below stays below.
            let down = if y >= p[1] + s[1] { b[1] - p[1] - s[1] } else { a[1] - p[1] };
            self.text(l, Some([x + a[0] - p[0], y + down]));
        }
        for pin in list.all("pin") {
            let Some((at, p)) = pin.get("at").and_then(|a| Some((a, point(a)?))) else { continue };
            self.put(at, self.point(p));
            if !self.moves() {
                let angle = self.way.angle(value(at, 3).unwrap_or(0.0) as i64);
                self.angle(at, angle);
                let side = if angle < 180 { "right" } else { "left" };
                self.justify(pin, |w| matches!(w, "left" | "right").then_some(side));
            }
        }
    }
}
