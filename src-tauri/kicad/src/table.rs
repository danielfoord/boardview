//! The tables that say where KiCad's libraries are: `sym-lib-table` and `fp-lib-table`, one for all projects and one in
//! each project that has its own.

use crate::file::{File, Kind};
use crate::layout::quote;
use crate::project::{Refused, Work};
use crate::sexpr::{List, parse};
use crate::sheets::text_of;
use crate::text::Text;
use serde::Serialize;
use std::path::Path;

/// A library as a table names it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Row {
    /// What comes before the colon in `Device:R`.
    pub name: String,
    /// "KiCad", "Table" for another table, or another program.
    pub kind: String,
    /// With variables such as `${KIPRJMOD}`.
    pub uri: String,
    pub about: String,
    /// The user has turned it off in KiCad.
    pub off: bool,
}

fn row_of(list: &List) -> Option<Row> {
    let text = |name| text_of(list, name).unwrap_or_default();
    // A word, or with "yes" and "no".
    let off = list.get("disabled").is_some_and(|l| l.atom(1).is_none_or(|a| a.text != "no"));
    Some(Row { name: text_of(list, "name")?, kind: text("type"), uri: text("uri"), about: text("descr"), off })
}

/// In the order of the table.
pub fn rows(table: &File) -> Vec<Row> {
    table.pieces().iter().filter_map(|p| parse(p).ok()).filter(|l| l.name() == "lib").filter_map(|l| row_of(&l)).collect()
}

/// A table, a library or a sheet that isn't there yet. It isn't on the disk as long as there is nothing in it.
pub fn nothing(kind: Kind) -> File {
    let head = match kind {
        Kind::SymbolTable => "(sym_lib_table",
        Kind::FootprintTable => "(fp_lib_table",
        Kind::Symbols => "(kicad_symbol_lib",
        Kind::Footprint => "(footprint",
        Kind::Sheet => "(kicad_sch",
        Kind::DrawingSheet => "(kicad_wks",
        Kind::Board | Kind::Project => unreachable!("a project begins with one"),
    };
    File::read(kind, format!("{head}\n)\n")).expect("it is one").made()
}

/// What a new table, library or sheet has in it before anything else. `name` is that of a footprint.
pub fn beginning(kind: Kind, name: &str) -> Vec<Text> {
    let mut all = vec![format!("\n\t(version {})", kind.version())];
    if matches!(kind, Kind::Symbols | Kind::Footprint | Kind::Sheet) {
        all.extend(["\n\t(generator \"boardview\")".into(), "\n\t(generator_version \"10.0\")".into()]);
    }
    if kind == Kind::Footprint {
        all.insert(0, format!(" {}", quote(name)));
    }
    all.into_iter().map(Text::from).collect()
}

fn no<T>(why: impl Into<String>) -> Result<T, Refused> {
    Err(Refused::Missing(why.into()))
}

/// Why it can't be the name of a library. KiCad puts it before a colon.
pub fn wrong_name(name: &str) -> Option<&'static str> {
    match name {
        "" => Some("A library has to have a name."),
        _ if name.trim() != name => Some("The name of a library can't begin or end with a space."),
        _ if name.contains(|c: char| c.is_control() || ":/\\\"<>|*?%{}".contains(c)) => Some("The name of a library can't have one of : / \\ \" < > | * ? % { } in it."),
        _ => None,
    }
}

/// Adds a library at the end. The table has to be open, and can be one that isn't there yet.
pub fn add_row(work: &mut Work, table: &Path, row: &Row) -> Result<(), Refused> {
    if let Some(why) = wrong_name(&row.name) {
        return no(why);
    }
    let file = work.files().find(|(p, _)| *p == table).ok_or_else(|| Refused::NotOpen(table.into()))?.1;
    // KiCad tells them apart by capital letters, but the files of two can be the same then.
    if rows(file).iter().any(|r| r.name.eq_ignore_ascii_case(&row.name)) {
        return no(format!("There is a library called {} in that table already.", row.name));
    }
    let (at, mut new) = (file.pieces().len(), if file.pieces().is_empty() { beginning(file.kind(), "") } else { Vec::new() });
    let Row { name, kind, uri, about, .. } = row;
    new.push(Text::from(format!("\n\t(lib (name {}) (type {}) (uri {}) (options \"\") (descr {}))", quote(name), quote(kind), quote(uri), quote(about))));
    work.replace(table, at..at, new)
}

