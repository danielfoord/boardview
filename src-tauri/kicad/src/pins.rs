//! Pins as a table, as in a datasheet or a CSV file, and a rectangular symbol made from one.

use crate::contents::numbers;
use crate::symbol::{Draft, Item, TEXT};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;

/// A row of the table. What it doesn't say is empty.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Row {
    pub number: String,
    pub name: String,
    /// One of `DOES` and of `SHAPES`.
    pub does: String,
    pub shape: String,
    /// "left", "right", "top", "bottom", or nothing for where it goes best.
    pub side: String,
    /// 0 is for all units.
    pub unit: usize,
    pub others: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Table {
    pub rows: Vec<Row>,
    /// What was taken for what, and what couldn't be.
    pub notes: Vec<String>,
}

const PITCH: f64 = 2.54;
/// About how wide a letter is.
const LETTER: f64 = 1.2;
/// The most that a cell can have and still be the number of a pin: BGA balls go to AW39.
const LONGEST: usize = 5;

/// What a pin does and its shape, from what a datasheet says. KiCad's own words are among them.
fn does(said: &str) -> Option<&'static str> {
    let said = said.trim().to_lowercase().replace(['_', '-', '.'], " ");
    Some(match &*said {
        "i" | "in" | "input" | "di" | "ai" | "digital input" | "analog input" | "analogue input" | "input pin" | "i pu" | "i pd" | "ipu" | "ipd" => "input",
        "o" | "out" | "output" | "do" | "ao" | "digital output" | "analog output" | "analogue output" => "output",
        "i/o" | "io" | "i o" | "b" | "bi" | "bidir" | "bidirectional" | "bi directional" | "input/output" | "input output" | "in/out" | "dio" | "digital i/o" | "digital io"
        | "i/o/z" | "i/o pu" | "i/od" => "bidirectional",
        "tri state" | "tristate" | "3 state" | "three state" | "oz" | "o/z" | "z" => "tri_state",
        "passive" | "a" | "an" | "analog" | "analogue" | "rf" | "aio" | "a i/o" | "analog i/o" => "passive",
        "p" | "pwr" | "power" | "s" | "ps" | "supply" | "power supply" | "power in" | "power input" | "pi" | "g" | "gnd" | "ground" | "power ground" | "pwr in" | "vcc" | "vdd"
        | "vss" => "power_in",
        "po" | "power out" | "power output" | "pwr out" => "power_out",
        "oc" | "od" | "open collector" | "open drain" | "o/od" => "open_collector",
        "oe" | "open emitter" | "open source" => "open_emitter",
        "nc" | "n/c" | "n c" | "no connect" | "no connection" | "not connected" | "dnc" | "do not connect" | "unconnected" => "no_connect",
        "free" => "free",
        "unspecified" => "unspecified",
        _ => return None,
    })
}

fn shape(said: &str) -> Option<&'static str> {
    Some(match &*said.trim().to_lowercase().replace([' ', '-'], "_") {
        "line" | "normal" => "line",
        "inverted" | "active_low" | "not" => "inverted",
        "clock" | "clk" => "clock",
        "inverted_clock" => "inverted_clock",
        "input_low" => "input_low",
        "clock_low" => "clock_low",
        "output_low" => "output_low",
        "edge_clock_high" | "falling_edge_clock" => "edge_clock_high",
        "non_logic" => "non_logic",
        _ => return None,
    })
}

fn side(said: &str) -> Option<&'static str> {
    Some(match &*said.trim().to_lowercase() {
        "left" | "l" | "west" => "left",
        "right" | "r" | "east" => "right",
        "top" | "t" | "up" | "north" => "top",
        "bottom" | "b" | "down" | "south" => "bottom",
        _ => return None,
    })
}

