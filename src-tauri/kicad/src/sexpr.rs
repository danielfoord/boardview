//! The brackets and words that KiCad's files are made of, with their places in the text.

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;

/// KiCad's own files go down about ten levels. Without an end, a file made of brackets would use up the stack.
const DEEPEST: usize = 100;

/// Why a text can't be read, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub line: usize,
    pub what: &'static str,
}

impl Fault {
    pub(crate) fn new(text: &str, at: usize, what: &'static str) -> Self {
        Fault { line: 1 + text.as_bytes()[..at.min(text.len())].iter().filter(|b| **b == b'\n').count(), what }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}
impl std::error::Error for Fault {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Token {
    Open,
    Close,
    Atom,
}

/// Goes through a text, token by token. What is between two of them is white space, or a comment.
pub(crate) struct Scan<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Scan<'a> {
    pub fn new(text: &'a str) -> Self {
        // Some editors put a mark at the start of a file.
        Scan { text, at: if text.starts_with('\u{feff}') { 3 } else { 0 } }
    }

    fn fault(&self, what: &'static str) -> Fault {
        Fault::new(self.text, self.at, what)
    }

    pub fn token(&mut self) -> Result<Option<(Token, Range<usize>)>, Fault> {
        let bytes = self.text.as_bytes();
        let mut line_start = self.at == 0 || bytes[self.at - 1] == b'\n';
        loop {
            match bytes.get(self.at) {
                None => return Ok(None),
                Some(b'\n') => line_start = true,
                Some(b) if b.is_ascii_whitespace() => {}
                // KiCad passes over a line that begins with this.
                Some(b'#') if line_start => self.at += bytes[self.at..].iter().position(|b| *b == b'\n').unwrap_or(bytes.len() - self.at).max(1) - 1,
                Some(_) => break,
            }
            self.at += 1;
        }
        let from = self.at;
        let token = match bytes[from] {
            b'(' => Token::Open,
            b')' => Token::Close,
            // The second is for files that are stored inside, such as a font. They go over many lines.
            end @ (b'"' | b'|') => {
                let mut to = from + 1;
                loop {
                    match bytes.get(to) {
                        None => return Err(self.fault("a text has no end")),
                        Some(b) if *b == end => break,
                        Some(b'\\') => to += 2,
                        Some(_) => to += 1,
                    }
                }
                self.at = to + 1;
                return Ok(Some((Token::Atom, from..self.at)));
            }
            _ => {
                let end = bytes[from..].iter().position(|b| b.is_ascii_whitespace() || matches!(b, b'(' | b')' | b'"'));
                self.at = end.map_or(bytes.len(), |n| from + n);
                return Ok(Some((Token::Atom, from..self.at)));
            }
        };
        self.at += 1;
        Ok(Some((token, from..self.at)))
    }
}

/// A word, a number or a quoted text, as it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Atom<'a> {
    pub text: &'a str,
    pub at: usize,
}

impl<'a> Atom<'a> {
    pub fn quoted(&self) -> bool {
        self.text.starts_with('"')
    }

    /// Without quotes, and with the signs that they hide.
    pub fn value(&self) -> Cow<'a, str> {
        let Some(inside) = self.text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) else { return self.text.into() };
        if !inside.contains('\\') {
            return inside.into();
        }
        let (mut value, mut chars) = (String::with_capacity(inside.len()), inside.chars());
        while let Some(c) = chars.next() {
            value.push(match (c, if c == '\\' { chars.next() } else { None }) {
                ('\\', Some('n')) => '\n',
                ('\\', Some('r')) => '\r',
                ('\\', Some('t')) => '\t',
                ('\\', Some(other)) => other,
                _ => c,
            });
        }
        value.into()
    }

    pub fn range(&self) -> Range<usize> {
        self.at..self.at + self.text.len()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node<'a> {
    List(List<'a>),
    Atom(Atom<'a>),
}

/// What is between two brackets. The first item is its name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List<'a> {
    pub at: Range<usize>,
    pub items: Vec<Node<'a>>,
}

impl<'a> List<'a> {
    pub fn name(&self) -> &'a str {
        self.atom(0).map_or("", |a| a.text)
    }

    pub fn atom(&self, n: usize) -> Option<&Atom<'a>> {
        match self.items.get(n) {
            Some(Node::Atom(a)) => Some(a),
            _ => None,
        }
    }

    pub fn lists(&self) -> impl Iterator<Item = &List<'a>> {
        self.items.iter().filter_map(|n| if let Node::List(l) = n { Some(l) } else { None })
    }

    pub fn all(&self, name: &str) -> impl Iterator<Item = &List<'a>> {
        self.lists().filter(move |l| l.name() == name)
    }

    /// The first with this name.
    pub fn get(&self, name: &str) -> Option<&List<'a>> {
        self.all(name).next()
    }
}

