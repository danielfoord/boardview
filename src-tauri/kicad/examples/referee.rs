//! Makes edits to the files of a folder with this library, for `scripts/referee.py` to compare with what KiCad makes of
//! the same edits: `referee <folder> <edits.json> [--mistake]`.
//!
//! An edit is `{"ids": [...], "field": "Value", "value": "10k"}`, `{"was": "R1", "reference": "R99"}`, or `{"file": "a.kicad_pcb", "acts": [...]}` with what
//! the page sends. `{"file": "a.kicad_pcb", "project": "a", "again": "clipboard.txt"}` cuts everything but the sheets, and pastes it.
//! `{"file": "a.kicad_sch", "project": "a", "place": [["Device.kicad_sym", "R", 20, 30]]}` places parts of libraries.
//! Everything else is laid out anew, so that KiCad judges that too.
//!
//! `referee --symbols <from.kicad_sym> <to.kicad_sym> <every>` changes some symbols of a library as the editor does, and adds a chip.
//! `referee --footprints <from.pretty> <to.pretty> <every>` does the same with footprints, and `referee --packages <to.pretty>` makes
//! some from measurements.
//!
//! `referee --project <a.kicad_pro> <steps.json>` makes that project if it isn't there, and changes its sheets and their pages. It says
//! which sheets there are then.
//!
//! `referee --anew <a.kicad_pro> <folder>` makes that project in another folder from nothing: its parts are placed one by one, from
//! their libraries.
//!
//! `referee --nets <a.kicad_pro>` says which pins of that project are connected, by the names of the nets.
//!
//! `referee --update <job.json>` compares the parts in files with libraries, and brings them up to date with others.

use kicad::{
    Act, Draft, File, Item, Kind, List, Mark, Measures, New, Other, Pattern, Project, Refused, Step, Take, Target, Text, Work, act, copy, parse, prepare, set_fields,
    set_reference, tidy,
};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, project: &mut Project) {
    for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        if path.is_dir() {
            walk(&path, project);
        } else if let Some(kind) = path.extension().and_then(|e| Kind::of(e.to_str()?)).filter(|k| *k != Kind::Project) {
            let file = File::read(kind, std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            // KiCad has saved those of the project. Others in the folder can be older.
            if file.look_only().is_none() {
                project.open(&path, file);
            }
        }
    }
}

fn all(work: &mut Work, edits: &[Value], mistake: bool) -> Result<(), Refused> {
    let files: Vec<PathBuf> = work.files().map(|(p, _)| p.into()).collect();
    let mut count = 0u64;
    let mut new_id = || {
        count += 1;
        format!("b0a2d71e-0000-4000-8000-{count:012x}")
    };
    for edit in edits {
        if let Some(was) = edit["was"].as_str() {
            set_reference(work, was, edit["reference"].as_str().unwrap(), None)?;
            continue;
        }
        if let Some(file) = edit["file"].as_str() {
            let path = files.iter().find(|f| f.ends_with(file)).unwrap_or_else(|| panic!("there is no {file} that can be edited"));
            let mut acts: Vec<Act> = serde_json::from_value(edit["acts"].clone()).unwrap();
            // With a decimal too few, for the referee to find.
            for act in acts.iter_mut().filter(|_| mistake) {
                if let Act::Place { steps, .. } = act
                    && let Some(Step::Move(by)) = steps.first_mut()
                {
                    *by = by.map(|mm| (mm * 1e5).trunc() / 1e5);
                }
            }
            act(work, path, &acts)?;
            continue;
        }
        set_fields(work, &[serde_json::from_value(edit.clone()).unwrap()], &mut new_id)?;
    }
    for path in files {
        let pieces = work.files().find(|(p, _)| *p == path).unwrap().1.pieces().to_vec();
        let anew = pieces.iter().map(|p| {
            let list = p.trim_start();
            if list.starts_with('(') { Text::from(format!("{}{}", &p[..p.len() - list.len()], tidy(list, 1).unwrap())) } else { p.clone() }
        });
        work.replace(&path, 0..pieces.len(), anew.collect())?;
    }
    Ok(())
}

