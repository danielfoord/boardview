//! What a new project starts with, as KiCad 10 saves it.

use crate::act::name;
use crate::file::{File, Kind};
use crate::json;
use crate::layout::quote;
use crate::table::beginning;
use crate::text::Text;
use crate::tree::first_page;
use serde_json::json;

/// Without the names of the project and of its sheets.
const SETTINGS: &str = include_str!("new/settings.json");
const BOARD: &str = include_str!("new/board.kicad_pcb");
/// What KiCad calls the first sheet.
const FIRST: &str = "Root";

/// What is in the file of a new sheet. It has the paper and the title block of another one. Without one it is the first of
/// its project, and only there KiCad says something about fonts.
pub(crate) fn first_pieces(id: &str, like: Option<&File>, page: &str) -> Vec<Text> {
    let mut all = beginning(Kind::Sheet, "");
    all.push(format!("\n\t(uuid {})", quote(id)).into());
    let of = |wanted: &str| like.and_then(|f| f.pieces().iter().find(|p| name(p) == wanted)).cloned();
    all.push(of("paper").unwrap_or_else(|| Text::from("\n\t(paper \"A4\")".to_string())));
    all.extend(of("title_block"));
    all.extend(["\n\t(lib_symbols)".to_string().into(), first_page(page)]);
    all.extend(like.is_none().then(|| "\n\t(embedded_fonts no)".to_string().into()));
    all
}

/// The endings of a new project's files, and what is in them. `id` is for its sheet.
pub fn new_project(called: &str, id: &str) -> Vec<(&'static str, String)> {
    let sheet = crate::table::nothing(Kind::Sheet).with(first_pieces(id, None, "1"));
    let set = |text: String, path: &[&str], value: serde_json::Value| json::set(&text, path, &value).expect("it has a place for it");
    let settings = set(SETTINGS.into(), &["meta", "filename"], format!("{called}.kicad_pro").into());
    let settings = set(settings, &["schematic", "top_level_sheets"], json!([{"filename": format!("{called}.kicad_sch"), "name": FIRST, "uuid": id}]));
    let settings = set(settings, &["sheets"], json!([[id, FIRST]]));
    vec![("kicad_pro", settings), ("kicad_sch", sheet.to_string()), ("kicad_pcb", BOARD.into())]
}

/// What a file of a project is for a copy with another name. None if nothing in it says the name. Fails if it can't be
/// read.
pub fn renamed(kind: Kind, text: &str, old: &str, new: &str) -> Result<Option<String>, String> {
    let file = File::read(kind, text.into()).map_err(|e| e.to_string())?;
    if kind == Kind::Project {
        let mut settings: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let mut now = json::set(text, &["meta", "filename"], &format!("{new}.kicad_pro").into()).ok_or("it isn't a project's settings")?;
        if let Some(all) = settings["schematic"]["top_level_sheets"].as_array_mut() {
            for sheet in all.iter_mut().filter(|s| s["filename"] == format!("{old}.kicad_sch")) {
                sheet["filename"] = format!("{new}.kicad_sch").into();
            }
            now = json::set(&now, &["schematic", "top_level_sheets"], &settings["schematic"]["top_level_sheets"]).unwrap_or(now);
        }
        return Ok(Some(now));
    }
    if kind != Kind::Sheet || old == new {
        return Ok(None);
    }
    // Each symbol and sheet has its reference or its page under the name of the project.
    let (was, now) = (format!("(project {}", quote(old)), format!("(project {}", quote(new)));
    Ok(text.contains(&was).then(|| file.parts().map(|p| if matches!(name(p), "symbol" | "sheet") { p.replace(&was, &now) } else { p.to_string() }).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_project_has_its_settings_a_sheet_and_a_board() {
        let all = new_project("lamp \"1\"", "one");
        assert_eq!(all.iter().map(|(ending, _)| *ending).collect::<Vec<_>>(), ["kicad_pro", "kicad_sch", "kicad_pcb"]);
        for (ending, text) in &all {
            assert_eq!(File::read(Kind::of(ending).unwrap(), text.clone()).unwrap().look_only(), None, "{ending}");
        }
        let settings: serde_json::Value = serde_json::from_str(&all[0].1).unwrap();
        assert_eq!(settings["meta"]["filename"], "lamp \"1\".kicad_pro");
        assert_eq!(settings["schematic"]["top_level_sheets"], json!([{"filename": "lamp \"1\".kicad_sch", "name": "Root", "uuid": "one"}]));
        assert_eq!(
            all[1].1,
            "(kicad_sch\n\t(version 20260306)\n\t(generator \"boardview\")\n\t(generator_version \"10.0\")\n\t(uuid \"one\")\n\t(paper \"A4\")\n\t(lib_symbols)\n\t(sheet_instances\n\t\t(path \"/\"\n\t\t\t(page \"1\")\n\t\t)\n\t)\n\t(embedded_fonts no)\n)\n"
        );
    }

    #[test]
    fn a_copy_of_a_project_goes_by_its_own_name() {
        let settings = "{\n  \"meta\": {\n    \"filename\": \"lamp.kicad_pro\"\n  },\n  \"schematic\": {\n    \"top_level_sheets\": [\n      {\n        \"filename\": \"lamp.kicad_sch\",\n        \"name\": \"lamp\"\n      },\n      {\n        \"filename\": \"b.kicad_sch\"\n      }\n    ]\n  }\n}\n";
        assert_eq!(renamed(Kind::Project, settings, "lamp", "torch").unwrap().unwrap(), settings.replace("lamp.kicad", "torch.kicad"));
        let sheet = "(kicad_sch (version 20260306)\n\t(text \"(project \\\"lamp\\\"\")\n\t(symbol (instances (project \"lamp\" (path \"/1\" (reference \"R1\")))  (project \"lamp 2\")))\n)\n";
        assert_eq!(renamed(Kind::Sheet, sheet, "lamp", "torch").unwrap().unwrap(), sheet.replace("(project \"lamp\" ", "(project \"torch\" "));
        assert_eq!((renamed(Kind::Sheet, sheet, "other", "torch"), renamed(Kind::Board, "(kicad_pcb)", "lamp", "torch")), (Ok(None), Ok(None)));
        assert!(renamed(Kind::Sheet, "(kicad_sch", "lamp", "torch").is_err());
    }
}