/// What a supply is called: VDD, VDDA_1, AVCC, 3V3.
fn is_plus(name: &str) -> bool {
    let name = name.to_uppercase();
    let plain = name.trim_start_matches(['A', 'D', 'P', 'E', 'I', 'O', '_', '+']);
    ["VCC", "VDD", "VBAT", "VIN", "VBUS", "VS+", "V+", "VREF+"].iter().any(|s| plain.starts_with(s) || name.starts_with(s)) || matches!(plain, "3V3" | "5V" | "1V8" | "12V")
}
fn is_ground(name: &str) -> bool {
    let name = name.to_uppercase();
    let plain = name.trim_start_matches(['A', 'D', 'P', 'S', 'C', 'R', '_']);
    name.contains("GND") || ["VSS", "VEE", "GROUND", "V-", "VS-", "VREF-"].iter().any(|s| plain.starts_with(s) || name.starts_with(s)) || matches!(&*name, "EP" | "EPAD" | "PAD")
}
fn is_nothing(name: &str) -> bool {
    matches!(&*name.to_uppercase(), "NC" | "N.C." | "N/C" | "DNC" | "NC.")
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Column {
    Number,
    Name,
    Does,
    Shape,
    Side,
    Unit,
    Others,
    Nothing,
}

fn heading(said: &str) -> Option<Column> {
    let said = said.trim().to_lowercase();
    let said = said.trim_end_matches(['.', ':', '#']).trim();
    Some(match said {
        "pin" | "no" | "number" | "pin no" | "pin number" | "pin num" | "pin#" | "#" | "" | "ball" | "pad" | "num" | "pins" | "pin nr" | "nr" => Column::Number,
        "name" | "pin name" | "signal" | "signal name" | "symbol" | "label" | "mnemonic" | "net" => Column::Name,
        "type" | "pin type" | "electrical type" | "i/o" | "io" | "direction" | "dir" | "electrical" | "i/o type" | "kind" => Column::Does,
        "shape" | "graphic style" | "style" | "graphic" => Column::Shape,
        "side" | "position" | "orientation" => Column::Side,
        "unit" | "gate" | "part" | "bank" => Column::Unit,
        "alternate" | "alternates" | "alternate functions" | "alternate function" | "other functions" | "functions" => Column::Others,
        "description" | "function" | "notes" | "note" | "x position" | "y position" | "x" | "y" | "length" | "visible" | "hidden" | "de morgan" => Column::Nothing,
        _ => return None,
    })
}

/// A line of CSV, where a cell in quotes can have the mark in it.
fn cells(line: &str, mark: char) -> Vec<String> {
    let (mut all, mut cell, mut inside) = (Vec::new(), String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if inside && chars.peek() == Some(&'"') => cell.extend(chars.next()),
            '"' if inside || cell.trim().is_empty() => inside = !inside,
            c if c == mark && !inside => all.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    all.push(cell);
    all.iter().map(|c| c.trim().to_string()).collect()
}

fn lines(text: &str) -> Vec<Vec<String>> {
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().map(|l| l.trim_matches([' ', '\r'])).filter(|l| !l.trim().is_empty()).collect();
    let most = |by: &dyn Fn(&str) -> usize| lines.iter().filter(|l| by(l) > 1).count() * 2 > lines.len();
    if let Some(mark) = ['\t', ';', '|', ','].into_iter().find(|m| most(&|l| cells(l, *m).len())) {
        // A table in Markdown has one at each end, and a line of dashes.
        let trimmed = |l: &&str| cells(if mark == '|' { l.trim_matches('|') } else { l }, mark);
        return lines.iter().map(trimmed).filter(|c| !c.iter().all(|c| !c.is_empty() && c.chars().all(|c| "-: ".contains(c)))).collect();
    }
    let wide = |l: &str| l.split("  ").map(str::trim).filter(|c| !c.is_empty()).map(Into::into).collect::<Vec<String>>();
    if most(&|l| wide(l).len()) {
        return lines.iter().map(|l| wide(l)).collect();
    }
    lines.iter().map(|l| l.split_whitespace().map(Into::into).collect()).collect()
}

/// Whether it can be the number of a pin: 12, A7, or several of them.
fn is_number(said: &str) -> bool {
    let one = |s: &str| {
        let letters = s.chars().take_while(char::is_ascii_alphabetic).count();
        let rest = &s[letters..];
        !s.is_empty() && s.len() <= LONGEST && letters <= 2 && !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
    };
    let parts: Vec<&str> = said.split([',', ' ', '-', '–']).filter(|s| !s.is_empty()).collect();
    !parts.is_empty() && parts.iter().all(|p| one(p))
}

/// Which column is what, if no line says so.
fn guessed(rows: &[Vec<String>]) -> Vec<Column> {
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    let share = |n: usize, is: &dyn Fn(&str) -> bool| rows.iter().filter_map(|r| r.get(n)).filter(|c| is(c)).count();
    let mut all = vec![Column::Nothing; wide];
    let best = |of: &[Column], is: &dyn Fn(&str) -> bool| {
        let n = (0..wide).filter(|n| of[*n] == Column::Nothing).max_by_key(|n| (share(*n, is), std::cmp::Reverse(*n)))?;
        (share(n, is) * 2 > rows.len()).then_some(n)
    };
    if let Some(n) = best(&all, &is_number) {
        all[n] = Column::Number;
    }
    if let Some(n) = best(&all, &|c| does(c).is_some()) {
        all[n] = Column::Does;
    }
    if let Some(n) = (0..wide).find(|n| all[*n] == Column::Nothing && share(*n, &|c| !c.is_empty()) * 2 > rows.len()) {
        all[n] = Column::Name;
    }
    if let Some(n) = best(&all, &|c| side(c).is_some()) {
        all[n] = Column::Side;
    }
    all
}

/// Reads what was copied from a datasheet, a spreadsheet or a CSV file.
pub fn pins_in(text: &str) -> Table {
    let mut all = lines(text);
    let mut it = Table::default();
    let headings = |row: &Vec<String>| row.iter().map(|c| heading(c)).collect::<Vec<_>>();
    // Its heading can be a few lines down, and can be there again on the next page.
    let is_heading = |row: &Vec<String>| {
        let found = headings(row);
        found.contains(&Some(Column::Name)) || (found.len() > 1 && found.iter().all(Option::is_some) && found.iter().flatten().filter(|c| **c != Column::Nothing).count() > 1)
    };
    let columns = match all.iter().take(5).position(is_heading) {
        Some(n) => {
            let found: Vec<Column> = headings(&all[n]).into_iter().map(|c| c.unwrap_or(Column::Nothing)).collect();
            all.drain(..=n);
            all.retain(|row| !is_heading(row));
            // The first one counts.
            (0..found.len()).map(|n| if found[..n].contains(&found[n]) { Column::Nothing } else { found[n] }).collect()
        }
        None => guessed(&all),
    };
    let at = |row: &[String], column: Column| columns.iter().position(|c| *c == column).and_then(|n| row.get(n)).cloned().unwrap_or_default();
    if !columns.contains(&Column::Number) {
        it.notes.push("There is no column with the numbers of the pins.".into());
    }
    let (mut unknown, mut elsewhere, mut supplies) = (Vec::<String>::new(), 0, 0);
    for row in &all {
        let (said, name) = (at(row, Column::Number), at(row, Column::Name));
        if said.is_empty() && name.is_empty() {
            continue;
        }
        if matches!(&*said, "-" | "–" | "—") {
            elsewhere += 1;
            continue;
        }
        let kind = at(row, Column::Does);
        let mut what = does(&kind).unwrap_or("unspecified");
        if what == "unspecified" && !matches!(&*kind, "" | "-" | "–" | "unspecified") && !unknown.contains(&kind) {
            unknown.push(kind.clone());
        }
        if what == "unspecified" && (is_plus(&name) || is_ground(&name) || is_nothing(&name)) {
            what = if is_nothing(&name) { "no_connect" } else { "power_in" };
            supplies += 1;
        }
        let others = at(row, Column::Others);
        let new = Row {
            name,
            does: what.into(),
            shape: shape(&at(row, Column::Shape)).unwrap_or("line").into(),
            side: side(&at(row, Column::Side)).unwrap_or("").into(),
            unit: unit(&at(row, Column::Unit)),
            others: others.split(['/', ',', ' ']).map(str::trim).filter(|o| !o.is_empty() && *o != "-").map(Into::into).collect(),
            number: String::new(),
        };
        // A datasheet has all grounds in one line.
        let several = said.replace('–', "-").replace([';', ' '], ",").split(',').filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",");
        let all = if said.contains(|c: char| ",;– -".contains(c)) && is_number(&said) { numbers(&format!("[{several}]")) } else { vec![said] };
        it.rows.extend(all.into_iter().map(|number| Row { number, ..new.clone() }));
    }
    let s = |n: usize| if n == 1 { "" } else { "s" };
    if !unknown.is_empty() {
        it.notes.push(format!("KiCad has no type like {}. Choose one for those pins.", unknown.iter().take(5).map(|u| format!("“{u}”")).collect::<Vec<_>>().join(", ")));
    }
    if supplies > 0 {
        it.notes.push(format!("{supplies} pin{} without a type got one by the name, such as VDD, GND or NC.", s(supplies)));
    }
    if elsewhere > 0 {
        it.notes.push(format!("Left out {elsewhere} row{} without a pin in this package.", s(elsewhere)));
    }
    it
}

/// A number, or a letter as on a drawing.
fn unit(said: &str) -> usize {
    let said = said.trim();
    match said.parse() {
        Ok(n) => n,
        Err(_) => match said.chars().next_back() {
            Some(c) if said.len() == 1 && c.is_ascii_alphabetic() => (c.to_ascii_uppercase() as u8 - b'A') as usize + 1,
            _ => 1,
        },
    }
}

/// PA2 before PA10.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (n, m) = (digits(a), digits(b));
        if n > 0 && m > 0 {
            let value = |s: &str| s.parse::<u64>().unwrap_or(u64::MAX);
            match value(&a[..n]).cmp(&value(&b[..m])) {
                Ordering::Equal => (a, b) = (&a[n..], &b[m..]),
                other => return other,
            }
            continue;
        }
        match (a.chars().next(), b.chars().next()) {
            (Some(x), Some(y)) if x.eq_ignore_ascii_case(&y) => (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]),
            (x, y) => return x.cmp(&y),
        }
    }
}

