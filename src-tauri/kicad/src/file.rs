//! A file as pieces of text that can be replaced.

use crate::sexpr::{Fault, Scan, Token, parse};
use crate::text::Text;
use std::fmt;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Board,
    Sheet,
    Symbols,
    Footprint,
    /// The settings of a project. They are JSON, and one piece.
    Project,
    /// Where the libraries are.
    SymbolTable,
    FootprintTable,
    /// The border and the title block, as they are drawn around a page. It is only copied.
    DrawingSheet,
}

impl Kind {
    /// By the name of a file. The tables have no ending.
    pub fn at(path: &Path) -> Option<Self> {
        match path.file_name()?.to_str()? {
            "sym-lib-table" => Some(Kind::SymbolTable),
            "fp-lib-table" => Some(Kind::FootprintTable),
            _ => Self::of(path.extension()?.to_str()?),
        }
    }

    /// A library, or a table of them. None of these belongs to one project alone.
    pub fn is_library(self) -> bool {
        matches!(self, Kind::Symbols | Kind::Footprint | Kind::SymbolTable | Kind::FootprintTable)
    }

    /// Whether a project can get another one, and lose it again. The others it has from its beginning.
    pub fn can_begin(self) -> bool {
        self.is_library() || matches!(self, Kind::Sheet | Kind::DrawingSheet)
    }

    /// By the ending of a file's name.
    pub fn of(extension: &str) -> Option<Self> {
        Some(match extension {
            "kicad_pcb" => Kind::Board,
            "kicad_sch" => Kind::Sheet,
            "kicad_sym" => Kind::Symbols,
            "kicad_mod" => Kind::Footprint,
            "kicad_pro" => Kind::Project,
            "kicad_wks" => Kind::DrawingSheet,
            _ => return None,
        })
    }

    pub(crate) fn names(self) -> &'static [&'static str] {
        match self {
            Kind::Board => &["kicad_pcb"],
            Kind::Sheet => &["kicad_sch"],
            Kind::Symbols => &["kicad_symbol_lib"],
            Kind::Footprint => &["footprint", "module"],
            Kind::Project => &[],
            Kind::SymbolTable => &["sym_lib_table"],
            Kind::FootprintTable => &["fp_lib_table"],
            Kind::DrawingSheet => &["kicad_wks", "page_layout", "drawing_sheet"],
        }
    }

    /// The version of the format that KiCad 10 writes.
    pub fn version(self) -> u32 {
        match self {
            Kind::Board | Kind::Footprint => 20260206,
            Kind::Sheet => 20260306,
            Kind::Symbols => 20251024,
            Kind::Project => 3,
            Kind::SymbolTable | Kind::FootprintTable => 7,
            Kind::DrawingSheet => 20231118,
        }
    }
}

/// Why a file can be shown, but not edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookOnly {
    Older,
    Newer,
}

impl fmt::Display for LookOnly {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            LookOnly::Older => "It was saved by a KiCad before version 10. Open it in KiCad 10 and save it there to edit it here.",
            LookOnly::Newer => "It was saved by a newer KiCad than this BoardView knows.",
        })
    }
}

#[derive(Clone, Debug)]
pub struct File {
    kind: Kind,
    version: u32,
    /// Up to and with the name after the first bracket.
    head: Text,
    /// Each with the white space before it.
    pieces: Vec<Text>,
    /// From the white space before the last bracket on.
    tail: Text,
}

impl File {
    pub fn read(kind: Kind, text: String) -> Result<Self, Fault> {
        let text: Arc<str> = text.into();
        if kind == Kind::Project {
            return Self::settings(&text);
        }
        let (head, pieces, tail) = cut(&text)?;
        let name = &text[..head].trim_start_matches('\u{feff}').trim_start()[1..];
        if !kind.names().contains(&name.trim()) {
            return Err(Fault::new(&text, 0, "it isn't the kind of file that its name says"));
        }
        let part = |at: Range<usize>| Text::part(&text, at);
        let mut file = File { kind, version: 0, head: part(0..head), pieces: pieces.into_iter().map(part).collect(), tail: part(tail..text.len()) };
        let version = file.pieces.iter().take(4).find(|p| p.trim_start().starts_with("(version")).and_then(|p| parse(p).ok()?.atom(1)?.text.parse().ok());
        file.version = version.unwrap_or(0);
        Ok(file)
    }

    fn settings(text: &Arc<str>) -> Result<Self, Fault> {
        let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| Fault { line: e.line(), what: "it isn't valid JSON" })?;
        // One that was never saved by KiCad, or is empty, has none.
        let version = json["meta"]["version"].as_u64().map_or(Kind::Project.version(), |v| v.try_into().unwrap_or(u32::MAX));
        let none = || Text::from(String::new());
        Ok(File { kind: Kind::Project, version, head: none(), pieces: vec![Text::part(text, 0..text.len())], tail: none() })
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// For one that is made here: it is in the newest format before it says so.
    pub(crate) fn made(mut self) -> Self {
        self.version = self.kind.version();
        self
    }

    /// The version of the format that it has.
    pub(crate) fn saved_as(&self) -> u32 {
        self.version
    }

    pub fn look_only(&self) -> Option<LookOnly> {
        // A table has looked the same since KiCad 5, and a drawing sheet is only copied.
        let table = matches!(self.kind, Kind::SymbolTable | Kind::FootprintTable | Kind::DrawingSheet);
        match self.version.cmp(&self.kind.version()) {
            std::cmp::Ordering::Less if table => None,
            std::cmp::Ordering::Less => Some(LookOnly::Older),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(LookOnly::Newer),
        }
    }

