//! KiCad's files: reading, changing and writing them.
//!
//! A file is kept as the text that was read, cut into pieces: one for each footprint, track, symbol and so on. An edit
//! puts other pieces in the place of some, and everything else stays as it was, byte for byte, also what this library
//! doesn't know. What is new is written in the layout that KiCad gives it, so that a file edited here and saved by KiCad
//! differs only in what was edited.
//!
//! It knows no window and no Tauri, and it doesn't touch the disk: it gets text and gives text.

mod edit;
mod field;
mod file;
mod layout;
mod project;
mod sexpr;
mod text;

pub use edit::{part_fields, set_file, set_part_field};
pub use field::{fields, set_field};
pub use file::{File, Kind, LookOnly};
pub use layout::{number, quote, tidy};
pub use project::{Change, Edit, Project, Refused, Work};
pub use sexpr::{Atom, Fault, List, Node, parse};
pub use text::Text;
