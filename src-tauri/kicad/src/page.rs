//! The paper of a sheet or a board, and its title block.

use crate::act::name;
use crate::file::File;
use crate::layout::{number, quote};
use crate::project::{Refused, Work};
use crate::sexpr::parse;
use crate::sheets::text_of;
use crate::text::Text;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// What KiCad knows by name.
const PAPERS: [&str; 15] = ["A5", "A4", "A3", "A2", "A1", "A0", "A", "B", "C", "D", "E", "GERBER", "USLetter", "USLegal", "USLedger"];
/// Of a paper with a size of its own, in millimetres.
const SIZES: std::ops::RangeInclusive<f64> = 10.0..=1200.0;
const TITLE: [&str; 4] = ["title", "date", "rev", "company"];
const COMMENTS: usize = 9;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paper {
    /// Such as "A4", or "User" with a size of its own.
    pub name: String,
    #[serde(default)]
    pub portrait: bool,
    /// In millimetres, across and down.
    #[serde(default)]
    pub size: Option<[f64; 2]>,
}

/// What is to be on a page. What isn't said stays.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Page {
    pub file: PathBuf,
    #[serde(default)]
    pub paper: Option<Paper>,
    /// `title`, `date`, `rev`, `company`, and `1` to `9` for the comments. One without a text goes.
    #[serde(default)]
    pub title: Vec<(String, String)>,
}

/// What a page has on it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Said {
    pub paper: Paper,
    pub title: Vec<(String, String)>,
}

fn find(file: &File, wanted: &str) -> Option<usize> {
    file.pieces().iter().position(|p| name(p) == wanted)
}

pub fn page(file: &File) -> Said {
    let read = |wanted: &str| find(file, wanted).and_then(|at| parse(&file.pieces()[at]).ok());
    let mut paper = Paper { name: "A4".into(), portrait: false, size: None };
    if let Some(list) = read("paper").or_else(|| read("page")) {
        let size = |n: usize| list.atom(n)?.text.parse::<f64>().ok();
        paper.name = list.atom(1).map_or(paper.name, |a| a.value().into_owned());
        paper.size = size(2).zip(size(3)).map(|(w, h)| [w, h]);
        paper.portrait = (2..5).any(|n| list.atom(n).is_some_and(|a| a.text == "portrait"));
    }
    let mut title = Vec::new();
    if let Some(list) = read("title_block") {
        title.extend(TITLE.iter().filter_map(|t| Some((t.to_string(), text_of(&list, t)?))));
        title.extend(list.all("comment").filter_map(|c| Some((c.atom(1)?.text.to_string(), c.atom(2)?.value().into_owned()))));
    }
    title.retain(|(_, text)| !text.is_empty());
    Said { paper, title }
}

fn no<T>(why: impl Into<String>) -> Result<T, Refused> {
    Err(Refused::Missing(why.into()))
}

fn paper_text(paper: &Paper) -> Result<String, Refused> {
    if let Some(size) = paper.size {
        if size.iter().any(|s| !SIZES.contains(s)) {
            return no(format!("Paper can be from {} to {} mm wide and high.", SIZES.start(), SIZES.end()));
        }
        return Ok(format!("\n\t(paper \"User\" {} {})", number(size[0]), number(size[1])));
    }
    if !PAPERS.contains(&&*paper.name) {
        return no(format!("KiCad knows no paper called {}.", paper.name));
    }
    Ok(format!("\n\t(paper {}{})", quote(&paper.name), if paper.portrait { " portrait" } else { "" }))
}

/// Puts a piece in the place of the one with its name, or after the first of `after` that is there.
fn put(work: &mut Work, path: &Path, wanted: &str, after: &[&str], piece: Option<String>) -> Result<(), Refused> {
    let file = work.files().find(|(p, _)| *p == path).ok_or_else(|| Refused::NotOpen(path.into()))?.1;
    let at: Range<usize> = match find(file, wanted) {
        Some(at) => at..at + 1,
        None => after.iter().find_map(|a| find(file, a)).map_or(0..0, |n| n + 1..n + 1),
    };
    work.replace(path, at, piece.into_iter().map(Text::from).collect())
}

/// Gives sheets or boards another paper, and other texts in their title blocks.
pub fn set_pages(work: &mut Work, pages: &[Page]) -> Result<(), Refused> {
    for Page { file: path, paper, title } in pages {
        let file = work.files().find(|(p, _)| *p == path).ok_or_else(|| Refused::NotOpen(path.clone()))?.1;
        let mut said = page(file);
        if let Some(paper) = paper.as_ref().filter(|p| **p != said.paper) {
            let text = paper_text(paper)?;
            put(work, path, "paper", &["uuid", "general", "generator_version", "generator", "version"], Some(text))?;
        }
        let before = said.title.clone();
        for (field, text) in title {
            if !TITLE.contains(&&**field) && !field.parse::<usize>().is_ok_and(|n| (1..=COMMENTS).contains(&n)) {
                return no(format!("A title block has no {field}."));
            }
            said.title.retain(|(f, _)| f != field);
            if !text.is_empty() {
                said.title.push((field.clone(), text.clone()));
            }
        }
        // In the order of KiCad, in which the comments come last.
        said.title.sort_by_key(|(f, _)| TITLE.iter().position(|t| t == f).unwrap_or_else(|| TITLE.len() + f.parse().unwrap_or(0)));
        if said.title != before {
            let line = |(f, text): &(String, String)| format!("\n\t\t({} {})", if TITLE.contains(&&**f) { f.clone() } else { format!("comment {f}") }, quote(text));
            let all: String = said.title.iter().map(line).collect();
            put(work, path, "title_block", &["paper", "page", "uuid", "general", "version"], (!all.is_empty()).then(|| format!("\n\t(title_block{all}\n\t)")))?;
        }
    }
    Ok(())
}
