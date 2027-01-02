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
mod bus;
mod cells;
mod check;
mod clip;
mod compare;
mod contents;
mod edit;
mod field;
mod file;
mod fills;
mod footprint;
mod item;
mod json;
mod label;
mod layout;
mod nets;
mod new;
mod out;
mod package;
mod page;
mod part;
mod picture;
mod pins;
mod place;
mod place_sheet;
mod project;
mod sexpr;
mod sheets;
mod stack;
mod stock;
mod symbol;
mod table;
mod text;
mod tree;
mod units;
mod update;

pub use act::{Act, act};
pub use check::{faults, outline};
pub use clip::{Target, copy, prepare};
pub use contents::{Footprint, Symbol, footprint, inherit, symbols};
pub use edit::{Fields, Set, fields_of, set_fields, set_file, set_reference};
pub use field::{add_field, fields, set_field};
pub use file::{File, Kind, LookOnly};
pub use fills::out_of_date;
pub use footprint::{Mark, Model, PAD_SHAPES, PAD_TYPES, Pattern};
pub use label::{Label, Reach, label_of, new_label, set_label};
pub use layout::{number, quote, tidy};
pub use nets::{Bus, Group, Member, Named, Net, Renamed, Rule, Says, groups, members_of, nets, rename_net, set_groups, wired};
pub use new::{new_project, renamed};
pub use out::out_of_bus;
pub use package::{Measures, Repeat, package, proposed_name, repeated, with_courtyard};
pub use page::{Page, Paper, Said, page, set_pages};
pub use part::{fits, footprint_to_place, on_base, symbol_in_sheet, symbol_to_draw, symbol_to_place, whole_symbol};
pub use pins::{Row as PinRow, Table as PinTable, boxed, natural, pins_in, rows_in};
pub use place::Step;
pub use project::{Change, Edit, Project, Refused, Work};
pub use sexpr::{Atom, Fault, List, Node, parse};
pub use stock::{copy_of, count_of, footprint_file, library_of, put_footprint, put_symbol, redraw, remove_footprint, remove_symbol};
pub use symbol::{Complaint, DOES, Draft, Item, Other, SHAPES, Unit, complaints, wrong_part_name};
pub use table::{Row, add_row, beginning, nothing, remove_row, rows, wrong_name};
pub use text::Text;
pub use tree::{Sheet, add_sheet, drawing_sheet, file_for, move_sheet, remove_sheet, rename_sheet, set_drawing_sheet, tree};
pub use units::unit_to_place;
pub use update::{Compared, Differs, New, Overlay, Take, compare, loses, names_used, overlay, those_called, update};