/// Takes a library out of a table. The library itself stays.
pub fn remove_row(work: &mut Work, table: &Path, name: &str) -> Result<(), Refused> {
    let file = work.files().find(|(p, _)| *p == table).ok_or_else(|| Refused::NotOpen(table.into()))?.1;
    let is = |p: &Text| parse(p).ok().filter(|l| l.name() == "lib").and_then(|l| row_of(&l)).is_some_and(|r| r.name == name);
    let Some(at) = file.pieces().iter().position(is) else { return no(format!("{name} is no longer in the table.")) };
    work.replace(table, at..at + 1, vec![])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;

    const TABLE: &str = "(sym_lib_table\n\t(version 7)\n\t(lib (name \"KiCad\") (type \"Table\") (uri \"/k/sym-lib-table\") (options \"\") (descr \"KiCad's\"))\n\t(lib (name \"old\")(type \"Legacy\")(uri \"${KIPRJMOD}/old.lib\")(options \"\")(descr \"\")(disabled))\n)\n";

    fn row(name: &str) -> Row {
        Row { name: name.into(), kind: "KiCad".into(), uri: format!("${{KIPRJMOD}}/{name}.kicad_sym"), ..Row::default() }
    }

    #[test]
    fn a_library_is_added_and_removed_and_the_rest_of_the_table_stays() {
        let path = Path::new("/lamp/sym-lib-table");
        let mut project = Project::default();
        project.open(path, File::read(Kind::SymbolTable, TABLE.into()).unwrap());
        let found = rows(project.file(path).unwrap());
        assert_eq!(found.iter().map(|r| (r.name.as_str(), r.kind.as_str(), r.off)).collect::<Vec<_>>(), [("KiCad", "Table", false), ("old", "Legacy", true)]);
        project.change("add", |w| add_row(w, path, &row("parts"))).unwrap();
        let new = "\t(lib (name \"parts\") (type \"KiCad\") (uri \"${KIPRJMOD}/parts.kicad_sym\") (options \"\") (descr \"\"))\n)\n";
        assert_eq!(project.file(path).unwrap().to_string(), format!("{}{new}", TABLE.strip_suffix(")\n").unwrap()));
        let why = |project: &mut Project, name: &str| project.change("add", |w| add_row(w, path, &row(name))).unwrap_err().to_string();
        assert_eq!(why(&mut project, "Parts"), "There is a library called Parts in that table already.");
        assert!(why(&mut project, "a:b").contains("can't have one of"));
        project.change("remove", |w| remove_row(w, path, "parts")).unwrap();
        assert_eq!(project.file(path).unwrap().to_string(), TABLE);
    }

    #[test]
    fn a_table_that_isnt_there_yet_is_made_with_its_first_library_and_gone_when_that_is_undone() {
        let path = Path::new("/lamp/fp-lib-table");
        let mut project = Project::default();
        project.open(path, nothing(Kind::FootprintTable));
        project.change("add", |w| add_row(w, path, &Row { uri: "${KIPRJMOD}/lamp.pretty".into(), ..row("lamp") })).unwrap();
        let text = "(fp_lib_table\n\t(version 7)\n\t(lib (name \"lamp\") (type \"KiCad\") (uri \"${KIPRJMOD}/lamp.pretty\") (options \"\") (descr \"\"))\n)\n";
        assert_eq!(project.file(path).unwrap().to_string(), text);
        assert_eq!(project.unsaved(), [path]);
        // More can be added before it was ever saved.
        project.change("add", |w| add_row(w, path, &row("more"))).unwrap();
        project.undo();
        project.undo();
        assert!(project.unsaved().is_empty() && project.file(path).unwrap().pieces().is_empty());
    }

    #[test]
    fn a_new_footprint_begins_with_its_name() {
        let mut file = nothing(Kind::Footprint);
        file.replace(0..0, beginning(Kind::Footprint, "LED"));
        assert_eq!(file.to_string(), "(footprint \"LED\"\n\t(version 20260206)\n\t(generator \"boardview\")\n\t(generator_version \"10.0\")\n)\n");
        assert_eq!(file.look_only(), None);
    }
}
