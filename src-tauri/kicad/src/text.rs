//! A part of a file's text, without a copy of its own.

use std::fmt;
use std::ops::{Deref, Range};
use std::sync::Arc;

#[derive(Clone)]
pub struct Text {
    of: Arc<str>,
    at: Range<usize>,
}

impl Text {
    pub(crate) fn part(of: &Arc<str>, at: Range<usize>) -> Self {
        debug_assert!(of.get(at.clone()).is_some());
        Text { of: of.clone(), at }
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Text { at: 0..text.len(), of: text.into() }
    }
}

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.of[self.at.clone()]
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        (Arc::ptr_eq(&self.of, &other.of) && self.at == other.at) || **self == **other
    }
}
impl Eq for Text {}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        (**self).fmt(f)
    }
}
