//! The fields of a symbol or a footprint, such as its value.

use crate::layout::quote;
use crate::sexpr::{List, parse};
use crate::text::Text;

/// Its name and value: `(property "Value" "10k" …)`, or in newer files `(property private "Value" "10k" …)`.
fn field<'t, 'a>(list: &'t List<'a>) -> Option<(&'t crate::Atom<'a>, &'t crate::Atom<'a>)> {
    let first = list.atom(1)?;
    let skip = usize::from(!first.quoted() && first.text == "private");
    list.atom(1 + skip).zip(list.atom(2 + skip))
}

/// In the order of the file.
pub fn fields(piece: &str) -> Vec<(String, String)> {
    let Ok(list) = parse(piece) else { return Vec::new() };
    list.all("property").filter_map(field).map(|(name, value)| (name.value().into(), value.value().into())).collect()
}

/// The piece with another value for a field. None if it has no such field. Everything else in it stays as it was.
pub fn set_field(piece: &Text, name: &str, value: &str) -> Option<Text> {
    let list = parse(piece).ok()?;
    let (_, old) = list.all("property").filter_map(field).find(|(n, _)| n.value() == name)?;
    if old.value() == value {
        return Some(piece.clone());
    }
    let at = old.range();
    Some(Text::from([&piece[..at.start], &quote(value), &piece[at.end..]].concat()))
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
        // The same again is no change.
        assert_eq!(set_field(&part, "Value", "10k"), Some(part));
    }
}