/// What pins that belong together begin with: PA of PA10. Of something with a slash the first counts.
fn family(name: &str) -> &str {
    let first = name.split(['/', '(']).next().unwrap_or(name).trim();
    first.trim_end_matches(['+', '-', 'P', 'N']).trim_end_matches(|c: char| c.is_ascii_digit() || c == '_')
}

/// Without the marks for a line above it.
fn letters(name: &str) -> f64 {
    name.replace("~{", "").replace('}', "").chars().count() as f64
}

/// Runs of pins on one side, with a gap between two.
type Side<'r> = Vec<Vec<&'r Row>>;

fn rows_of(side: &Side) -> usize {
    side.iter().map(Vec::len).sum::<usize>() + side.len().saturating_sub(1)
}

/// Those that belong together in runs, and all single ones in one.
fn runs<'r>(rows: Vec<&'r Row>) -> Side<'r> {
    let mut all: Vec<(&str, Vec<&'r Row>)> = Vec::new();
    for row in rows {
        match all.iter_mut().find(|(f, _)| *f == family(&row.name)) {
            Some((_, run)) => run.push(row),
            None => all.push((family(&row.name), vec![row])),
        }
    }
    let (single, mut more): (Vec<_>, Vec<_>) = all.into_iter().map(|(_, run)| run).partition(|run| run.len() == 1);
    for run in &mut more {
        run.sort_by(|a, b| natural(&a.name, &b.name).then_with(|| natural(&a.number, &b.number)));
    }
    let single: Vec<_> = single.into_iter().flatten().collect();
    let first = (!single.is_empty()).then_some(single);
    first.into_iter().chain(more).collect()
}

