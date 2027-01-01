//! The fields of a symbol or a footprint, such as its value.

use crate::layout::quote;
use crate::place::Changes;
use crate::sexpr::{List, parse};
use crate::text::Text;

/// Its name and value: `(property "Value" "10k" …)`, or in newer files `(property private "Value" "10k" …)`. One without
/// quotes, such as `(property ki_fp_filters "R_*")`, is a note of KiCad's own.
fn field_of<'t, 'a>(list: &'t List<'a>) -> Option<(&'t crate::Atom<'a>, &'t crate::Atom<'a>)> {
    let first = list.atom(1)?;
    let skip = usize::from(!first.quoted() && first.text == "private");
    list.atom(1 + skip).filter(|name| name.quoted()).zip(list.atom(2 + skip))
}

/// In the order of the file.
pub fn fields(piece: &str) -> Vec<(String, String)> {
    parse(piece).map(|list| fields_in(&list)).unwrap_or_default()
}
/// Of a `(property …)` by itself.
pub(crate) fn field_in(property: &List) -> Option<(String, String)> {
    field_of(property).map(|(name, value)| (name.value().into(), value.value().into()))
}
pub(crate) fn fields_in(list: &List) -> Vec<(String, String)> {
    list.all("property").filter_map(field_in).collect()
}

/// The piece with another value for a field. None if it has no such field. Everything else in it stays as it was.
pub fn set_field(piece: &Text, name: &str, value: &str) -> Option<Text> {
    let list = parse(piece).ok()?;
    let (_, old) = list.all("property").filter_map(field_of).find(|(n, _)| n.value() == name)?;
    if old.value() == value {
        return Some(piece.clone());
    }
    let at = old.range();
    Some(Text::from([&piece[..at.start], &quote(value), &piece[at.end..]].concat()))
}

/// The piece with a field that it doesn't have yet, which doesn't show: where the symbol is, or in the middle of the
/// footprint. `id` is for one of a footprint.
pub fn add_field(piece: &Text, name: &str, value: &str, id: &str) -> Option<Text> {
    let list = parse(piece).ok()?;
    let field = format!("(property {} {}", quote(name), quote(value));
    let new = if list.name() == "footprint" {
        let back = list.get("layer")?.atom(1)?.value() == "B.Cu";
        let (layer, mirror) = if back { ("B.Fab", " (justify mirror)") } else { ("F.Fab", "") };
        format!("{field} (at 0 0 0) (layer \"{layer}\") (hide yes) (uuid {}) (effects (font (size 1 1) (thickness 0.15)){mirror}))", quote(id))
    } else {
        let at = list.get("at")?;
        format!("{field} (at {} {} 0) (hide yes) (show_name no) (do_not_autoplace no) (effects (font (size 1.27 1.27))))", at.atom(1)?.text, at.atom(2)?.text)
    };
    let end = list.all("property").filter(|p| field_of(p).is_some()).last()?.at.end;
    let mut changes = Changes::default();
    changes.set(end..end, format!(" {new}"));
    Some(changes.done(piece))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PART: &str = "\n\t(footprint  \"R\"\n\t\t(property \"Value\" \"10k\"  (at 0 0))\n\t\t(property private \"Note\" \"a \\\"b\\\"\")\n\t)";

    #[test]
    fn a_field_gets_another_value_and_the_rest_stays() {
        let part = Text::from(PART.to_string());
        assert_eq!(fields(&part), [("Value".into(), "10k".into()), ("Note".into(), "a \"b\"".into())]);
        assert_eq!(&*set_field(&part, "Value", "4.7k \"x\"").unwrap(), PART.replace("10k", "4.7k \\\"x\\\""));
        assert_eq!(&*set_field(&part, "Note", "").unwrap(), PART.replace("a \\\"b\\\"", ""));
        assert_eq!(set_field(&part, "MPN", "1"), None);
        let own = Text::from(PART.replace("\n\t)", "\n\t\t(property ki_fp_filters \"R_*\")\n\t)"));
        assert_eq!((fields(&own).len(), set_field(&own, "ki_fp_filters", "1")), (2, None));
        // The same again is no change.
        assert_eq!(set_field(&part, "Value", "10k"), Some(part));
    }
}
