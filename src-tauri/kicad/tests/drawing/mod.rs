//! Small made-up schematics for tests, in millimetres. The project is `lamp.kicad_pro`, and its first sheet `ROOT`.
#![allow(dead_code)]

use kicad::{File, Kind, Net, Project, nets};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const ROOT: &str = "/00000000-0000-4000-8000-000000000000";
pub type At = [f64; 2];

pub fn path(name: &str) -> PathBuf {
    Path::new("/made/up").join(name)
}

/// One file, and the places where it is used.
pub struct Draw {
    places: Vec<String>,
    own: String,
    items: String,
    count: usize,
    version: u32,
}

impl Draw {
    /// The first sheet.
    pub fn first() -> Self {
        Self::used(&[ROOT])
    }
    /// A sheet on others: the ids down to it, once for each place where it is used.
    pub fn used(places: &[&str]) -> Self {
        let own = if places == [ROOT] { ROOT[1..].into() } else { format!("{:08x}-0000-4000-8000-00000000f11e", places[0].len() + places.len()) };
        Self { places: places.iter().map(|p| p.to_string()).collect(), own, items: String::new(), count: 0, version: 20260306 }
    }
    pub fn version(mut self, version: u32) -> Self {
        self.version = version;
        self
    }

    fn id(&mut self) -> String {
        self.count += 1;
        format!("{:08x}-{:04x}-4000-8000-000000000001", self.count, self.places[0].len() % 9999)
    }
    pub fn put(mut self, text: &str) -> Self {
        let id = self.id();
        self.items += &format!("\n\t{}", text.replace("@ID", &format!("(uuid \"{id}\")")));
        self
    }

    /// A symbol of `LIBRARY`. Used in several places it has a reference for each, as in `R1/R2`.
    pub fn of(self, symbol: &str, references: &str, value: &str, unit: usize, [x, y]: At) -> Self {
        let first = references.split('/').next().unwrap();
        let uses: String = self.places.iter().zip(references.split('/')).map(|(p, r)| format!("(path \"{p}\" (reference \"{r}\") (unit {unit}))")).collect();
        self.put(&format!(
            "(symbol (lib_id \"t:{symbol}\") (at {x} {y} 0) (unit {unit}) @ID (property \"Reference\" \"{first}\" (at {x} {y} 0)) (property \"Value\" \"{value}\" (at {x} {y} 0)) (instances (project \"lamp\" {uses})))"
        ))
    }
    /// A part with one pin, there.
    pub fn pin(self, references: &str, at: At) -> Self {
        self.of("Pin", references, "Pin", 1, at)
    }
    pub fn supply(self, name: &str, at: At) -> Self {
        self.of("Supply", "#PWR1/#PWR2", name, 1, at)
    }
    pub fn own_supply(self, name: &str, at: At) -> Self {
        self.of("Own", "#PWR3/#PWR4", name, 1, at)
    }
    pub fn wire(self, [a, b]: At, [c, d]: At) -> Self {
        self.put(&format!("(wire (pts (xy {a} {b}) (xy {c} {d})) @ID)"))
    }
    pub fn bus(self, [a, b]: At, [c, d]: At) -> Self {
        self.put(&format!("(bus (pts (xy {a} {b}) (xy {c} {d})) @ID)"))
    }
    /// From a wire to a bus, always as large as KiCad's.
    pub fn entry(self, [x, y]: At) -> Self {
        self.put(&format!("(bus_entry (at {x} {y}) (size 2.54 2.54) @ID)"))
    }
    pub fn dot(self, [x, y]: At) -> Self {
        self.put(&format!("(junction (at {x} {y}) @ID)"))
    }
    pub fn cross(self, [x, y]: At) -> Self {
        self.put(&format!("(no_connect (at {x} {y}) @ID)"))
    }
    pub fn label(self, text: &str, [x, y]: At) -> Self {
        self.put(&format!("(label \"{text}\" (at {x} {y} 0) @ID)"))
    }
    pub fn global(self, text: &str, [x, y]: At) -> Self {
        self.put(&format!("(global_label \"{text}\" (shape input) (at {x} {y} 0) @ID)"))
    }
    pub fn above(self, text: &str, [x, y]: At) -> Self {
        self.put(&format!("(hierarchical_label \"{text}\" (shape input) (at {x} {y} 0) @ID)"))
    }
    /// The sheet with this id on this one. Its pins are at its left edge, each 5 mm below the one before.
    pub fn sheet(self, id: &str, name: &str, file: &str, [x, y]: At, pins: &[&str]) -> Self {
        let pins: String = pins.iter().enumerate().map(|(n, p)| format!("(pin \"{p}\" input (at {x} {} 180) (uuid \"{id}-{n}\"))", y + 5.0 * n as f64)).collect();
        self.put(&format!(
            "(sheet (at {x} {y}) (size 20 50) (uuid \"{id}\") (property \"Sheetname\" \"{name}\" (at {x} {y} 0)) (property \"Sheetfile\" \"{file}\" (at {x} {y} 0)) {pins})"
        ))
    }

