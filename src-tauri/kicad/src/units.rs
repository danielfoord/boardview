//! Parts that are drawn in several units, which are placed one by one.

use crate::arrange::arrange;
use crate::clip::{Target, each_placed, symbol_of};
use crate::field::set_field;
use crate::layout::tidy;
use crate::place::Changes;
use crate::project::{Project, Refused};
use crate::sexpr::{List, parse};
use crate::sheets::text_of;
use crate::text::Text;
use std::path::Path;

fn wrong(why: String) -> Refused {
    Refused::Missing(why)
}

/// Whether a symbol of a library has something for a unit. `X_2_1` is the second one, as it is usually drawn.
fn has(copy: &List, unit: usize) -> bool {
    let number = unit.to_string();
    copy.all("symbol").any(|u| u.atom(1).is_some_and(|a| a.value().rsplit('_').nth(1) == Some(&number)))
}

/// Another unit of a part that is on a sheet already, to paste: with everything that was changed in the one that is there.
pub fn unit_to_place(project: &Project, to: &Target, reference: &str, unit: usize) -> Result<String, Refused> {
    let files: Vec<_> = project.files().collect();
    let sheet = to.sheets.first().map_or("", |s| s);
    let mut found: Option<(&Path, &Text)> = None;
    let mut taken = false;
    each_placed(&files, to.project, sheet, |path, piece, list, own| {
        if own != reference {
            return;
        }
        taken |= text_of(list, "unit").unwrap_or_else(|| "1".into()) == unit.to_string();
        // One on the same sheet knows what the part is called where else that is used.
        if found.is_none_or(|(p, _)| p != to.file && path == to.file) {
            found = Some((path, piece));
        }
    });
    let (path, piece) = found.ok_or_else(|| wrong(format!("There is no {reference} any more.")))?;
    if taken {
        return Err(wrong(format!("That unit of {reference} is placed already.")));
    }
    let broken = |e: crate::Fault| wrong(format!("{reference} can't be read: {e}."));
    let list = parse(piece).map_err(broken)?;
    let name = symbol_of(&list).unwrap_or_default();
    let missing = || wrong(format!("The sheet has no symbol for {reference}."));
    let library = project.file(path).and_then(|f| f.pieces().iter().find(|p| crate::act::name(p) == "lib_symbols")).ok_or_else(missing)?;
    let all = parse(library).map_err(broken)?;
    let copy = all.all("symbol").find(|s| s.atom(1).is_some_and(|a| a.value() == name)).ok_or_else(missing)?;
    if !has(copy, unit) {
        return Err(wrong(format!("{reference} has no such unit.")));
    }

    let mut new = Changes::default();
    let here = |l: &List| l.at.clone();
    if let Some(at) = list.get("at") {
        new.set(here(at), "(at 0 0 0)");
    }
    if let Some(mirror) = list.get("mirror") {
        new.set(here(mirror), "");
    }
    for of in
        [list.get("unit")].into_iter().flatten().chain(list.get("instances").into_iter().flat_map(|i| i.all("project")).flat_map(|p| p.all("path")).filter_map(|p| p.get("unit")))
    {
        new.set(here(of), format!("(unit {unit})"));
    }
    // Its texts go where KiCad puts them, since this one looks different.
    match (list.get("fields_autoplaced"), list.get("uuid")) {
        (Some(l), _) => new.set(here(l), "(fields_autoplaced yes)"),
        (None, Some(id)) => new.set(id.at.start..id.at.start, "(fields_autoplaced yes) "),
        _ => {}
    }
    for at in list.all("property").filter_map(|p| p.get("at")) {
        new.set(here(at), "(at 0 0 0)");
    }
    let done = new.done(piece);
    let done = set_field(&done, "Reference", reference).unwrap_or(done);
    let copies = format!("(lib_symbols {})", &library[copy.at.clone()]);
    let done = arrange(done, Some(&parse(&copies).map_err(broken)?));
    Ok(format!("{}\n{}\n", tidy(&copies, 0).map_err(broken)?, tidy(done.trim(), 0).map_err(broken)?))
}