/// Cuts and pastes everything on a board or a sheet where it is.
fn again(project: &mut Project, path: &Path, name: &str, clipboard: &Path) {
    let lists = |p: &Project| p.file(path).unwrap().pieces().iter().map(|t| t.to_string()).collect::<Vec<_>>();
    let pieces = lists(project);
    let own = |f: &File| f.pieces().iter().filter_map(|p| parse(p).ok()).find(|l| l.name() == "uuid").map(|l| format!("/{}", l.atom(1).unwrap().value()));
    let first = project.files().find(|(p, _)| p.ends_with(format!("{name}.kicad_sch"))).and_then(|(_, f)| own(f)).unwrap_or_default();
    // Where a place ends that this file is used at: with itself, or with a sheet that names it.
    let called = path.file_name().unwrap().to_string_lossy().into_owned();
    let mut ends: Vec<String> = project.file(path).and_then(own).into_iter().collect();
    for sheet in project.files().flat_map(|(_, f)| f.pieces()).filter_map(|p| parse(p).ok()).filter(|l| l.name() == "sheet") {
        let file = sheet.all("property").find(|p| p.atom(1).is_some_and(|a| a.value() == "Sheetfile")).and_then(|p| p.atom(2));
        if file.is_some_and(|f| f.value().rsplit('/').next() == Some(&*called)) {
            ends.extend(sheet.get("uuid").and_then(|u| u.atom(1)).map(|a| format!("/{}", a.value())));
        }
    }
    let is_locked = |l: &List| l.get("locked").is_some_and(|l| l.atom(1).is_some_and(|a| a.text == "yes"));
    let members = |l: &List| l.get("members").into_iter().flat_map(|m| (1..).map_while(|n| Some(m.atom(n)?.value().into_owned()))).collect::<Vec<_>>();
    let locked: Vec<String> =
        pieces.iter().filter_map(|p| parse(p).ok()).filter(|l| l.name() == "generated" || (l.name() == "group" && is_locked(l))).flat_map(|l| members(&l)).collect();
    let (mut ids, mut sheets) = (Vec::new(), Vec::new());
    for list in pieces.iter().filter_map(|p| parse(p).ok()) {
        // With a place on a sheet that is used more often, it is on each of them.
        for of in list.get("instances").into_iter().flat_map(|i| i.lists()) {
            // A file can still have those of a project that it was copied from, and of where it was once.
            let paths = of.all("path").map(|p| p.atom(1).unwrap().value().into_owned()).filter(|p| p.starts_with(&first) && ends.iter().any(|e| p.ends_with(e.as_str())));
            for path in paths {
                if !sheets.contains(&path) {
                    sheets.push(path);
                }
            }
        }
        if !matches!(list.name(), "sheet" | "group" | "generated" | "image")
            && !is_locked(&list)
            && let Some(id) = list.get("uuid").and_then(|u| u.atom(1)).filter(|id| list.lists().count() > 1 && !locked.contains(&id.value().into_owned()))
        {
            ids.push(id.value().into_owned());
        }
    }
    // Another project can be in the same folder.
    if sheets.is_empty() && path.extension().is_some_and(|e| e == "kicad_sch") {
        return;
    }
    let text = copy(project, path, &ids, sheets.first().map_or("", |s| s)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(clipboard, &text).unwrap();
    project.change("cut", |w| act(w, path, &[Act::Remove { ids }])).unwrap_or_else(|e| panic!("{e}"));
    let mut count = 0u64;
    let mut new_id = || {
        count += 1;
        format!("b0a2d71e-0000-4000-8000-{count:012x}")
    };
    // A board can have the same reference more than once, as those of its holes.
    let keep = path.extension().is_some_and(|e| e == "kicad_pcb");
    let to = Target { file: path, project: name, sheets: &sheets, keep };
    let text = prepare(project, &text, &to, 1, &mut new_id).unwrap_or_else(|e| panic!("{e}")).remove(0);
    project.change("paste", |w| act(w, path, &[Act::Paste { text, steps: vec![] }])).unwrap_or_else(|e| panic!("{e}"));
}

/// What is to be placed on a sheet of a project, as the app has it hang on the pointer.
fn ready(folder: &str, text: &str) -> String {
    let mut project = Project::default();
    walk(Path::new(folder), &mut project);
    let file = project.files().map(|(p, _)| p.to_path_buf()).find(|p| p.extension().is_some_and(|e| e == "kicad_sch")).unwrap();
    prepare(&project, text, &Target { file: &file, project: "", sheets: &[], keep: false }, 1, &mut new_id).unwrap_or_else(|e| panic!("{e}")).remove(0)
}
/// One that no other run has.
fn new_id() -> String {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    format!("{:08x}-{:04x}-4000-8000-{now:012x}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}
fn label(label: &str) -> String {
    kicad::new_label(&serde_json::from_str(label).unwrap(), 1.27, &new_id()).unwrap()
}
fn out(names: &str) -> String {
    kicad::out_of_bus(&serde_json::from_str::<Vec<String>>(names).unwrap(), 1.27, &mut new_id).unwrap()
}

/// Places parts of libraries as the app does. Each one by itself first, and then all at once: it gets slow with so many.
fn place(project: &mut Project, path: &Path, edit: &Value) {
    let on_sheet = path.extension().is_some_and(|e| e == "kicad_sch");
    let empty = project.file(path).unwrap().clone();
    let sheets: Vec<String> =
        empty.pieces().iter().filter_map(|p| parse(p).ok()).filter(|l| l.name() == "uuid" && on_sheet).map(|l| format!("/{}", l.atom(1).unwrap().value())).collect();
    let to = Target { file: path, project: edit["project"].as_str().unwrap(), sheets: &sheets, keep: false };
    let mut count = 0u64;
    let mut new_id = || {
        count += 1;
        format!("b0a2d71e-0000-4000-a000-{count:012x}")
    };
    let (mut library, mut pieces, mut last) = (String::new(), String::new(), None);
    for part in edit["place"].as_array().unwrap() {
        let (from, own) = (Path::new(part[0].as_str().unwrap()), part[1].as_str().unwrap());
        let called = from.file_stem().unwrap().to_string_lossy();
        let text = if on_sheet {
            if last.as_ref().is_none_or(|(p, _)| *p != from) {
                last = Some((from, File::read(Kind::Symbols, std::fs::read_to_string(from).unwrap()).unwrap()));
            }
            kicad::whole_symbol(&[&last.as_ref().unwrap().1], own).and_then(|s| kicad::symbol_to_place(&s, &called, 1, &Default::default()))
        } else {
            kicad::footprint_to_place(&std::fs::read_to_string(from.join(format!("{own}.kicad_mod"))).unwrap(), &called, own)
        };
        let mut alone = Project::default();
        alone.open(path, empty.clone());
        let text = prepare(&alone, &text.unwrap_or_else(|e| panic!("{called}:{own}: {e}")), &to, 1, &mut new_id).unwrap_or_else(|e| panic!("{e}")).remove(0);
        let steps = vec![Step::Move([2, 3].map(|n| part[n].as_f64().unwrap()))];
        alone.change("place", |w| act(w, path, &[Act::Paste { text, steps }])).unwrap_or_else(|e| panic!("{e}"));
        for piece in alone.file(path).unwrap().pieces() {
            match parse(piece).unwrap() {
                l if l.name() == "lib_symbols" => l.all("symbol").for_each(|s| library += &piece[s.at.clone()]),
                l if matches!(l.name(), "symbol" | "footprint") => pieces += piece,
                _ => {}
            }
        }
    }
    let text = if on_sheet { format!("(kicad_sch (lib_symbols {library}) {pieces})") } else { format!("(kicad_pcb {pieces})") };
    let text = prepare(project, &text, &to, 1, &mut new_id).unwrap_or_else(|e| panic!("{e}")).remove(0);
    project.change("place", |w| act(w, path, &[Act::Paste { text, steps: vec![] }])).unwrap_or_else(|e| panic!("{e}"));
}

/// Something new in a symbol. Everything that a kind of thing doesn't have is left out when it is written.
fn new_item(kind: &str, points: &[[f64; 2]]) -> Item {
    Item {
        kind: kind.into(),
        unit: 1,
        style: 1,
        points: points.to_vec(),
        width: 0.254,
        dash: "dash".into(),
        fill: if kind == "text_box" { "none" } else { "background" }.into(),
        size: 1.27,
        number_size: 1.27,
        length: 2.54,
        radius: 2.0,
        number: "N1".into(),
        name: "~{NEW}".into(),
        said: "one \"two\"\nthree".into(),
        does: "input".into(),
        shape: "inverted".into(),
        others: vec![Other { name: "B".into(), does: "output".into(), shape: "clock".into() }],
        ..Item::default()
    }
}

/// Changes of every kind, each to other symbols.
fn edited(draft: &mut Draft, n: usize) {
    // Nothing of its own is there, so that KiCad has only one way to put them in order.
    let far = |p: [f64; 2]| [p[0] + 101.6 + n as f64 % 7.0 * 2.54, p[1] - 101.6];
    for (i, field) in draft.fields.iter_mut().filter(|f| !f.name.starts_with("ki_")).enumerate() {
        match (n + i) % 6 {
            0 => (field.bold, field.hidden) = (!field.bold, !field.hidden),
            1 => (field.italic, field.size) = (!field.italic, 2.0),
            2 => field.justify = ["", "left", "right top", "bottom"][n % 4].into(),
            3 => field.named = !field.named,
            4 => (field.points, field.angle) = (vec![far([0.0, 0.0])], 90.0),
            _ => field.said += "\"x\"",
        }
    }
    if draft.like.is_some() {
        return;
    }
    for (i, item) in draft.items.iter_mut().enumerate() {
        let (pin, text) = (item.kind == "pin", item.kind == "text");
        match (n + i) % 5 {
            0 if pin => (item.does, item.shape, item.length) = ("bidirectional".into(), "clock".into(), 5.08),
            1 if pin => (item.name, item.number_size, item.hidden) = ("~{RESET}".into(), 1.0, !item.hidden),
            2 if pin => item.others = vec![Other { name: "A \"q\"".into(), does: "input".into(), shape: "line".into() }],
            0 | 1 if text => (item.bold, item.justify, item.angle) = (true, "left top".into(), 90.0),
            0 if !pin && !text => (item.width, item.dash) = (0.3, "dot".into()),
            _ => {}
        }
    }
    let new = match n % 8 {
        0 => new_item("pin", &[far([0.0, 0.0])]),
        1 => new_item("rectangle", &[far([0.0, 0.0]), far([5.08, 2.54])]),
        2 => new_item("arc", &[far([0.0, 0.0]), far([1.27, 1.27]), far([2.54, 0.0])]),
        3 => new_item("circle", &[far([0.0, 0.0])]),
        4 => new_item("polyline", &[far([0.0, 0.0]), far([5.08, 2.54]), far([1.27, 1.27])]),
        5 => new_item("bezier", &[far([0.0, 0.0]), far([5.08, 2.54]), far([1.27, 1.27]), far([2.54, 2.54])]),
        6 => new_item("text", &[far([0.0, 0.0])]),
        _ => new_item("text_box", &[far([0.0, 0.0]), far([10.16, 5.08])]),
    };
    draft.items.push(new);
    match n % 5 {
        0 => draft.names_hidden = !draft.names_hidden,
        1 => draft.numbers_hidden = !draft.numbers_hidden,
        2 => draft.names_offset = [0.0, 0.508, 1.0][n % 3],
        3 => draft.power = ["", "local", "global"][n % 3].into(),
        _ => draft.in_bom = draft.in_bom.map(|b| !b),
    }
}

fn symbols(from: &str, to: &str, every: usize) {
    let (path, mut project) = (Path::new("library.kicad_sym"), Project::default());
    project.open(path, File::read(Kind::Symbols, std::fs::read_to_string(from).unwrap()).unwrap());
    let drafts: Vec<Draft> = project.file(path).unwrap().pieces().iter().filter(|p| p.trim_start().starts_with("(symbol")).map(|p| Draft::read(p).unwrap()).collect();
    let pins: String = (1..=48)
        .map(|n| match n {
            1 | 24 | 36 | 48 => format!("{n}\tVDD\tPower\n"),
            8 | 23 | 35 | 47 => format!("{n}\tVSS\tGround\n"),
            7 => format!("{n}\tNRST\tInput\n"),
            _ => format!("{n}\tP{}{}\tI/O\n", ["A", "B", "C"][n / 17], n % 17),
        })
        .collect();
    let change = |w: &mut Work| {
        for (n, draft) in drafts.iter().step_by(every).enumerate() {
            let mut new = draft.clone();
            edited(&mut new, n);
            // Those that are drawn as it follow its new name.
            if n % 9 == 0 && draft.like.is_none() && !drafts.iter().any(|d| d.like.as_ref() == Some(&draft.name)) {
                new.name += "_2";
            }
            kicad::put_symbol(w, path, Some(&draft.name), &new)?;
        }
        kicad::put_symbol(w, path, None, &kicad::boxed(&Draft::new("BoardView_Chip48"), &kicad::pins_in(&pins).rows))
    };
    project.change("the referee's", change).unwrap_or_else(|e| panic!("{from}: {e}"));
    std::fs::write(to, project.file(path).unwrap().to_string()).unwrap();
}

fn new_mark(kind: &str, points: &[[f64; 2]], layers: &[&str]) -> Mark {
    Mark {
        kind: kind.into(),
        points: points.to_vec(),
        width: 0.12,
        dash: "solid".into(),
        fill: if matches!(kind, "circle" | "polygon" | "rectangle") { "yes" } else { "" }.into(),
        layers: layers.iter().map(|l| l.to_string()).collect(),
        ..Mark::default()
    }
}

/// Changes of every kind, each to other footprints.
fn edited_footprint(draft: &mut Pattern, n: usize) {
    for (i, field) in draft.fields.iter_mut().filter(|f| !f.hidden).enumerate() {
        match (n + i) % 5 {
            0 => (field.bold, field.thick) = (!field.bold, 0.2),
            1 => (field.italic, field.size, field.wide) = (!field.italic, 1.2, 1.1),
            2 => field.justify = ["left", "right top", "bottom", "left mirror"][n % 4].into(),
            3 => (field.points, field.angle, field.layers) = (vec![[1.5, -7.25]], 90.0, vec!["F.Fab".into()]),
            _ => field.hidden = true,
        }
    }
    for (i, item) in draft.items.iter_mut().enumerate() {
        match (&*item.kind, (n + i) % 7) {
            ("pad", 0) if item.shape != "custom" => {
                (item.shape, item.round, item.chamfer, item.cut) = ("roundrect".into(), 0.2, 0.3, vec!["top_left".into(), "bottom_right".into()])
            }
            ("pad", 1) => (item.mask, item.paste, item.clearance, item.zone, item.spoke) = (Some(0.05), Some(-0.02), Some(0.15), Some(1), Some(0.4)),
            ("pad", 2) if item.does == "smd" && item.shape != "custom" && item.property.is_empty() => {
                (item.does, item.hole, item.beside, item.layers) = ("thru_hole".into(), [0.4, 0.7], [0.1, 0.0], vec!["*.Cu".into(), "*.Mask".into()])
            }
            ("pad", 3) if item.shape != "custom" && item.does == "smd" => {
                (item.shape, item.anchor) = ("custom".into(), "rect".into());
                let polygon = new_mark("polygon", &[[0.0, 0.0], [1.5, 0.0], [1.5, 1.0]], &[]);
                let arc = new_mark("arc", &[[0.0, 0.0], [0.5, 0.5], [1.0, 0.0]], &[]);
                item.parts = vec![polygon, arc, new_mark("circle", &[[0.5, 0.5]], &[])];
                item.parts[2].radius = 0.75;
            }
            ("pad", 4) => (item.number, item.angle) = ("Z\"9".into(), 45.0),
            ("polygon", _) if item.points.is_empty() => {}
            ("line" | "rectangle" | "polygon" | "arc", 0) => (item.width, item.dash) = (0.2, "dash".into()),
            ("line" | "rectangle" | "polygon" | "arc" | "circle", 1) => item.points.iter_mut().for_each(|p| *p = [p[0] + 0.5, p[1] - 0.25]),
            ("circle", 2) => item.radius = 0.3,
            ("circle" | "polygon" | "rectangle", 3) => item.fill = if item.fill == "yes" { "no" } else { "yes" }.into(),
            ("text", 0) => (item.said, item.layers, item.justify) = ("two\nlines".into(), vec!["B.SilkS".into()], "mirror".into()),
            _ => {}
        }
    }
    draft.items.push(match n % 7 {
        0 => new_mark("line", &[[10.0, 10.0], [12.0, 11.5]], &["F.SilkS"]),
        1 => new_mark("rectangle", &[[10.0, 10.0], [12.0, 11.5]], &["Dwgs.User"]),
        2 => Mark { radius: 1.25, ..new_mark("circle", &[[10.0, 10.0]], &["F.Fab"]) },
        3 => new_mark("arc", &[[10.0, 10.0], [11.0, 9.0], [12.0, 10.0]], &["F.CrtYd"]),
        4 => new_mark("polygon", &[[10.0, 10.0], [12.0, 10.0], [11.0, 12.0]], &["F.Cu"]),
        5 => new_mark("bezier", &[[10.0, 10.0], [11.0, 9.0], [12.0, 11.0], [13.0, 10.0]], &["F.SilkS"]),
        _ => Mark { name: "user".into(), said: "NEW".into(), size: 1.0, wide: 1.0, thick: 0.15, ..new_mark("text", &[[10.0, 10.0]], &["F.Fab"]) },
    });
    draft.items.push(Mark {
        number: "NEW".into(),
        does: "smd".into(),
        shape: "trapezoid".into(),
        sizes: [1.0, 2.0],
        slant: [0.4, 0.0],
        property: "pad_prop_testpoint".into(),
        ..new_mark("pad", &[[20.0, 20.0]], &["F.Cu", "F.Mask", "F.Paste"])
    });
    match n % 6 {
        0 => draft.mount = "through_hole".into(),
        1 => draft.flags = vec!["board_only".into(), "exclude_from_pos_files".into(), "exclude_from_bom".into()],
        2 => (draft.about, draft.tags) = ("About \"it\"".into(), "one two".into()),
        3 => (draft.mask, draft.clearance, draft.zone) = (Some(0.05), Some(0.2), Some(2)),
        4 => draft.jumpers = Some(true),
        _ => {}
    }
    match draft.models.first_mut() {
        Some(model) => (model.offset, model.rotate[2], model.hidden) = ([0.5, -1.0, 0.25], 90.0, n.is_multiple_of(2)),
        None => draft.models.push(kicad::Model { path: "${KIPRJMOD}/it.step".into(), ..Default::default() }),
    }
}

/// Puts footprints into a library, and writes their files.
fn put(to: &str, drafts: &[Pattern]) {
    let (folder, mut project, mut count) = (Path::new(to), Project::default(), 0u64);
    let mut new_id = || {
        count += 1;
        format!("b0a2d71e-0000-4000-b000-{count:012x}")
    };
    for draft in drafts {
        project.open(&kicad::footprint_file(folder, &draft.name), kicad::nothing(Kind::Footprint));
    }
    let all = |w: &mut Work| drafts.iter().try_for_each(|d| kicad::put_footprint(w, folder, None, d, &mut new_id));
    project.change("the referee's", all).unwrap_or_else(|e| panic!("{to}: {e}"));
    std::fs::create_dir_all(folder).unwrap();
    for path in project.unsaved() {
        std::fs::write(path, project.file(path).unwrap().to_string()).unwrap();
    }
}

fn footprints(from: &str, to: &str, every: usize) {
    let mut all: Vec<PathBuf> = std::fs::read_dir(from).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "kicad_mod")).collect();
    all.sort();
    let edited = |(n, path): (usize, &PathBuf)| {
        let mut draft = Pattern::read(&path.file_stem().unwrap().to_string_lossy(), &std::fs::read_to_string(path).unwrap()).unwrap();
        edited_footprint(&mut draft, n);
        draft
    };
    put(to, &all.iter().step_by(every).enumerate().map(edited).collect::<Vec<_>>());
}

fn packages(to: &str) {
    let base = Measures { pitch: 0.5, ..Measures::default() };
    let all = [
        Measures { kind: "sides".into(), pins: 16, body: [[2.9, 3.1]; 2], lead: [[0.18, 0.3], [0.3, 0.5]], thermal: [1.7, 1.7], vias: [3, 3], ..base.clone() },
        Measures { kind: "sides".into(), pins: 48, body: [[6.9, 7.1]; 2], span: [[8.8, 9.2]; 2], lead: [[0.17, 0.27], [0.45, 0.75]], ..base.clone() },
        Measures { kind: "rows".into(), pins: 8, pitch: 1.27, body: [[3.8, 4.0], [4.8, 5.0]], span: [[5.8, 6.2], [0.0; 2]], lead: [[0.31, 0.51], [0.4, 1.27]], ..base.clone() },
        Measures { kind: "rows".into(), pins: 10, body: [[2.9, 3.1]; 2], lead: [[0.18, 0.3], [0.3, 0.5]], thermal: [1.65, 2.38], ..base.clone() },
        Measures { kind: "two".into(), body: [[1.5, 1.7], [0.7, 0.9]], lead: [[0.7, 0.9], [0.2, 0.5]], ..base.clone() },
        Measures { kind: "two".into(), body: [[2.5, 2.9], [1.5, 1.8]], span: [[3.55, 3.95], [0.0; 2]], lead: [[1.0, 1.2], [0.2, 0.5]], marked: true, ..base.clone() },
        Measures {
            kind: "holes".into(),
            pins: 4,
            across: 2,
            pitch: 2.54,
            between: 7.62,
            body: [[6.35, 6.35], [9.27, 9.27]],
            lead: [[0.36, 0.56], [0.0; 2]],
            count: "around".into(),
            ..base.clone()
        },
        Measures { kind: "holes".into(), pins: 5, across: 2, pitch: 2.54, body: [[5.08, 5.08], [12.7, 12.7]], lead: [[0.64, 0.91], [0.0; 2]], ..base.clone() },
        Measures { kind: "balls".into(), pins: 8, across: 8, pitch: 0.8, body: [[8.9, 9.1]; 2], lead: [[0.4, 0.5], [0.0; 2]], empty: [2, 2], ..base },
    ];
    put(to, &all.iter().map(|m| kicad::package(&Pattern::new(&kicad::proposed_name(m)), m)).collect::<Vec<_>>());
}

/// `{"files": [...], "was": {"Device": "Device.pretty"}, "libraries": {...}, "said": "said.json"}`. What differs is said three times: from what
/// the libraries were, from what they are, and once everything is up to date.
fn update(job: &Value) {
    let mut project = Project::default();
    for path in job["files"].as_array().unwrap().iter().map(|f| PathBuf::from(f.as_str().unwrap())) {
        let kind = Kind::of(path.extension().unwrap().to_str().unwrap()).unwrap();
        project.open(&path, File::read(kind, std::fs::read_to_string(&path).unwrap()).unwrap());
    }
    let symbols: RefCell<HashMap<PathBuf, File>> = RefCell::default();
    let from = |libraries: &Value, kind: Kind, name: &str| -> Result<String, String> {
        let (library, name) = name.split_once(':').unwrap();
        let path = PathBuf::from(libraries[library].as_str().ok_or("no such library")?);
        if kind == Kind::Board {
            return std::fs::read_to_string(path.join(format!("{name}.kicad_mod"))).map_err(|e| e.to_string());
        }
        let mut all = symbols.borrow_mut();
        let file = all.entry(path.clone()).or_insert_with(|| File::read(Kind::Symbols, std::fs::read_to_string(&path).unwrap()).unwrap());
        kicad::whole_symbol(&[file], name).map(|t| t.to_string()).map_err(|e| e.to_string())
    };
    let (was, is) = (&job["was"], &job["libraries"]);
    let differs = |project: &Project, libraries: &Value| serde_json::to_value(kicad::compare(project, &|kind, name| from(libraries, kind, name), None)).unwrap();
    let (first, before) = (differs(&project, was), differs(&project, is));
    let ids: Vec<String> = before.as_array().unwrap().iter().flat_map(|r| r["ids"].as_array().unwrap()).map(|i| i.as_str().unwrap().into()).collect();
    let mut count = 0u64;
    let mut new_id = || {
        count += 1;
        format!("b0a2d71e-0000-4000-c000-{count:012x}")
    };
    let new = |kind: Kind, name: &str| from(is, kind, name).map(|text| New { name: name.into(), text, ..New::default() });
    project.change("the referee's", |w| kicad::update(w, &ids, &new, &Take::default(), &mut new_id).map(|_| ())).unwrap_or_else(|e| panic!("{e}"));
    let said = serde_json::json!({"first": first, "before": before, "after": differs(&project, is)});
    std::fs::write(job["said"].as_str().unwrap(), said.to_string()).unwrap();
    for path in project.unsaved() {
        std::fs::write(path, project.file(path).unwrap().to_string()).unwrap();
    }
}

/// Each step has sheets by their number in the list, from 0.
fn project(settings: &Path, steps: &[Value]) {
    let home = settings.parent().unwrap();
    if !settings.exists() {
        let name = settings.file_stem().unwrap().to_str().unwrap();
        for (ending, text) in kicad::new_project(name, "b0a2d71e-0000-4000-8000-00000000abcd") {
            std::fs::write(settings.with_extension(ending), text).unwrap();
        }
    }
    let mut project = Project::default();
    walk(home, &mut project);
    project.open(settings, File::read(Kind::Project, std::fs::read_to_string(settings).unwrap()).unwrap());
    let mut count = 0u64;
    let mut new_id = || {
        count += 1;
        format!("b0a2d71e-0000-4000-8001-{count:012x}")
    };
    let text = |v: &Value| v.as_str().unwrap().to_string();
    for step in steps {
        let sheets = kicad::tree(settings, project.files());
        let path = |v: &Value| sheets[v.as_u64().unwrap() as usize].path.clone();
        if let Some([title, file]) = step["add"].as_array().map(|a| [&a[0], &a[1]]) {
            let file = home.join(text(file));
            if project.file(&file).is_none() {
                project.open(&file, kicad::nothing(Kind::Sheet));
            }
            project.change("add", |w| kicad::add_sheet(w, settings, &text(title), &file, &mut new_id))
        } else if let Some([at, title]) = step["rename"].as_array().map(|a| [&a[0], &a[1]]) {
            project.change("rename", |w| kicad::rename_sheet(w, settings, &path(at), &text(title)))
        } else if let Some([at, to]) = step["move"].as_array().map(|a| [&a[0], &a[1]]) {
            project.change("move", |w| kicad::move_sheet(w, settings, &path(at), to.as_u64().unwrap() as usize))
        } else if let Some(at) = step.get("remove") {
            project.change("remove", |w| kicad::remove_sheet(w, settings, &path(at), false))
        } else {
            let mut pages: Vec<kicad::Page> = serde_json::from_value(step["pages"].clone()).unwrap();
            pages.iter_mut().for_each(|p| p.file = home.join(&p.file));
            project.change("pages", |w| kicad::set_pages(w, &pages))
        }
        .unwrap_or_else(|e| panic!("{step}: {e}"));
    }
    let sheets: Vec<_> =
        kicad::tree(settings, project.files()).into_iter().map(|s| serde_json::json!({"name": s.name, "page": s.page, "file": s.file.file_name().unwrap().to_str()})).collect();
    println!("{}", Value::from(sheets));
    for path in project.unsaved() {
        std::fs::write(path, project.file(path).unwrap().to_string()).unwrap();
    }
}

/// What has to be said of a part that was placed, for it to be as another one.
fn steps_to(list: &List) -> Vec<Step> {
    let at = |n| list.get("at").and_then(|a| a.atom(n)).map_or(0.0, |a| a.text.parse::<f64>().unwrap());
    let mirrored = list.get("mirror").and_then(|m| m.atom(1)).map(|a| Step::Mirror { about: [0.0; 2], down: a.text == "x" });
    [Step::Turn { about: [0.0; 2], by: at(3) }].into_iter().chain(mirrored).chain([Step::Move([at(1), at(2)])]).collect()
}

/// Draws the schematic of a project again, in a new one. What there is no tool for yet is put there as it is.
fn anew(from: &Path, folder: &Path) {
    let (home, name) = (from.parent().unwrap(), from.file_stem().unwrap().to_str().unwrap());
    let (settings, mut old, mut project) = (folder.join(from.file_name().unwrap()), Project::default(), Project::default());
    walk(home, &mut old);
    old.open(from, File::read(Kind::Project, std::fs::read_to_string(from).unwrap()).unwrap());
    for (ending, text) in kicad::new_project(name, "b0a2d71e-0000-4000-8000-00000000abcd") {
        let path = settings.with_extension(ending);
        std::fs::write(&path, &text).unwrap();
        project.open(&path, File::read(Kind::of(ending).unwrap(), text).unwrap());
    }
    let mut count = 0u64;
    let mut new_id = || {
        count += 1;
        format!("b0a2d71e-0000-4000-8002-{count:012x}")
    };
    let value = |l: &List, name: &str| l.get(name).and_then(|n| n.atom(1)).map(|a| a.value().into_owned());
    let there = |path: &Path| folder.join(path.strip_prefix(home).unwrap());
    let pieces = |project: &Project, path: &Path, kind: &str| -> Vec<Text> {
        project.file(path).unwrap().pieces().iter().filter(|p| parse(p).is_ok_and(|l| l.name() == kind)).cloned().collect()
    };
    let mut put = |project: &mut Project, path: &Path, text: &str, steps: Vec<Step>| {
        let sheets: Vec<String> = kicad::tree(&settings, project.files()).into_iter().filter(|s| s.file == path).map(|s| s.path).collect();
        let to = Target { file: path, project: name, sheets: &sheets, keep: false };
        let text = prepare(project, text, &to, 1, &mut new_id).unwrap_or_else(|e| panic!("{e}")).remove(0);
        project.change("place", |w| act(w, path, &[Act::Paste { text, steps }])).unwrap_or_else(|e| panic!("{e}"));
    };

    // The sheets, from the first one down.
    let all = kicad::tree(from, old.files());
    let mut files: Vec<&Path> = Vec::new();
    all.iter().for_each(|s| {
        if !files.contains(&&*s.file) {
            files.push(&s.file)
        }
    });
    for (n, path) in files.iter().enumerate().skip(1) {
        let text = format!(
            "(kicad_sch (version {}) (generator \"boardview\") (generator_version \"10.0\") (uuid \"b0a2d71e-0000-4000-8003-{n:012x}\") (paper \"A4\") (lib_symbols))",
            Kind::Sheet.version()
        );
        project.open(&there(path), File::read(Kind::Sheet, tidy(&text, 0).unwrap() + "\n").unwrap());
    }
    let mut others = 0u64;
    let mut more = || {
        others += 1;
        format!("b0a2d71e-0000-4000-8004-{others:012x}")
    };
    for s in all.iter().filter(|s| s.on.is_none() && s.file != files[0]) {
        project.change("sheet", |w| kicad::add_sheet(w, &settings, &s.name, &there(&s.file), &mut more)).unwrap();
    }
    for path in &files {
        for sheet in pieces(&old, path, "sheet") {
            put(&mut project, &there(path), &format!("(kicad_sch (version {}) {})", Kind::Sheet.version(), &*sheet), vec![]);
        }
    }

    // The parts: of each the first unit from its library, and then the others.
    let library = |id: &str, variant: Option<String>, on: &Path| -> Text {
        let (library, own) = id.split_once(':').unwrap();
        let found = old.files().find(|(p, f)| f.kind() == Kind::Symbols && p.file_stem().is_some_and(|s| s == library));
        found.and_then(|(_, f)| kicad::whole_symbol(&[f], own).ok()).filter(|_| variant.is_none()).unwrap_or_else(|| {
            // What the sheet has of it. That can be another one than the library has, with a name of its own.
            let called = variant.as_deref().unwrap_or(id);
            let copies = pieces(&old, on, "lib_symbols").remove(0);
            let list = parse(&copies).unwrap();
            let copy = list.all("symbol").find(|s| s.atom(1).unwrap().value() == called).unwrap_or_else(|| panic!("there is no {called}"));
            let units = variant.as_ref().map_or_else(String::new, |v| format!("(symbol \"{}_", v.rsplit(':').next().unwrap()));
            let text = copies[copy.at.clone()].replacen(&format!("\"{called}\""), &format!("\"{own}\""), 1);
            Text::from(if units.is_empty() { text } else { text.replace(&units, &format!("(symbol \"{own}_")) })
        })
    };
    let paths = |l: &List| -> Vec<(String, String)> {
        let all = l.get("instances").into_iter().flat_map(|i| i.all("project")).flat_map(|p| p.all("path"));
        all.map(|p| (p.atom(1).unwrap().value().into_owned(), value(p, "reference").unwrap())).collect()
    };
    for path in &files {
        let used: Vec<&str> = all.iter().filter(|s| s.file == *path).map(|s| &*s.path).collect();
        let to = there(path);
        let mut parts: Vec<(Vec<String>, usize, Text)> = pieces(&old, path, "symbol")
            .into_iter()
            .map(|piece| {
                let list = parse(&piece).unwrap();
                let called = paths(&list);
                let own = used.iter().map(|u| called.iter().find(|(p, _)| p == u).unwrap().1.clone()).collect();
                let unit = value(&list, "unit").map_or(1, |u| u.parse().unwrap());
                drop(list);
                (own, unit, piece)
            })
            .collect();
        parts.sort_by(|a, b| kicad::natural(&a.0[0], &b.0[0]).then(a.1.cmp(&b.1)));
        for (own, unit, piece) in parts {
            let list = parse(&piece).unwrap();
            let sheets: Vec<String> = kicad::tree(&settings, project.files()).into_iter().filter(|s| s.file == to).map(|s| s.path).collect();
            let target = Target { file: &to, project: name, sheets: &sheets, keep: false };
            let text = kicad::unit_to_place(&project, &target, &own[0], unit).unwrap_or_else(|_| {
                let id = value(&list, "lib_id").unwrap();
                kicad::symbol_to_place(&library(&id, value(&list, "lib_name"), path), id.split_once(':').unwrap().0, unit, &HashMap::new()).unwrap()
            });
            let before: Vec<String> = pieces(&project, &to, "symbol").iter().filter_map(|p| value(&parse(p).unwrap(), "uuid")).collect();
            put(&mut project, &to, &text, steps_to(&list));
            let new = pieces(&project, &to, "symbol").into_iter().find(|p| !before.contains(&value(&parse(p).unwrap(), "uuid").unwrap())).unwrap();
            let (new_list, id) = (parse(&new).unwrap(), value(&parse(&new).unwrap(), "uuid").unwrap());
            let place = |l: &List, text: &str| (text[l.get("at").unwrap().at.clone()].to_string(), value(l, "mirror"));
            assert_eq!(place(&new_list, &new), place(&list, &piece), "{own:?} is somewhere else");
            let (has, sets) = (kicad::fields(&new), kicad::fields(&piece).into_iter().filter(|(n, _)| n != "Reference"));
            let sets: Vec<_> = sets
                .filter(|s| !has.contains(s))
                .map(|(field, value)| serde_json::from_value(serde_json::json!({"ids": [&id], "field": field, "value": value})).unwrap())
                .collect();
            if !sets.is_empty() {
                project.change("fields", |w| set_fields(w, &sets, &mut more)).unwrap();
            }
            let is: Vec<String> = sheets.iter().map(|s| paths(&new_list).into_iter().find(|(p, _)| p == s).unwrap().1).collect();
            // By way of others, since one can have what the other is to get.
            let others: Vec<_> = is.iter().zip(&own).enumerate().filter(|(_, (a, b))| a != b).map(|(n, (was, wanted))| (was.clone(), format!("{wanted}X{n}"), wanted)).collect();
            for (from, to) in others.iter().map(|(was, between, _)| (was, between)).chain(others.iter().map(|(_, between, wanted)| (between, *wanted))) {
                project.change("reference", |w| set_reference(w, from, to, None)).unwrap_or_else(|e| panic!("{from} to {to}: {e}"));
            }
        }
        let file = old.file(path).unwrap();
        for piece in ["label", "global_label", "hierarchical_label", "netclass_flag"].iter().flat_map(|kind| pieces(&old, path, kind)) {
            let list = parse(&piece).unwrap();
            let id = value(&list, "uuid").unwrap();
            let text = kicad::new_label(&kicad::label_of(file, &id).unwrap(), 1.27, &id).unwrap();
            let before: Vec<Text> = pieces(&project, &to, list.name());
            put(&mut project, &to, &text, steps_to(&list));
            let new = pieces(&project, &to, list.name()).into_iter().find(|p| !before.contains(p)).unwrap();
            assert_eq!(new[parse(&new).unwrap().get("at").unwrap().at.clone()], piece[list.get("at").unwrap().at.clone()], "{id} is somewhere else");
        }
        let rest = ["wire", "bus", "bus_entry", "junction", "no_connect"];
        let rest: Vec<String> = rest.iter().flat_map(|kind| pieces(&old, path, kind)).map(|p| p.to_string()).collect();
        if !rest.is_empty() {
            project.change("the rest", |w| act(w, &to, &[Act::Add { pieces: rest }])).unwrap();
        }
    }
    for path in project.unsaved() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, project.file(path).unwrap().to_string()).unwrap();
    }
}