    pub fn text(&self) -> String {
        format!("(kicad_sch (version {}) (generator \"eeschema\") (uuid \"{}\") (paper \"A3\") (lib_symbols {LIBRARY}){}\n)", self.version, self.own, self.items)
    }
}

/// `Chip` has a hidden pin for a supply, two pins with one name, one without, one called `~`, and two pins in one place. Each
/// pin is 5 mm below the one before.
const LIBRARY: &str = r#"
(symbol "t:Pin" (symbol "Pin_1_1" (pin passive line (at 0 0 0) (name "") (number "1"))))
(symbol "t:Supply" (power global) (symbol "Supply_1_1" (pin power_in line (at 0 0 0) (name "") (number "1"))))
(symbol "t:Flag" (power global) (symbol "Flag_1_1" (pin power_out line (at 0 0 0) (name "") (number "1"))))
(symbol "t:Own" (power local) (symbol "Own_1_1" (pin power_in line (at 0 0 0) (name "") (number "1"))))
(symbol "t:Chip" (symbol "Chip_1_1"
 (pin input line (at 0 0 0) (name "IN") (number "1")) (pin power_in line (at 0 -5 0) (hide yes) (name "VCC") (number "2"))
 (pin passive line (at 0 -10 0) (name "GND") (number "3")) (pin passive line (at 0 -15 0) (name "GND") (number "4"))
 (pin passive line (at 0 -20 0) (name "") (number "5")) (pin passive line (at 0 -25 0) (name "~") (number "6"))
 (pin passive line (at 0 -30 0) (name "AB") (number "[7-8]"))))
(symbol "t:Two" (symbol "Two_1_1" (pin input line (at 0 0 0) (name "A") (number "1"))) (symbol "Two_2_1" (pin input line (at 0 0 0) (name "A") (number "2"))))"#;

/// The first is the one at the top. `settings` are those of the project.
pub fn project(settings: &str, sheets: &[(&str, Draw)]) -> Project {
    let mut all = Project::default();
    all.open(&path("lamp.kicad_pro"), File::read(Kind::Project, settings.into()).unwrap());
    for (name, sheet) in sheets {
        all.open(&path(name), File::read(Kind::Sheet, sheet.text()).unwrap_or_else(|e| panic!("{name}: {e}")));
    }
    all
}
pub fn all_nets(project: &Project) -> Vec<Net> {
    nets(&path("lamp.kicad_pro"), project.files())
}
/// The pins of each net, such as `R1 U1.3`. The number 1 is left out.
pub fn pins(project: &Project) -> BTreeMap<String, String> {
    let said = |n: &Net| n.pins.iter().map(|(r, p)| if p == "1" { r.clone() } else { format!("{r}.{p}") }).collect::<Vec<_>>().join(" ");
    all_nets(project).iter().filter(|n| !n.pins.is_empty()).map(|n| (n.name.clone(), said(n))).collect()
}
/// The same of one sheet, in one line.
pub fn on_one(sheet: Draw) -> String {
    pins(&project("{}", &[("lamp.kicad_sch", sheet)])).into_iter().map(|(n, p)| format!("{n}: {p}")).collect::<Vec<_>>().join(", ")
}
