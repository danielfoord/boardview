//! What comes out of a bus: of each member an entry, a wire and a label on it.

use crate::label::{Label, Reach, label_at};
use crate::layout::{number, quote, tidy};
use crate::project::Refused;

/// How far they are apart, and how large an entry is, in millimetres. KiCad has pins this far apart.
const STEP: f64 = 2.54;

/// Nets by their names, as KiCad's text. The bus is at the left and goes down, and the first entry is at the corner of the sheet.
/// `size` is how high the letters are.
pub fn out_of_bus(names: &[String], size: f64, new_id: &mut dyn FnMut() -> String) -> Result<String, Refused> {
    if names.is_empty() {
        return Err(Refused::Missing("Nothing is chosen.".into()));
    }
    // The name has room above the wire.
    let longest = names.iter().map(|n| n.replace("{slash}", "/").chars().filter(|c| !"~{}".contains(*c)).count()).max().unwrap_or_default();
    let end = STEP + (((longest as f64 * size + STEP / 2.0) / STEP).ceil() * STEP).max(2.0 * STEP);
    let (mut all, mut lines) = (Vec::new(), Vec::new());
    for (n, name) in names.iter().enumerate() {
        let (on, off) = (number(n as f64 * STEP), number((n + 1) as f64 * STEP));
        let (x, step) = (number(end), number(STEP));
        all.push(label_at(&Label { reach: Reach::Sheet, text: name.clone(), shape: String::new() }, size, &new_id(), [STEP, (n + 1) as f64 * STEP])?);
        let stroke = "(stroke (width 0) (type default))";
        lines.push(format!("(bus_entry (at 0 {on}) (size {step} {step}) {stroke} (uuid {}))", quote(&new_id())));
        lines.push(format!("(wire (pts (xy {step} {off}) (xy {x} {off})) {stroke} (uuid {}))", quote(&new_id())));
    }
    for line in lines {
        all.push(tidy(&line, 1).map_err(|e| Refused::Missing(e.to_string()))?);
    }
    Ok(all.join("\n\t"))
}
