//! table documents as editable documents: decoding through the layout's binary schema, paths into the value tree,
//! text in cells, the client's rules for each table, edits with undo, and saving the same layout back.

pub use studio_document::tables::{
    LayoutStore, Path, Step, TableDocument, cells, clipboard, document, issue, item_record,
    item_types, page_fit, path, text,
};

pub mod characters;
pub mod effect_names;
pub mod ep8_checks;
pub mod ep8_sigils;
pub mod files;
pub mod icon_sheets;
pub mod icons;
pub mod labels;
pub mod legacy_layout;
pub mod legacy_lists;
pub mod links;
pub mod looks;
pub mod model_choices;
pub mod models;
pub mod mon_file;
pub mod raw_file;
pub mod relations;
pub mod rules;
pub mod server_map;
pub mod session;
pub mod text_sheet;
pub mod texts;

pub use labels::{Label, LabelSource, LabelState};
pub use rules::{FieldKind, Identity, RootRules, rules_for};
pub use session::{
    Base, CellKind, CellView, ColumnView, GridView, Issue, NextNumber, RowView, Session,
};