/// All sheets in the folder of a project, and its settings. Older ones too.
fn to_look(settings: &Path, files: &mut Vec<(PathBuf, File)>, folder: &Path) {
    for path in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
        if path.is_dir() {
            to_look(settings, files, &path);
        } else if let Some(kind) = Kind::at(&path).filter(|k| *k == Kind::Sheet || path == settings) {
            files.push((path.clone(), File::read(kind, std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()))));
        }
    }
}

fn say_nets(settings: &Path) {
    let mut files = Vec::new();
    to_look(settings, &mut files, settings.parent().unwrap());
    let all = kicad::nets(settings, files.iter().map(|(p, f)| (&**p, f)));
    println!("{}", serde_json::json!(all.iter().filter(|n| !n.pins.is_empty()).map(|n| serde_json::json!([n.name, n.pins])).collect::<Vec<_>>()));
}

/// Another name for a bus, with members of other names.
fn other_bus(text: &str, n: usize) -> String {
    let group = text.char_indices().find(|(at, c)| *c == '{' && !text[..*at].ends_with(['~', '_', '^']) && !text[*at..].starts_with("{slash}"));
    let at = group.map(|(at, _)| at).or_else(|| text.rfind('[')).unwrap_or_default();
    format!("{}B{n}x{}", &text[..at], &text[at..])
}