/// Reads one list with everything in it.
pub fn parse(text: &str) -> Result<List<'_>, Fault> {
    let mut scan = Scan::new(text);
    let mut open: Vec<List> = Vec::new();
    while let Some((token, at)) = scan.token()? {
        match token {
            Token::Open if open.len() == DEEPEST => return Err(Fault::new(text, at.start, "there are too many brackets inside each other")),
            Token::Open => open.push(List { at, items: Vec::new() }),
            Token::Atom => match open.last_mut() {
                Some(list) => list.items.push(Node::Atom(Atom { at: at.start, text: &text[at] })),
                None => return Err(Fault::new(text, at.start, "there is something outside the brackets")),
            },
            Token::Close => {
                let Some(mut list) = open.pop() else { return Err(Fault::new(text, at.start, "a bracket is closed that wasn't opened")) };
                list.at.end = at.end;
                match open.last_mut() {
                    Some(outer) => outer.items.push(Node::List(list)),
                    None => {
                        return match scan.token()? {
                            None => Ok(list),
                            Some((_, at)) => Err(Fault::new(text, at.start, "there is something after the end")),
                        };
                    }
                }
            }
        }
    }
    Err(Fault::new(text, text.len(), if open.is_empty() { "there is nothing in it" } else { "it ends in the middle" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lists_words_and_quoted_texts_with_their_places() {
        let text = r#"(a  "b \"c\" \\ \n(" (d 1.5) e)"#;
        let list = parse(text).unwrap();
        assert_eq!((list.name(), list.at.clone(), list.items.len()), ("a", 0..text.len(), 4));
        let quoted = list.atom(1).unwrap();
        assert_eq!((quoted.value().as_ref(), &text[quoted.range()]), ("b \"c\" \\ \n(", r#""b \"c\" \\ \n(""#));
        let d = list.get("d").unwrap();
        assert_eq!((&text[d.at.clone()], d.atom(1).unwrap().text, d.atom(1).unwrap().quoted()), ("(d 1.5)", "1.5", false));
    }

    #[test]
    fn a_line_that_begins_with_a_hash_is_a_comment_and_others_are_not() {
        let list = parse("(a\n  # not (this\n  #b\n (c #1) \"#2\"\n)\n# end").unwrap();
        assert_eq!(list.items.len(), 3);
        assert_eq!(list.get("c").unwrap().atom(1).unwrap().text, "#1");
    }

    #[test]
    fn a_stored_file_is_one_word_over_many_lines() {
        let list = parse("(data |KLUv/a\n\t\t(\"b=|\n)").unwrap();
        assert_eq!((list.items.len(), list.atom(1).unwrap().text), (2, "|KLUv/a\n\t\t(\"b=|"));
    }

    #[test]
    fn says_what_is_wrong_and_in_which_line() {
        let why = |text: &str| parse(text).unwrap_err().to_string();
        assert_eq!(why("(a\n(b)\n"), "line 3: it ends in the middle");
        assert_eq!(why("(a\n\"b)"), "line 2: a text has no end");
        assert_eq!(why("(a \"b\\"), "line 1: a text has no end");
        assert_eq!(why("(a))"), "line 1: there is something after the end");
        assert_eq!(why(")"), "line 1: a bracket is closed that wasn't opened");
        assert_eq!(why("a"), "line 1: there is something outside the brackets");
        assert_eq!(why(" \n"), "line 2: there is nothing in it");
        assert_eq!(why("#"), "line 1: there is nothing in it");
    }

    #[test]
    fn a_file_of_nothing_but_brackets_is_refused() {
        let why = parse(&"(".repeat(1_000_000)).unwrap_err();
        assert_eq!(why.what, "there are too many brackets inside each other");
    }
}
