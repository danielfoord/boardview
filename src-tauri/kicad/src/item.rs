//! What the symbols and the footprints that are edited have in common: reading a list, and putting only what has changed into it.

use crate::place::{Changes, value};
use crate::project::Refused;
use crate::sexpr::List;
use std::ops::Range;

pub(crate) fn wrong(why: impl Into<String>) -> Refused {
    Refused::Missing(why.into())
}
pub(crate) fn word(list: &List, n: usize) -> String {
    list.atom(n).map(|a| a.value().into_owned()).unwrap_or_default()
}
/// All words after the name of a list.
pub(crate) fn words(list: &List) -> Vec<String> {
    (1..).map_while(|n| list.atom(n)).map(|a| a.value().into_owned()).collect()
}
pub(crate) fn says(list: &List, name: &str) -> String {
    list.get(name).map(|l| word(l, 1)).unwrap_or_default()
}
pub(crate) fn yes(list: &List, name: &str) -> bool {
    list.get(name).is_some_and(|l| l.atom(1).is_none_or(|a| a.text == "yes"))
}
pub(crate) fn said_amount(list: &List, name: &str) -> Option<f64> {
    list.get(name).and_then(|l| value(l, 1))
}
pub(crate) fn amount(list: &List, name: &str) -> f64 {
    said_amount(list, name).unwrap_or(0.0)
}
pub(crate) fn within<'l, 'a>(list: &'l List<'a>, path: &[&str]) -> Option<&'l List<'a>> {
    path.iter().try_fold(list, |l, name| l.get(name))
}

/// A word of KiCad's, which goes into the file without quotes.
pub(crate) fn plain(word: &str) -> Result<&str, Refused> {
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') { Ok(word) } else { Err(wrong(format!("KiCad has no {word}."))) }
}

/// The lists in some others, in KiCad's order.
pub(crate) type Order = [(&'static str, &'static [&'static str])];

/// Lists to put into others, each where KiCad has it.
pub(crate) struct Puts {
    order: &'static Order,
    /// With how far down it is among the lists beside it.
    all: Vec<(usize, Range<usize>, String)>,
}

impl Puts {
    pub fn new(order: &'static Order) -> Self {
        Puts { order, all: vec![] }
    }

    pub fn put(&mut self, into: &List, name: &str, text: &str) {
        let order = self.order.iter().find(|(n, _)| *n == into.name()).map_or(&[][..], |(_, o)| o);
        let (at, text) = place(self.order, into, name, text);
        self.all.push((order.iter().position(|o| *o == name).unwrap_or(order.len()), at, text));
    }

    /// Of two in the same place the one that is given last comes first.
    pub fn give(mut self, new: &mut Changes) {
        self.all.sort_by_key(|(rank, ..)| std::cmp::Reverse(*rank));
        self.all.into_iter().for_each(|(_, at, text)| new.set(at, text));
    }
}

/// Puts a list in the place of the one with its name, or where KiCad has it. Of two in the same place the last one comes first.
pub(crate) fn put(new: &mut Changes, order: &Order, into: &List, name: &str, text: &str) {
    let (at, text) = place(order, into, name, text);
    new.set(at, text);
}

fn place(order: &Order, into: &List, name: &str, text: &str) -> (Range<usize>, String) {
    if let Some(old) = into.get(name) {
        return (old.at.clone(), text.into());
    }
    let order = order.iter().find(|(n, _)| *n == into.name()).map_or(&[][..], |(_, o)| o);
    let before = order.iter().position(|o| *o == name).map_or(order, |n| &order[..n]);
    let words = (0..).map_while(|n| into.atom(n)).last().map_or(into.at.start + 1, |a| a.range().end);
    let at = into.lists().filter(|l| before.contains(&l.name())).map(|l| l.at.end).max().unwrap_or(words.max(into.at.start + 1 + into.name().len()));
    (at..at, if text.is_empty() { String::new() } else { format!(" {text}") })
}

pub(crate) fn font(new: &mut Changes, order: &Order, list: &List, name: &str, text: &str) {
    if let Some(font) = within(list, &["effects", "font"]) {
        put(new, order, font, name, text);
    }
}