/// The sides of one unit: left, right, top, bottom.
fn sides(rows: &[Row], unit: usize) -> [Side<'_>; 4] {
    let (mut sure, mut any): ([Vec<&Row>; 4], Vec<&Row>) = Default::default();
    for row in rows.iter().filter(|r| r.unit == unit) {
        let n = match (&*row.side, &*row.does) {
            ("left", _) | ("", "input") => 0,
            ("right", _) | ("", "output" | "power_out" | "open_collector" | "open_emitter" | "tri_state") => 1,
            ("top", _) => 2,
            ("bottom", _) => 3,
            (_, "power_in") => 2 + usize::from(is_ground(&row.name)),
            _ => {
                any.push(row);
                continue;
            }
        };
        sure[n].push(row);
    }
    let mut all = sure.map(runs);
    // The rest goes where there is room, in runs, and those that lead nowhere last.
    let (nowhere, any): (Vec<_>, Vec<_>) = any.into_iter().partition(|r| r.does == "no_connect");
    let mut groups = runs(any);
    groups.sort_by_key(|run| std::cmp::Reverse(run.len()));
    groups.extend((!nowhere.is_empty()).then_some(nowhere));
    for run in groups {
        let n = usize::from(rows_of(&all[1]) < rows_of(&all[0]));
        all[n].push(run);
    }
    all
}

