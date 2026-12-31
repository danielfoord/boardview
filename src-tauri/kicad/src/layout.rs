//! How KiCad 10 lays its files out. Found by looking at files that it has written, and tested against them.
//!
//! A list with lists in it has each of them on a line of its own, and so has its closing bracket. Points share lines.

use crate::sexpr::{Fault, List, Node, parse};

/// Once a line of points is this long, the next one goes on a new line. A tab counts as one.
const POINTS: usize = 99;
/// The same for the words of any other list, as in a picture's data or the members of a group.
const WORDS: usize = 72;

/// A list as KiCad would write it. `depth` is how many it is inside of. The first line isn't indented.
pub fn tidy(text: &str, depth: usize) -> Result<String, Fault> {
    let mut out = Out { text: String::with_capacity(text.len() + text.len() / 4), line: depth, broken: false };
    out.list(&parse(text)?, depth);
    Ok(out.text)
}

struct Out {
    text: String,
    /// The length of the line so far.
    line: usize,
    /// The words of a list went on in another line. The next bracket that closes has a line of its own then, whichever it is.
    broken: bool,
}

impl Out {
    fn put(&mut self, text: &str) {
        self.text.push_str(text);
        self.line = text.rfind('\n').map_or(self.line + text.len(), |n| text.len() - n - 1);
    }

    fn new_line(&mut self, depth: usize) {
        self.text.push('\n');
        self.text.extend(std::iter::repeat_n('\t', depth));
        self.line = depth;
    }

    fn list(&mut self, list: &List, depth: usize) {
        self.put("(");
        let (mut lists, mut point) = (false, false);
        let breaks = list.name() != "xy";
        for (n, item) in list.items.iter().enumerate() {
            match item {
                Node::Atom(a) => {
                    if n > 0 && breaks && self.line >= WORDS {
                        self.new_line(depth + 1);
                        self.broken = true;
                    } else if n > 0 {
                        self.put(" ");
                    }
                    self.put(a.text);
                    self.broken |= a.text.contains('\n');
                    point = false;
                }
                Node::List(l) => {
                    let after = point && l.name() == "xy";
                    if after && self.line < POINTS {
                        self.put(" ")
                    } else {
                        self.new_line(depth + 1)
                    }
                    self.list(l, depth + 1);
                    (lists, point) = (true, l.name() == "xy");
                }
            }
        }
        if lists || self.broken {
            self.new_line(depth);
            self.broken = false;
        }
        self.put(")");
    }
}

/// A text in quotes, as KiCad writes it.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A length in millimetres or an angle. KiCad keeps six decimals, which is a nanometre, and writes no zeros at the end.
pub fn number(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_inside_a_list_have_their_own_lines_and_words_stay() {
        let tidied = tidy(r#"(property "Value" "10k" (at 0 -1.5 0) (effects (font (size 1 1))))"#, 1).unwrap();
        let expected = "(property \"Value\" \"10k\"\n\t\t(at 0 -1.5 0)\n\t\t(effects\n\t\t\t(font\n\t\t\t\t(size 1 1)\n\t\t\t)\n\t\t)\n\t)";
        assert_eq!(tidied, expected);
        assert_eq!(tidy("( a\n b )", 0).unwrap(), "(a b)");
    }

    #[test]
    fn points_share_lines_until_they_are_long() {
        let tidied = tidy(&format!("(pts {})", "(xy 12.5 100)".repeat(9)), 1).unwrap();
        let lengths: Vec<_> = tidied.lines().map(str::len).collect();
        // Seven are 99 long with the spaces between them and two tabs.
        assert_eq!(lengths, [4, 2 + 7 * 14 - 1, 2 + 2 * 14 - 1, 2]);
    }

    #[test]
    fn numbers_and_texts_are_written_as_kicad_does() {
        let written = [0.0, -0.0, 1.0, 100.0, -2.5, 0.1 + 0.2, 1e-7, -1e-7, 12.3456789].map(number);
        assert_eq!(written, ["0", "0", "1", "100", "-2.5", "0.3", "0", "0", "12.345679"]);
        assert_eq!(quote("a \"b\" \\ \n ü"), "\"a \\\"b\\\" \\\\ \\n ü\"");
        assert_eq!(parse(&format!("({})", quote("\\n\n\"\r"))).unwrap().atom(0).unwrap().value(), "\\n\n\"\r");
    }
}