/// Gives up to `most` of the nets and as many buses other names, one after the other, and writes the files. It says which, and
/// which not and why.
fn rename(settings: &Path, most: usize) {
    let (mut files, mut project) = (Vec::new(), Project::default());
    to_look(settings, &mut files, settings.parent().unwrap());
    files.extend(Some(settings.with_extension("kicad_pcb")).filter(|p| p.exists()).map(|p| (p.clone(), File::read(Kind::Board, std::fs::read_to_string(&p).unwrap()).unwrap())));
    let was: HashMap<PathBuf, String> = files.iter().map(|(p, f)| (p.clone(), f.to_string())).collect();
    files.into_iter().for_each(|(p, f)| project.open(&p, f));
    let named: Vec<String> = kicad::nets(settings, project.files()).into_iter().filter(|n| !n.said.is_empty()).map(|n| n.name).collect();
    let (mut names, mut not) = (Vec::new(), Vec::new());
    for (n, name) in named.iter().step_by(named.len().div_ceil(most).max(1)).enumerate() {
        // One that was renamed with another before has the other name by now.
        let name = names.iter().flatten().fold(name.clone(), |at, (a, b): &(String, String)| if *a == at { b.clone() } else { at });
        let to = format!("New {}{n}", ["~{A}/", "", "z"][n % 3]);
        let mut done = None;
        match project.change("Rename a Net", |work| kicad::rename_net(work, settings, &name, None, &to).map(|r| done = Some(r))) {
            Ok(_) => names.push(done.unwrap().nets),
            Err(why) => not.push((name, why.to_string())),
        }
    }
    let (count, mut buses) = (names.len(), 0);
    for n in 0..most {
        // The next one that hasn't got another name yet.
        let (nets, all) = kicad::wired(settings, project.files());
        let mut left = all.iter().filter_map(|b| Some((&b.said.first()?.text, &nets[b.members.iter().find_map(|m| m.net)?].name)));
        let is_done = |text: &str| text.contains('B') && text.contains('x') || not.iter().any(|(name, _): &(String, String)| name == text);
        let Some((text, net)) = left.find(|(text, _)| !is_done(text)) else { break };
        let mut done = None;
        match project.change("Rename a Bus", |work| kicad::rename_net(work, settings, net, Some(text), &other_bus(text, n)).map(|r| done = Some(r))) {
            Ok(_) => (names.push(done.unwrap().nets), buses += 1).1,
            Err(why) => not.push((text.clone(), why.to_string())),
        }
    }
    for (path, file) in project.files().filter(|(p, f)| was[*p] != f.to_string()) {
        std::fs::write(path, file.to_string()).unwrap();
    }
    println!("{}", serde_json::json!({"names": names, "count": [count, buses], "not": not}));
}