fn up(v: f64, step: f64) -> f64 {
    (v / step - 1e-9).ceil() * step
}

/// Draws the units that the rows are for anew: a rectangle with the pins around it, supplies at the top and grounds at the bottom.
/// A pin that was there before keeps what the table doesn't say.
pub fn boxed(draft: &Draft, rows: &[Row]) -> Draft {
    let mut it = draft.clone();
    it.like = None;
    let mut units: Vec<usize> = rows.iter().map(|r| r.unit).collect();
    units.sort_unstable();
    units.dedup();
    let mut before: HashMap<&str, &Item> = HashMap::new();
    for (_, p) in draft.pins() {
        before.entry(&p.number).or_insert(p);
    }
    it.items.retain(|i| !units.contains(&i.unit) && (i.unit != 0 || i.kind == "pin"));
    it.units.retain(|u| u.unit != 0 && u.style < 2);
    (it.demorgan, it.styles) = (false, vec![]);
    it.names_offset = 1.016;
    let mut first: Option<(f64, f64, f64)> = None;
    for unit in units {
        let sides = sides(rows, unit);
        let longest = |side: &Side| side.iter().flatten().map(|r| letters(&r.name)).fold(0.0, f64::max) * LETTER;
        let long = rows.iter().filter(|r| r.unit == unit).map(|r| r.number.chars().count()).max().unwrap_or(0);
        // Room for the number above it, in steps that keep the ends of all pins on the grid.
        let length = if long > 2 { 2.0 * PITCH } else { PITCH };
        let between = sides[2..].iter().map(rows_of).max().unwrap_or(0) as f64 * PITCH;
        let names = longest(&sides[0]) + longest(&sides[1]) + if between == 0.0 { PITCH } else { between + 2.0 * PITCH };
        let half = up((names / 2.0).max(2.0 * PITCH), PITCH);
        let tall = rows_of(&sides[0]).max(rows_of(&sides[1])) as f64 * PITCH;
        let upright = longest(&sides[2]) + longest(&sides[3]) + if between == 0.0 { 0.0 } else { PITCH };
        let high = up((tall + PITCH).max(upright).max(2.0 * PITCH) / 2.0, PITCH);
        it.items.push(Item {
            kind: "rectangle".into(),
            unit,
            style: 1,
            points: vec![[-half, -high], [half, high]],
            width: 0.254,
            dash: "default".into(),
            fill: "background".into(),
            ..Item::default()
        });
        for (n, side) in sides.iter().enumerate() {
            // From the top or the left, in the middle as far as the grid lets it.
            let mut along = if n < 2 { PITCH - high } else { -up((rows_of(side).max(1) - 1) as f64 * PITCH / 2.0, PITCH) };
            for (k, run) in side.iter().enumerate() {
                along += if k > 0 { PITCH } else { 0.0 };
                for row in run {
                    let (point, angle) = match n {
                        0 => ([-half - length, along], 0.0),
                        1 => ([half + length, along], 180.0),
                        2 => ([along, -high - length], 270.0),
                        _ => ([along, high + length], 90.0),
                    };
                    let was = before.get(&*row.number).map_or_else(|| Item { kind: "pin".into(), size: TEXT, number_size: TEXT, ..Item::default() }, |p| (*p).clone());
                    let others = if row.others.is_empty() {
                        was.others.clone()
                    } else {
                        row.others.iter().map(|name| crate::symbol::Other { name: name.clone(), does: row.does.clone(), shape: "line".into() }).collect()
                    };
                    let pin = Item {
                        unit,
                        style: 1,
                        points: vec![point],
                        angle,
                        length,
                        number: row.number.clone(),
                        name: row.name.clone(),
                        does: row.does.clone(),
                        shape: row.shape.clone(),
                        others,
                        ..was
                    };
                    it.items.push(pin);
                    along += PITCH;
                }
            }
        }
        first.get_or_insert((half, high, between));
    }
    // Without what is left over from adding up inches.
    for v in it.items.iter_mut().flat_map(|i| &mut i.points).flatten() {
        *v = (*v * 1e6).round() / 1e6;
    }
    // Above and below the body at its left, where they aren't in the way of a pin.
    if let Some((half, high, _)) = first {
        for (name, y) in [("Reference", -high - 1.27), ("Value", high + 1.27)] {
            if let Some(field) = it.fields.iter_mut().find(|f| f.name == name) {
                (field.points, field.angle, field.justify) = (vec![[-half, y]], 0.0, "left".into());
            }
        }
    }
    it
}