    /// With these in it.
    pub(crate) fn with(mut self, pieces: Vec<Text>) -> Self {
        self.pieces = pieces;
        self
    }

    /// In the order of the file: what is directly inside the outermost brackets.
    pub fn pieces(&self) -> &[Text] {
        &self.pieces
    }

    /// Puts other pieces in the place of those in the range, and gives back what was there.
    pub fn replace(&mut self, at: Range<usize>, with: impl IntoIterator<Item = Text>) -> Vec<Text> {
        self.pieces.splice(at, with).collect()
    }

    /// Whether both have the same text. Quick for what is still the text that was read.
    pub fn same(&self, other: &Self) -> bool {
        (&self.head, &self.pieces, &self.tail) == (&other.head, &other.pieces, &other.tail)
    }

    /// The whole text, in parts.
    pub fn parts(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&*self.head).chain(self.pieces.iter().map(|p| &**p)).chain(std::iter::once(&*self.tail))
    }
}

impl fmt::Display for File {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.parts().try_for_each(|p| f.write_str(p))
    }
}

/// Where the head ends, where each piece is, and where the tail begins.
fn cut(text: &str) -> Result<(usize, Vec<Range<usize>>, usize), Fault> {
    let mut scan = Scan::new(text);
    if !matches!(scan.token()?, Some((Token::Open, _))) {
        return Err(Fault::new(text, 0, "it isn't a KiCad file"));
    }
    let Some((Token::Atom, name)) = scan.token()? else { return Err(Fault::new(text, 0, "it isn't a KiCad file")) };
    let (mut pieces, mut from, mut depth) = (Vec::new(), name.end, 1);
    while let Some((token, at)) = scan.token()? {
        match token {
            Token::Open => depth += 1,
            Token::Close => depth -= 1,
            Token::Atom => {}
        }
        if depth == 0 {
            // KiCad doesn't look at what comes after. It stays in the file.
            return Ok((name.end, pieces, from));
        }
        if depth == 1 {
            pieces.push(from..at.end);
            from = at.end;
        }
    }
    Err(Fault::new(text, text.len(), "it ends in the middle"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(text: &str) -> File {
        File::read(Kind::Board, text.into()).unwrap()
    }

    #[test]
    fn a_file_comes_out_as_it_went_in_whatever_is_in_it() {
        for text in [
            "(kicad_pcb (version 20260206)\r\n\t( strange \"a\\\"(b\" (new_in_kicad_12))\n\n\n  )  \n",
            "\u{feff}\n(kicad_pcb\n# made (by hand\n\tword \"ü\" (version 20260206))",
            "(kicad_pcb)",
            "(kicad_pcb (a)))\n(b",
        ] {
            assert_eq!(board(text).to_string(), text);
        }
    }

    #[test]
    fn a_piece_is_replaced_and_the_rest_stays() {
        let mut file = board("(kicad_pcb (version 20260206)\n\t(a 1)\n\t(b  2)\n)\n");
        let was = file.replace(1..2, ["\n\t(c 3)".to_string().into(), "\n\t(d 4)".to_string().into()]);
        assert_eq!(file.to_string(), "(kicad_pcb (version 20260206)\n\t(c 3)\n\t(d 4)\n\t(b  2)\n)\n");
        assert_eq!(was.len(), 1);
        file.replace(1..3, was);
        assert_eq!(file.to_string(), "(kicad_pcb (version 20260206)\n\t(a 1)\n\t(b  2)\n)\n");
    }

    #[test]
    fn only_files_of_kicad_10_can_be_edited() {
        let can = |kind, text: &str| File::read(kind, text.into()).unwrap().look_only();
        assert_eq!(can(Kind::Board, "(kicad_pcb (version 20260206))"), None);
        assert_eq!(can(Kind::Board, "(kicad_pcb (version 20241229))"), Some(LookOnly::Older));
        assert_eq!(can(Kind::Board, "(kicad_pcb (version 20270101))"), Some(LookOnly::Newer));
        assert_eq!(can(Kind::Board, "(kicad_pcb (general))"), Some(LookOnly::Older));
        assert_eq!(can(Kind::Sheet, "(kicad_sch (version 20260306))"), None);
        assert_eq!(can(Kind::Symbols, "(kicad_symbol_lib (version 20251024))"), None);
        assert_eq!(can(Kind::Footprint, "(footprint \"R\" (version 20260206))"), None);
        assert_eq!(can(Kind::Footprint, "(module R (layer F.Cu))"), Some(LookOnly::Older));
        assert_eq!(can(Kind::Project, r#"{"meta": {"version": 3}}"#), None);
        assert_eq!(can(Kind::Project, "{}"), None);
        assert_eq!(can(Kind::Project, r#"{"meta": {"version": 4}}"#), Some(LookOnly::Newer));
    }

    #[test]
    fn a_damaged_file_is_refused_with_the_reason() {
        let why = |kind, text: &str| File::read(kind, text.into()).unwrap_err().to_string();
        assert_eq!(why(Kind::Board, "(kicad_pcb\n(version 1"), "line 2: it ends in the middle");
        assert_eq!(why(Kind::Board, "(kicad_sch)"), "line 1: it isn't the kind of file that its name says");
        assert_eq!(why(Kind::Board, ""), "line 1: it isn't a KiCad file");
        assert_eq!(why(Kind::Project, "{\n"), "line 2: it isn't valid JSON");
    }
}
