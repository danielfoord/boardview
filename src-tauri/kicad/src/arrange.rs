//! Where the texts of a symbol go when it is turned. KiCad puts them in place again if it did so before, which
//! `fields_autoplaced` says: beside the symbol, on the first side without pins. Found by looking at where they are in its
//! demos.

use crate::place::{Changes, Point, millimetres, point, value};
use crate::place_sheet::{Turned, turned_symbol};
use crate::sexpr::{List, parse};
use crate::text::Text;

/// Fields are on a grid of half their distance.
const STEP: i64 = 1_270_000;
/// Between the symbol and the edge of a text.
const CLEAR: i64 = 635_000;

fn says(list: &List, name: &str) -> bool {
    list.get(name).and_then(|l| l.atom(1)).is_some_and(|a| a.text == "yes")
}

/// What a symbol covers on the sheet, without its texts, and how many pins it has to the right, above, to the left and below.
struct Shape {
    from: Point,
    to: Point,
    pins: [usize; 4],
}

impl Shape {
    fn of(symbol: &List, library: &List, turned: Turned) -> Option<Self> {
        let name = symbol.get("lib_name").or(symbol.get("lib_id"))?.atom(1)?.value();
        let drawn = library.all("symbol").find(|s| s.atom(1).is_some_and(|a| a.value() == name))?;
        let number = |name: &str| symbol.get(name).and_then(|l| value(l, 1)).unwrap_or(1.0) as usize;
        let (unit, style) = (number("unit"), symbol.get("body_style").map_or_else(|| number("convert"), |_| number("body_style")));
        // In a library up is positive.
        let place = |[x, y]: Point| {
            let [[a, b], [c, d]] = turned;
            [x * a - y * c, x * b - y * d]
        };
        let mut shape = Shape { from: [i64::MAX; 2], to: [i64::MIN; 2], pins: [0; 4] };
        for part in drawn.all("symbol") {
            let name = part.atom(1)?.value();
            let mut ends = name.rsplit('_').map(|n| n.parse::<usize>().unwrap_or(0));
            let (own_style, own_unit) = (ends.next()?, ends.next()?);
            if (own_unit != 0 && own_unit != unit) || (own_style != 0 && own_style != style) {
                continue;
            }
            for l in part.lists() {
                match l.name() {
                    "rectangle" | "arc" => ["start", "mid", "end"].iter().filter_map(|n| point(l.get(n)?)).for_each(|p| shape.add(place(p))),
                    "circle" => {
                        if let Some(([x, y], r)) = l.get("center").and_then(point).zip(l.get("radius").and_then(|r| value(r, 1))) {
                            let r = (r * 1e6) as i64;
                            [[x - r, y - r], [x + r, y + r]].into_iter().for_each(|p| shape.add(place(p)));
                        }
                    }
                    "polyline" | "bezier" => l.get("pts").into_iter().flat_map(|p| p.all("xy")).filter_map(point).for_each(|p| shape.add(place(p))),
                    "pin" if !says(l, "hide") => shape.pin(l, place),
                    _ => {}
                }
            }
        }
        (shape.from[0] <= shape.to[0]).then_some(shape)
    }

    fn add(&mut self, [x, y]: Point) {
        self.from = [self.from[0].min(x), self.from[1].min(y)];
        self.to = [self.to[0].max(x), self.to[1].max(y)];
    }

    fn pin(&mut self, pin: &List, place: impl Fn(Point) -> Point) {
        let Some((at, p)) = pin.get("at").and_then(|a| Some((a, point(a)?))) else { return };
        let length = (pin.get("length").and_then(|l| value(l, 1)).unwrap_or(0.0) * 1e6) as i64;
        let [x, y] = [[1, 0], [0, 1], [-1, 0], [0, -1]][((value(at, 3).unwrap_or(0.0) / 90.0) as i64).rem_euclid(4) as usize];
        let (outside, inside) = (place(p), place([p[0] + x * length, p[1] + y * length]));
        self.add(inside);
        match [outside[0] - inside[0], outside[1] - inside[1]] {
            [x, _] if x > 0 => self.pins[0] += 1,
            [_, y] if y < 0 => self.pins[1] += 1,
            [x, _] if x < 0 => self.pins[2] += 1,
            [_, y] if y > 0 => self.pins[3] += 1,
            _ => {}
        }
    }
}

/// The symbol with its texts where KiCad would put them, if it is KiCad that puts them in place.
pub(crate) fn arrange(piece: Text, library: Option<&List>) -> Text {
    let Ok(symbol) = parse(&piece) else { return piece };
    let Some(library) = library.filter(|_| says(&symbol, "fields_autoplaced")) else { return piece };
    let Some((turned, place)) = turned_symbol(&symbol).zip(symbol.get("at").and_then(point)) else { return piece };
    let Some(shape) = Shape::of(&symbol, library, turned) else { return piece };
    let seen = |p: &&List| {
        let hidden = says(p, "hide") || p.get("effects").is_some_and(|e| says(e, "hide"));
        !hidden && p.atom(2).is_some_and(|a| !matches!(&*a.value(), "" | "~"))
    };
    let texts: Vec<_> = symbol.all("property").filter(seen).collect();
    let (from, to) = (shape.from, shape.to);
    let supply = symbol.all("property").any(|p| p.atom(1).is_some_and(|a| a.value() == "Reference") && p.atom(2).is_some_and(|a| a.value().starts_with('#')));
    let side = if supply {
        // That of a supply goes on from its pin.
        let [x, y] = [from[0] + to[0], from[1] + to[1]];
        if x.abs() > y.abs() {
            if x > 0 { 0 } else { 2 }
        } else if y < 0 {
            1
        } else {
            3
        }
    } else {
        (0..4).min_by_key(|side| shape.pins[*side]).expect("there are four")
    };
    let n = texts.len() as i64;
    let middle = |axis: usize| (from[axis] + to[axis]).div_euclid(2 * STEP) * STEP;
    let down = |v: i64| v.div_euclid(STEP) * STEP;
    let up = |v: i64| -down(-v);
    let first = [-(n - 1) * STEP + middle(1), down(from[1] - CLEAR - STEP) - (n - 1) * 2 * STEP, -(n - 1) * STEP + middle(1), up(to[1] + CLEAR + STEP)][side];
    let (x, justify) = [(up(to[0] + CLEAR), "left"), (middle(0), ""), (down(from[0] - CLEAR), "right"), (middle(0), "")][side];
    // The angle and the side are those on the symbol, which is turned.
    let level = turned[0][1] == 0;
    let along = if level { turned[0] } else { turned[1].map(|v| -v) };
    let justify = match justify {
        "left" if along[0] < 0 => "right",
        "right" if along[0] < 0 => "left",
        other => other,
    };
    let mut new = Changes::default();
    for (n, text) in texts.iter().enumerate() {
        let (Some(at), Some(effects)) = (text.get("at"), text.get("effects")) else { continue };
        let [x, y] = [place[0] + x, place[1] + first + n as i64 * 2 * STEP].map(millimetres);
        new.set(at.at.clone(), format!("(at {x} {y} {})", if level { 0 } else { 90 }));
        let text = if justify.is_empty() { String::new() } else { format!("(justify {justify})") };
        match effects.get("justify") {
            Some(old) => new.set(old.at.clone(), text),
            None => new.set(effects.at.end - 1..effects.at.end - 1, text),
        }
    }
    new.done(&piece)
}