/// The table of the pins that a symbol has.
pub fn rows_in(draft: &Draft) -> Vec<Row> {
    let side = |angle: f64| match angle.rem_euclid(360.0) as u32 {
        0 => "left",
        180 => "right",
        270 => "top",
        _ => "bottom",
    };
    let row =
        |p: &Item| Row { number: p.number.clone(), name: p.name.clone(), does: p.does.clone(), shape: p.shape.clone(), side: side(p.angle).into(), unit: p.unit, others: vec![] };
    draft.pins().filter(|(_, p)| p.style < 2).map(|(_, p)| row(p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short(t: &Table) -> Vec<String> {
        t.rows.iter().map(|r| format!("{} {} {}", r.number, r.name, r.does)).collect()
    }

    #[test]
    fn a_table_is_read_however_it_was_copied() {
        let wanted = ["1 VBAT power_in", "2 PC13 bidirectional", "3 NRST input"];
        for text in [
            "1\tVBAT\tS\n2\tPC13\tI/O\n3\tNRST\tI",
            "Pin,Name,Type,Description\n1,VBAT,S,\"Backup, 1.8 V\"\n2,PC13,I/O,\n3,NRST,I,Reset\n",
            "Name;Pin number;Direction\nVBAT;1;power_in\nPC13;2;bidirectional\nNRST;3;input",
            "| Pin | Name | Type |\n|---|:---|---|\n| 1 | VBAT | S |\n| 2 | PC13 | I/O |\n| 3 | NRST | I |",
            "1  VBAT  S   Backup supply\n2  PC13  I/O  Port C\n3  NRST  I  Reset",
            "1 VBAT S Backup supply\r\n2 PC13 I/O Port\r\n3 NRST I Reset",
            "VBAT\t1\tPower\nPC13\t2\tBidir\nNRST\t3\tInput",
        ] {
            assert_eq!(short(&pins_in(text)), wanted, "{text}");
        }
    }

    #[test]
    fn several_numbers_are_several_pins_and_other_packages_are_left_out() {
        let t = pins_in("Pin\tName\tType\n8, 23–25\tVSS\tS\n-\tPF0\tI/O\nA7\tIRQ\tFT\nEP\tGND\t\n");
        assert_eq!(short(&t), ["8 VSS power_in", "23 VSS power_in", "24 VSS power_in", "25 VSS power_in", "A7 IRQ unspecified", "EP GND power_in"]);
        assert_eq!(
            t.notes,
            [
                "KiCad has no type like “FT”. Choose one for those pins.",
                "1 pin without a type got one by the name, such as VDD, GND or NC.",
                "Left out 1 row without a pin in this package."
            ]
        );
    }
}
