//! KiCad's files: reading, changing and writing them.
//!
//! A file is kept as the text that was read, cut into pieces: one for each footprint, track, symbol and so on. An edit
//! puts other pieces in the place of some, and everything else stays as it was, byte for byte, also what this library
//! doesn't know. What is new is written in the layout that KiCad gives it, so that a file edited here and saved by KiCad
//! differs only in what was edited.
//!
//! It knows no window and no Tauri, and it doesn't touch the disk: it gets text and gives text.

mod act;
mod arrange;
mod clip;
mod contents;
mod edit;
mod field;
mod file;
mod fills;
mod layout;
mod part;
mod place;
mod place_sheet;
mod project;
mod sexpr;
mod sheets;
mod table;
mod text;

pub use act::{Act, act};
pub use clip::{Target, copy, prepare};
pub use contents::{Footprint, Symbol, footprint, inherit, symbols};
pub use edit::{Fields, Set, fields_of, set_fields, set_file, set_reference};
pub use field::{add_field, fields, set_field};
pub use file::{File, Kind, LookOnly};
pub use fills::out_of_date;
pub use layout::{number, quote, tidy};
pub use part::{fits, footprint_to_place, symbol_in_sheet, symbol_to_place, whole_symbol};
pub use place::Step;
pub use project::{Change, Edit, Project, Refused, Work};
pub use sexpr::{Atom, Fault, List, Node, parse};
pub use table::{Row, add_row, beginning, nothing, remove_row, rows, wrong_name};
pub use text::Text;
