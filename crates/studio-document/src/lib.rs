//! A table file as a document of values: its layout, paths into it, cells and their text, and the field helpers the
//! legacy tables are read and written with.
//!
//! `studio-formats` gives every module here its old path (`studio_formats::tables::document`, …).

use studio_base::{binary, error, exact, fb, table_kind};

pub mod sdata {
    pub mod fields;
    pub mod item;
}

pub mod tables {
    pub mod cells;
    pub mod clipboard;
    pub mod document;
    pub mod issue;
    pub mod item_record;
    pub mod item_types;
    pub mod page_fit;
    pub mod path;
    pub mod text;

    pub use document::{LayoutStore, TableDocument};
    pub use issue::Issue;
    pub use path::{Path, Step};
}

pub mod world {
    pub mod codec;
}
