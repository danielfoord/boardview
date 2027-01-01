//! Tables on a board: how their cells are turned and flipped.

use crate::item::{Order, Puts};
use crate::place::{Changes, Point, atoms, corner_list, millimetres, point, turned, value};
use crate::sexpr::{List, parse};
use crate::text::Text;

const ORDER: &Order = &[("table_cell", &["start", "end", "pts", "margins", "span", "angle", "layer", "uuid", "effects", "render_cache"])];

/// Gives a cell another angle, if it is another.
pub(crate) fn angle(new: &mut Changes, cell: &List, text: &str) {
    let mut puts = Puts::new(ORDER);
    puts.put(cell, "angle", text);
    puts.give(new);
}

/// As the text in it goes: at the top left, the top right, the bottom right and the bottom left. And whether it is a list of points.
pub(crate) fn corners(cell: &List, angle: f64) -> Option<([Point; 4], bool)> {
    if let Some(pts) = cell.get("pts") {
        let all: Vec<Point> = pts.all("xy").filter_map(point).collect();
        return Some((all.try_into().ok()?, true));
    }
    let (a, b) = (point(cell.get("start")?)?, point(cell.get("end")?)?);
    let ([x, y], [u, v]) = (turned(a, -angle), turned(b, -angle));
    let (left, top, right, bottom) = (x.min(u), y.min(v), x.max(u), y.max(v));
    Some(([[left, top], [right, top], [right, bottom], [left, bottom]].map(|p| turned(p, angle)), false))
}

pub(crate) fn place(new: &mut Changes, cell: &List, corners: [Point; 4], points: bool) {
    let old = || ["start", "end", "pts"].into_iter().filter_map(|n| cell.get(n));
    let [[x, y], _, [u, v], _] = corners.map(|p| p.map(millimetres));
    let text = if points { corner_list(corners) } else { format!("(start {x} {y}) (end {u} {v})") };
    for (n, l) in old().enumerate() {
        new.set(l.at.clone(), if n == 0 { &*text } else { "" });
    }
}

/// Seen from behind, the last column is the first. Of cells that are merged the first one says it, so that is another one then.
/// KiCad leaves that one where it is, and has it lie over the cell beside it.
pub(crate) fn sort_columns(new: &mut Changes, table: &List, piece: &Text) -> Option<()> {
    let columns = value(table.get("column_count")?, 1)? as usize;
    let widths: Vec<_> = atoms(table.get("column_widths")?).collect();
    for (at, with) in widths.iter().zip(widths.iter().rev()) {
        new.atom(at, with.text);
    }
    let wide: Vec<f64> = widths.iter().rev().filter_map(|a| a.text.parse().ok()).collect();
    let cells: Vec<&List> = table.get("cells")?.all("table_cell").collect();
    for row in cells.chunks(columns.max(1)) {
        let mut sorted: Vec<(&List, Text)> = row.iter().rev().map(|c| (*c, Text::from(piece[c.at.clone()].to_string()))).collect();
        for last in 0..sorted.len() {
            let all = sorted[last].0.get("span").and_then(|s| value(s, 1)).unwrap_or(1.0) as usize;
            if all < 2 || all > last + 1 {
                continue;
            }
            let (first, whole) = (last + 1 - all, sorted.remove(last));
            sorted.insert(first, whole);
            let ([from, to, ..], _) = corners(sorted[first].0, turn(sorted[first].0))?;
            let long = ((to[0] - from[0]) as f64).hypot((to[1] - from[1]) as f64);
            let along = |mm: f64| [0, 1].map(|i| from[i] + ((to[i] - from[i]) as f64 / long * mm * 1e6).round() as i64);
            for (n, (cell, text)) in sorted.iter_mut().enumerate().take(last + 1).skip(first + 1) {
                let ([top, .., bottom], points) = corners(cell, turn(cell))?;
                let down = |p: Point| [p[0] + bottom[0] - top[0], p[1] + bottom[1] - top[1]];
                let before: f64 = wide.get(first..n)?.iter().sum();
                let (a, b) = (along(before), along(before + wide.get(n)?));
                let mut moved = Changes::default();
                place(&mut moved, &parse(text).ok()?, [a, b, down(b), down(a)], points);
                *text = moved.done(text);
            }
        }
        for (cell, (_, text)) in row.iter().zip(sorted) {
            new.set(cell.at.clone(), text.trim());
        }
    }
    Some(())
}

fn turn(cell: &List) -> f64 {
    cell.get("angle").and_then(|a| value(a, 1)).unwrap_or(0.0)
}