/// Puts labels of every kind, shape and direction on the first sheet, and as many that were of another kind before. All
/// labels that were there get another kind too.
fn labels(settings: &Path) {
    use kicad::{Label, Reach};
    const KINDS: [(Reach, &[&str]); 4] = [
        (Reach::Sheet, &[""]),
        (Reach::All, &["input", "output", "bidirectional", "tri_state", "passive"]),
        (Reach::Above, &["input", "output", "bidirectional", "tri_state", "passive"]),
        (Reach::Class, &["round", "dot", "diamond", "rectangle"]),
    ];
    let path = settings.with_extension("kicad_sch");
    let mut project = Project::default();
    project.open(&path, File::read(Kind::Sheet, std::fs::read_to_string(&path).unwrap()).unwrap());
    let is_label = |p: &str| ["label", "global_label", "hierarchical_label", "netclass_flag"].iter().any(|k| p.trim_start()[1..].starts_with(&format!("{k} ")));
    let id_of = |p: &str| parse(p).unwrap().get("uuid").unwrap().atom(1).unwrap().value().into_owned();
    let old: Vec<String> = project.file(&path).unwrap().pieces().iter().filter(|p| is_label(p)).map(|p| id_of(p)).collect();
    let mut count = 0;
    project
        .change::<Refused>("Labels", |work| {
            for (n, id) in old.iter().enumerate() {
                let was = kicad::label_of(work.files().next().unwrap().1, id)?;
                let to = KINDS.iter().map(|k| k.0).cycle().skip_while(|k| *k != was.reach).nth(1 + n % 3).unwrap();
                // That of a bus stays one.
                let text = if was.text.contains(['[', '{']) { was.text } else { format!("{} a/b", was.text) };
                kicad::set_label(work, &path, id, &Label { reach: to, text, shape: String::new() })?;
            }
            for (from, _) in KINDS {
                for (to, shapes) in KINDS {
                    for (n, angle) in shapes.iter().flat_map(|s| [0.0, 90.0, 180.0, 270.0].map(|a| (s, a))) {
                        count += 1;
                        let id = format!("{count:08x}-0000-4000-8000-00000000abcd");
                        let text = kicad::new_label(&Label { reach: from, text: "~{A}/B C".into(), shape: String::new() }, 1.27, &id)?;
                        let steps = [Step::Turn { about: [0.0, 0.0], by: angle }, Step::Move([25.4 + 12.7 * (count % 30) as f64, 254.0 + 12.7 * (count / 30) as f64])];
                        act(work, &path, &[Act::Add { pieces: vec![text] }, Act::Place { ids: vec![id.clone()], steps: steps.into() }])?;
                        kicad::set_label(work, &path, &id, &Label { reach: to, text: format!("N{count}"), shape: n.to_string() })?;
                    }
                }
            }
            Ok(())
        })
        .unwrap();
    std::fs::write(&path, project.file(&path).unwrap().to_string()).unwrap();
    println!("{}", serde_json::json!([old.len(), count]));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match &*args[1] {
        "--symbols" => return symbols(&args[2], &args[3], args[4].parse().unwrap()),
        "--footprints" => return footprints(&args[2], &args[3], args[4].parse().unwrap()),
        "--packages" => return packages(&args[2]),
        "--project" => return project(Path::new(&args[2]), &serde_json::from_str::<Vec<Value>>(&std::fs::read_to_string(&args[3]).unwrap()).unwrap()),
        "--anew" => return anew(Path::new(&args[2]), Path::new(&args[3])),
        "--rename" => return rename(Path::new(&args[2]), args[3].parse().unwrap()),
        "--label" => return println!("{}", ready(&args[2], &label(&args[3]))),
        "--out" => return println!("{}", ready(&args[2], &out(&args[3]))),
        "--ready" => return println!("{}", ready(&args[2], &args[3])),
        "--labels" => return labels(Path::new(&args[2])),
        "--nets" => return say_nets(Path::new(&args[2])),
        "--update" => return update(&serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap()),
        _ => {}
    }
    let edits: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let mut project = Project::default();
    walk(Path::new(&args[1]), &mut project);
    let (placed, edits): (Vec<Value>, Vec<Value>) = edits.into_iter().partition(|e| e["place"].is_array());
    for edit in placed {
        place(&mut project, &Path::new(&args[1]).join(edit["file"].as_str().unwrap()), &edit);
    }
    let (pasted, edits): (Vec<Value>, Vec<Value>) = edits.into_iter().partition(|e| e["again"].is_string());
    for edit in pasted {
        let path = Path::new(&args[1]).join(edit["file"].as_str().unwrap());
        again(&mut project, &path, edit["project"].as_str().unwrap(), Path::new(edit["again"].as_str().unwrap()));
    }
    project.change("the referee's", |work| all(work, &edits, args.get(3).is_some_and(|a| a == "--mistake"))).unwrap_or_else(|e| panic!("{e}"));
    for path in project.unsaved() {
        std::fs::write(path, project.file(path).unwrap().to_string()).unwrap();
    }
}
