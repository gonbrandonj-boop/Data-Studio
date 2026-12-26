//! An editing session over one table document: grid views of any list or record in it, cell edits checked
//! against the value's type and the client's rules, row insertion, duplication and removal, batch edits, undo and
//! redo, validation, and saving the same layout back.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

mod batch;
mod block;
mod changes;
#[cfg(test)]
mod changes_tests;
mod clone_preview;
#[cfg(test)]
mod clone_preview_tests;
mod copy_over;
#[cfg(test)]
mod copy_over_tests;
mod create;
#[cfg(test)]
mod create_tests;
mod draft;
mod expr;
mod find;
mod group;
mod inside;
mod journal;
#[cfg(test)]
mod journal_tests;
mod lineage;
mod monsters;
mod name_text;
mod npc_change;
mod npc_numbers;
#[cfg(test)]
mod npc_numbers_tests;
#[cfg(test)]
mod npc_skill_tests;
mod npcs;
mod numbers;
#[cfg(test)]
mod numbers_tests;
mod quest_flow;
#[cfg(test)]
mod quest_flow_tests;
mod records;
mod repoint;
#[cfg(test)]
mod snapshot_tests;
pub use repoint::{BeforeStep, Repoint, Repointed, Rewritten};
mod records_json;
#[cfg(test)]
mod records_json_tests;
mod rows_edit;
mod scale;
#[cfg(test)]
mod scale_tests;
mod step_words;
mod template;
mod template_over;
#[cfg(test)]
mod template_over_tests;
#[cfg(test)]
mod template_tests;
mod texts;
mod transfer;
mod transfer_add;
#[cfg(test)]
mod transfer_add_tests;
mod view_cache;
#[cfg(test)]
mod view_cache_tests;
pub use super::issue::Issue;
pub use batch::{BatchChange, BatchPreview};
pub use block::{Block, Cleared, Span};
pub use changes::{Change, ChangeKind, Changes, Differences, MAX_PAGE, SAVED_NOWHERE, SavedRow};
pub use clone_preview::{ClonePreview, NewRowTrial, ValueChange};
pub use create::{NewRowFrom, NewRowPlan, Sample};
pub use draft::FieldEdit;
pub use group::{GroupTable, Marks, StepGroup};
pub use journal::{
    Brought, JOURNAL_VERSION, JournalHead, JournalPart, JournalRead, JournalSince, RECORD_AGAIN,
    RECORD_BACK, RECORD_BROKE, RECORD_OWN, RECORD_PART, RECORD_REPLACED, RECORD_SAVED,
    RECORD_SAVING, RECORD_STEP, RECORD_UNSAVED, RECORD_WHOLE, SNAPSHOT_START, SNAPSHOT_VERSION,
    SnapshotDiff, SnapshotHead, StepSink, journal_frame, journal_part, journal_part_record,
    journal_read, journal_record, journal_saving, journal_saving_sha, journal_since, journal_start,
    journal_whole, journal_whole_record, rows_by_place, snapshot_head, snapshot_start,
};
pub use name_text::NamePlan;
pub use npc_change::{NpcChange, NpcLine, NpcMoves, NpcStep};
pub use npc_numbers::{NpcFault, NpcWrong, npc_faults, npc_number};
pub use numbers::NextNumber;
pub(in crate::tables) use numbers::free;
use numbers::{Chosen, Numbers};
pub use quest_flow::{NpcRef, QuestLinks, QuestRef, QuestSide, Required, Unlock};
pub use records::RecordTarget;
pub use rows_edit::{RowsEdit, StepsNow};
pub use scale::{ColumnScale, Rounding, Scale, ScalePreview, Within};
pub use step_words::StepsHeld;

/// A place in a table in words, as the refusals of a write name one.
pub fn place_words(path: &[Step]) -> String {
    step_words::place(path)
}
pub use template::Template;
pub use transfer::{ImportColumn, ImportPlan, ImportProblem, ImportSkipped, TableFormat};
use view_cache::{ChangedKey, OrderKey, SearchKey, ViewCache, row_hash};

use super::cells::{parse_scalar, parse_scalars, show_scalar, show_scalars};
use super::document::{LayoutStore, TableDocument};
use super::icons::{self, IconCell, IconRule};
use super::item_record;
use super::labels::{self, CellLabel, LabelSource, LabelState};
use super::legacy_layout::LAYOUT;
use super::looks;
use super::path::{
    At, AtMut, Inline, Path, Step, inline_of, resolve, resolve_container, resolve_mut,
};
use super::rules::{FieldKind, FieldRule, Identity, RootRules, rules_for};
use super::server_map;
use super::text::{CodePage, parse_codepage, parse_utf8, show_codepage, show_utf8};
use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Field, Object, Scalar, Schema, Table, Value, Vector};
use crate::sdata::fields::tables_of;
use crate::sdata::file::SDataFormat;
use crate::server_link::source_key;
use crate::server_tables::{is_percent, is_plain};

/// What a cell holds, for the UI's editors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CellKind {
    Integer,
    Float,
    Bool,
    Utf8,
    CodePage,
    /// A scalar vector edited inline as space-separated values.
    Numbers,
    /// Opens a nested list.
    List,
    /// Opens a nested table.
    Record,
    /// Opens an inline struct.
    Struct,
    /// A value without an editor (absent offset field without a rule, deprecated field).
    Fixed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellView {
    pub text: String,
    pub kind: CellKind,
    pub absent: bool,
    pub editable: bool,
    /// The name of what the cell's id refers to, shown beside `text` (which it never changes); set only when the view
    /// was asked for labels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_state: Option<LabelState>,
    /// The label's tooltip: an id list's ids and names, the server's name, or the key no row has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_detail: Option<String>,
    /// The server's value, when the server has another one ([`crate::server_link`]); set by the app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// `server` is the cell's whole value, so it can be typed into it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub server_whole: bool,
    /// An old client's value beside its old server's database: the same there, or not (`server` is then the database's
    /// value); set by the app, for the values it compared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agrees: Option<bool>,
}

impl CellView {
    fn new(text: String, kind: CellKind, absent: bool, editable: bool) -> Self {
        Self {
            text,
            kind,
            absent,
            editable,
            label: None,
            label_state: None,
            label_detail: None,
            server: None,
            server_whole: false,
            agrees: None,
        }
    }

    fn set_label(&mut self, label: CellLabel) {
        self.label = Some(label.text);
        self.label_state = Some(label.state);
        self.label_detail = label.detail;
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnView {
    /// Field name, or `value` for single-value lists and records.
    pub key: String,
    /// The step from a row to this column's value (`None` when the row itself is the value).
    pub step: Option<Step>,
    pub ty: String,
    pub kind: CellKind,
    pub editable: bool,
    pub note: String,
    /// Required element count, for fixed-length vectors.
    pub fixed_len: Option<usize>,
    /// The column whose value holds this one ([`item_record::STATS`], [`item_record::KEY_PARTS`]); `#` for the row's
    /// place ([`place_of`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_of: Option<&'static str>,
    /// What an integer column's id names, when the picker can find it by name and write it back ([`Session::set_ref`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refers: Option<labels::Target>,
    /// The server's columns with the same value ([`crate::server_link`]); set by the app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowView {
    /// Index into the list (or position in the record's field list).
    pub index: usize,
    pub step: Step,
    pub label: String,
    /// The row's own name ([`RowRule::label`](super::rules::RowRule::label)), in a root list whose rows have one; set
    /// only when the view was asked for labels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// True when `name` is a lost one ([`labels::is_placeholder`]), for the UI to dim it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub name_placeholder: bool,
    pub cells: Vec<CellView>,
    /// The row's icon, in a list whose rows have one ([`icons::icon_rule`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconCell>,
    /// What a model row's files are, `Original` or `GLB` ([`super::looks::row_form`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<&'static str>,
}

/// A place in a filter that is not understood: `from..to` of the filter's text, counted as JavaScript counts a
/// string (UTF-16 units), and why. Only of a part written with `&&` or brackets (`session/expr.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilterProblem {
    pub from: usize,
    pub to: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GridView {
    pub path: Path,
    /// `tables`, `structs`, `scalars`, `strings`, `record`, `struct` or `array`.
    pub kind: &'static str,
    /// The element or record type name.
    pub type_name: String,
    pub columns: Vec<ColumnView>,
    /// Rows in the whole list.
    pub count: usize,
    /// Rows after filtering.
    pub matched: usize,
    /// The filter's plain words, lower-cased and unquoted, for the UI to highlight.
    pub search: Vec<String>,
    /// Where the filter is not understood as it seems meant ([`FilterProblem`]); the rows are those it finds as read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub filter_problems: Vec<FilterProblem>,
    pub rows: Vec<RowView>,
    /// The table's change count ([`Session::revision`]) and its rows' ([`Session::shape`]) the view was read at: an edit
    /// of a row by its place says which rows it was made on.
    pub table_revision: u64,
    pub shape: u64,
    pub growable: bool,
    pub identity: Option<Identity>,
    /// Whether a new row gets a number, code or place to show ([`Session::next_number`]).
    pub numbered: bool,
    /// The fields that identify a row (`Session::protected_fields`): a record paste never writes them and an erase
    /// keeps them.
    pub protected_fields: Vec<&'static str>,
    /// The rows are an Episode 8 client's monsters with every column of their own file ([`Schema::columns`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own_columns: bool,
    /// Those of them that hold one number between them (an NPC's Key, Type and Type ID): each may be changed, by a paste,
    /// a fill or Batch edit too, and the others follow.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub one_number: &'static [&'static str],
    /// The field that holds the rows' icon (`icon` for items and skill levels), for the icon picker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_field: Option<String>,
    /// The revision of the map of the world these rows were read on, read with them (a map tab of the world only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    /// How many times that map was read again with changes made elsewhere, read with them: rows read after more
    /// may be others at the same places.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pushes: Option<u64>,
    /// The names beside its ids are not read yet, or not since their table changed ([`LabelSource::late`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub names_late: bool,
    /// Why a table of those names could not be read ([`LabelSource::failed`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names_failed: Option<String>,
    /// The names its filter's words found the rows by ([`LabelSource::cache_key`]); none without such a word: conditions
    /// and sorts read the ids.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<String>,
}

#[derive(Debug, Clone)]
enum Element {
    Table(Table),
    Bytes(Vec<u8>),
    Str(Vec<u8>),
}

#[derive(Debug, Clone)]
enum Edit {
    Slot {
        path: Path,
        old: Option<Value>,
        new: Option<Value>,
    },
    Bytes {
        path: Path,
        old: Vec<u8>,
        new: Vec<u8>,
    },
    Str {
        path: Path,
        old: Vec<u8>,
        new: Vec<u8>,
    },
    Insert {
        path: Path,
        index: usize,
        element: Element,
    },
    Remove {
        path: Path,
        index: usize,
        element: Element,
    },
    Group(Vec<Edit>),
    /// The source of the copied row at `path` ([`Table::copied_from`]).
    Source {
        path: Path,
        old: Option<Box<str>>,
        new: Option<Box<str>>,
    },
    /// The file the table's save starts from ([`Session::base`]).
    Base {
        old: Option<Base>,
        new: Option<Base>,
    },
    /// The action over several tables or files this step is a part of ([`Session::tie`]); changes nothing.
    Tag(StepGroup),
}

impl Edit {
    /// Whether the edit may put another row, or another element of a list, at a place: a row or element added or
    /// removed, and a list of rows or a record set whole. A value set in its place moves nothing; a list of numbers or
    /// of texts typed as one cell is such a value.
    fn moves_rows(&self) -> bool {
        let rows = |v: &Option<Value>| {
            matches!(
                v,
                Some(Value::Table(_) | Value::Vector(Vector::Tables(_) | Vector::Structs { .. }))
            )
        };
        match self {
            Edit::Insert { .. } | Edit::Remove { .. } => true,
            Edit::Slot { old, new, .. } => rows(old) || rows(new),
            Edit::Group(edits) => edits.iter().any(Edit::moves_rows),
            Edit::Bytes { .. }
            | Edit::Str { .. }
            | Edit::Source { .. }
            | Edit::Base { .. }
            | Edit::Tag(_) => false,
        }
    }

    /// Whether applying the edit leaves every value as it is.
    fn changes_nothing(&self) -> bool {
        match self {
            Edit::Slot { old, new, .. } => old == new,
            Edit::Bytes { old, new, .. } | Edit::Str { old, new, .. } => old == new,
            Edit::Group(edits) => edits.iter().all(Edit::changes_nothing),
            Edit::Source { old, new, .. } => old == new,
            Edit::Insert { .. } | Edit::Remove { .. } | Edit::Base { .. } => false,
            Edit::Tag(_) => true,
        }
    }

    fn inverse(&self) -> Edit {
        match self {
            Edit::Tag(_) => self.clone(),
            Edit::Slot { path, old, new } => Edit::Slot {
                path: path.clone(),
                old: new.clone(),
                new: old.clone(),
            },
            Edit::Bytes { path, old, new } => Edit::Bytes {
                path: path.clone(),
                old: new.clone(),
                new: old.clone(),
            },
            Edit::Str { path, old, new } => Edit::Str {
                path: path.clone(),
                old: new.clone(),
                new: old.clone(),
            },
            Edit::Insert {
                path,
                index,
                element,
            } => Edit::Remove {
                path: path.clone(),
                index: *index,
                element: element.clone(),
            },
            Edit::Remove {
                path,
                index,
                element,
            } => Edit::Insert {
                path: path.clone(),
                index: *index,
                element: element.clone(),
            },
            Edit::Group(edits) => Edit::Group(edits.iter().rev().map(Edit::inverse).collect()),
            Edit::Source { path, old, new } => Edit::Source {
                path: path.clone(),
                old: new.clone(),
                new: old.clone(),
            },
            Edit::Base { old, new } => Edit::Base {
                old: new.clone(),
                new: old.clone(),
            },
        }
    }
}

/// The editing session.
#[derive(Debug)]
pub struct Session {
    pub doc: TableDocument,
    pub rules: Option<&'static RootRules>,
    pub code_page: CodePage,
    /// The pack entry name the document was opened from, when known: some roots check
    /// differently by name (a world map's scene, [`crate::world::scene::scene_of_entry`]).
    pub entry_name: Option<String>,
    /// The keys of the items the server has ([`crate::server_link`]): no edit takes one away, because players may hold
    /// the item.
    pub kept_keys: HashSet<u64>,
    /// What the last paste of new rows has to say about the numbers they got.
    pub note: Option<String>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    /// How many of the oldest undo steps fell off the list once it was full ([`MAX_UNDO`]).
    fallen: u64,
    /// What was saved last (or opened).
    saved: Saved,
    /// Counts the changes made to the document ([`Session::revision`]).
    revision: u64,
    /// The revision of the last change that may have moved rows ([`Session::shape`]).
    shape: u64,
    /// The NPCs that got another number by the edit that made the revision ([`Session::npc_moved`]).
    moved: (u64, Vec<(u64, u64)>),
    /// The filtered, sorted row orders of the last views that needed one, and the rows' search texts.
    views: ViewCache,
    /// How many times an order was built (not found in `views`).
    order_builds: AtomicU64,
    /// The file the table's save starts from once a change of format read it again ([`Session::reread`]); `None`: the
    /// one it was opened from.
    base: Option<Base>,
    /// Where every step goes as it is made ([`Session::keep_steps`]); `None`: nowhere.
    journal: Option<Box<dyn StepSink>>,
}

/// Where the state last saved is, seen from the undo steps: what is unsaved, and the list of changes (changes.rs).
#[derive(Debug, Clone, Default)]
struct Saved {
    /// The undo depth the saved state is at, or that `since` leads to.
    at: usize,
    /// The edits from the saved state to depth `at`, once that state fell off the undo steps: more than [`MAX_UNDO`]
    /// steps since, or a new edit in place of the redo steps that led back to it.
    /// shortcut: not capped, keep the saved document in their place when one save's worth of edits outgrows it.
    since: Vec<Edit>,
    /// That state is saved nowhere any more ([`Session::mark_unsaved`]).
    gone: bool,
}

/// [`Session::saved_mark`].
#[derive(Debug, Clone)]
pub struct SavedMark {
    saved: Saved,
    undo: usize,
}

/// A file a table's save starts from after a change of its format, and that file's format; `None`
/// for an old client's character file (`.MON`, `.ITM`), whose signature says its format.
#[derive(Debug, Clone)]
pub struct Base {
    pub file: Arc<[u8]>,
    pub format: Option<SDataFormat>,
}

const MAX_UNDO: usize = 500;
/// The item columns that repeat the type and the id in its key.
const KEY_COPIES: [&str; 2] = ["record08", "record09"];

fn refuse(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(message.into())
}

/// A field's type in schema syntax.
fn type_name(schema: &Schema, field: &Field) -> String {
    let obj_name = |i: i32| {
        usize::try_from(i)
            .ok()
            .and_then(|i| schema.objects.get(i))
            .map_or("?".to_owned(), |o| o.short_name().to_owned())
    };
    match field.ty.base {
        BaseType::Vector => match field.ty.element {
            BaseType::Obj => format!("[{}]", obj_name(field.ty.index)),
            e => format!("[{}]", e.fbs_name()),
        },
        BaseType::Array => format!(
            "[{}:{}]",
            if field.ty.element == BaseType::Obj {
                obj_name(field.ty.index)
            } else {
                field.ty.element.fbs_name().to_owned()
            },
            field.ty.fixed_length
        ),
        BaseType::Obj => obj_name(field.ty.index),
        b => b.fbs_name().to_owned(),
    }
}

/// The number as it is shown and typed: the float whose bits a [`FieldKind::FloatBits`] field holds.
fn as_shown(rule: Option<FieldKind>, stored: Scalar) -> Scalar {
    match rule {
        Some(FieldKind::FloatBits(_)) => Scalar::new(BaseType::Float, stored.bits),
        _ => stored,
    }
}

/// The bits `text` writes in the [`FieldKind::FloatBits`] field `name`.
fn float_bits(name: &str, text: &str, max: usize) -> Result<u64> {
    let fits = |v: &f32| (0.0..=max as f32).contains(v);
    if let Some(v) = text.trim().parse::<f32>().ok().filter(fits) {
        return Ok(v.to_bits().into());
    }
    // Files exported before the float was shown hold the whole number.
    let was = text.trim().parse().map(f32::from_bits).ok().filter(fits);
    let hint = was.map_or_else(String::new, |v| {
        format!(" ({} is how {v} was written before: use {v})", text.trim())
    });
    Err(refuse(format!("{name} is a number from 0 to {max}{hint}")))
}

fn scalar_kind(base: BaseType) -> CellKind {
    match base {
        BaseType::Bool => CellKind::Bool,
        BaseType::Float | BaseType::Double => CellKind::Float,
        _ => CellKind::Integer,
    }
}

/// Builds the view of one row by its index.
type RowFn<'a> = Box<dyn Fn(usize) -> RowView + Sync + 'a>;

/// Fills the labels of a row's view, by the row's index.
type LabelFn<'a> = Box<dyn Fn(usize, &mut RowView) + Sync + 'a>;

#[cfg(test)]
thread_local! {
    /// Rows labelled on this thread: the view tests check that only a bare filter word labels every row.
    static ROWS_LABELLED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Table cells shown on this thread: the view tests check that an order reads only the columns it compares.
    static CELLS_SHOWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Inline vectors up to this many elements are edited in the cell; longer ones open as a list.
const INLINE_VECTOR: usize = 32;

impl Session {
    /// Applies a TSV written by [`Session::export_tsv`] (or edited from it) to the list at `list`, as one undo step:
    /// [`Session::import_apply`] with a header row. Returns the number of cells changed. Nothing changes if any line
    /// is refused.
    #[cfg(test)]
    pub fn import_tsv(&mut self, list: &[Step], text: &str) -> Result<usize> {
        self.import_apply(list, text, TableFormat::Tsv, Some(true), None)
    }

    /// The list at `list` as tab-separated text: a header of `#` and the column keys, then one line per row (rows
    /// matching `filter`, in `sort` order). Tabs, line breaks and backslashes inside cells are written as `\t`, `\n`,
    /// `\r` and `\\`. Nested lists and records are written as their summary (`[3]`, `{…}`) and are skipped on import.
    /// With `labels` the rows are filtered as [`Session::view`] filters them with the same source (a bare word may
    /// match a label), so the export holds the rows the grid shows; cells are still written as their text.
    #[cfg(test)]
    pub fn export_tsv(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
    ) -> Result<String> {
        Ok(self
            .export_rows(list, filter, sort, labels, &[], None, TableFormat::Tsv)?
            .0)
    }

    /// How many filtered, sorted orders views have built; a view that finds its order cached does not add one.
    #[cfg(test)]
    pub fn order_builds(&self) -> u64 {
        self.order_builds.load(Ordering::Relaxed)
    }

    /// A new, empty table of an editable schema id in layout `layout_id`: every list the client requires is present
    /// (empty, or at its required length), text present and empty.
    #[cfg(test)]
    pub fn new_empty(
        schema_id: [u8; 4],
        layout_id: u32,
        layouts: &LayoutStore,
        code_page: CodePage,
    ) -> Result<Self> {
        rules_for(&schema_id).ok_or_else(|| {
            refuse(format!(
                "no editing rules for {}",
                crate::table_kind::fourcc_text(&schema_id)
            ))
        })?;
        let schema = layouts.get(layout_id)?;
        let root_name = crate::table_kind::root_object_name(&schema_id)
            .ok_or_else(|| refuse("unknown schema id"))?;
        let root_object = schema
            .object_index(root_name)
            .ok_or_else(|| refuse(format!("layout has no {root_name}")))?;
        // Build the root with a temporary session over a placeholder document.
        let placeholder = Table::new(root_object, schema.object(root_object)?.fields.len());
        let doc = TableDocument::from_root(schema_id, layout_id, layouts, placeholder)?;
        let mut session = Self::of(doc, code_page);
        session.doc.root = session.empty_table(root_object)?;
        Ok(session)
    }

    pub fn open(bytes: &[u8], layouts: &LayoutStore, code_page: CodePage) -> Result<Self> {
        Ok(Self::of(TableDocument::decode(bytes, layouts)?, code_page))
    }

    pub fn of(doc: TableDocument, code_page: CodePage) -> Self {
        let rules = rules_for(&doc.schema_id);
        Self {
            doc,
            rules,
            code_page,
            entry_name: None,
            kept_keys: HashSet::new(),
            note: None,
            undo: Vec::new(),
            redo: Vec::new(),
            fallen: 0,
            saved: Saved::default(),
            revision: 0,
            shape: 0,
            moved: (0, Vec::new()),
            views: ViewCache::default(),
            order_builds: AtomicU64::new(0),
            base: None,
            journal: None,
        }
    }

    /// A session of a copy of this table, read as this one is and with no step, journal or kept view: for trying an
    /// edit to see what the table would be, with this one left untouched.
    pub fn scratch(&self) -> Self {
        Self {
            entry_name: self.entry_name.clone(),
            kept_keys: self.kept_keys.clone(),
            revision: self.revision,
            shape: self.shape,
            base: self.base.clone(),
            ..Self::of(self.doc.clone(), self.code_page)
        }
    }

    /// The columns of the list at `list` that say which record a row is, or are written with those that do: an
    /// edit of any other column leaves every row the record it was.
    /// Whether `list` is the list of NPCs, whose numbers have their own question before they change
    /// ([`Session::npc_gap`], [`Session::npc_moves`]).
    pub fn numbers_npcs(&self, list: &[Step]) -> bool {
        self.npc_list(list)
    }

    pub fn identity_columns(&self, list: &[Step]) -> Vec<&'static str> {
        self.protected_fields(list)
    }

    pub fn editable(&self) -> bool {
        self.rules.is_some()
    }

    pub fn dirty(&self) -> bool {
        self.lost() || self.saved.at != self.undo.len()
    }

    /// Whether what is saved may have the newest undo step in it: it was saved at this depth or a deeper one, or
    /// where it was saved is no longer known. Errs towards yes.
    pub fn saved_may_hold_last_step(&self) -> bool {
        self.lost() || self.saved.at >= self.undo.len()
    }

    /// No number of Undo and Redo steps leads to what is saved.
    fn lost(&self) -> bool {
        self.saved.gone || !self.saved.since.is_empty()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// A counter of the document's changes: every set, batch, row insertion or removal, import, undo and redo that
    /// changes it adds one, so anything built from the document can tell it is out of date.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The revision of the last change that may have put another row, or another element of a list, at a place: a row
    /// added, removed, a list or a record taken whole, an Undo or Redo of one, a change that failed part way. While it
    /// stays the same a place in a list names the same row, whatever values changed: an edit of a row by its place is
    /// checked against it ([`Session::holds`] is the check of the value itself).
    pub fn shape(&self) -> u64 {
        self.shape
    }

    /// Counts a change of the document. `moved`: it may have put another row at a row's place.
    pub(super) fn count(&mut self, moved: bool) {
        self.revision += 1;
        if moved {
            self.shape = self.revision;
        }
    }

    /// Whether the value at `path` is still the one that showed `text`: typing `text` there would change nothing. False
    /// too for a place that is gone, and for a text the value does not take (it never showed that).
    pub fn holds(&self, path: &[Step], text: &str) -> bool {
        self.edit_alone(path, text)
            .is_ok_and(|edit| edit.changes_nothing())
    }

    pub fn mark_saved(&mut self) {
        self.saved = Saved {
            at: self.undo.len(),
            ..Saved::default()
        };
        self.tell(RECORD_SAVED, None);
    }

    /// Undo steps since the last save; at least 1 when the saved state can no longer be reached.
    pub fn unsaved(&self) -> usize {
        if self.lost() {
            self.undo.len().max(1)
        } else {
            self.undo.len().abs_diff(self.saved.at)
        }
    }

    /// Marks saved only when `revision` is still the current one (the bytes a save encoded); false leaves it dirty.
    pub fn mark_saved_at(&mut self, revision: u64) -> bool {
        if self.revision != revision {
            return false;
        }
        self.mark_saved();
        true
    }

    /// The document as it is now, to be saved apart from the open session (no lock held while it encodes): its rules,
    /// code page, base and revision, without its undo steps. [`Session::mark_saved_at`] its revision afterwards.
    pub fn for_save(&self) -> Session {
        Session {
            rules: self.rules,
            entry_name: self.entry_name.clone(),
            kept_keys: self.kept_keys.clone(),
            revision: self.revision,
            shape: self.shape,
            base: self.base.clone(),
            ..Session::of(self.doc.clone(), self.code_page)
        }
    }

    /// Takes `doc`, kept by another owner (the shared world), as a change with no undo step: nothing is unsaved and
    /// there is nothing to undo.
    pub fn replace(&mut self, doc: TableDocument) {
        self.doc = doc;
        self.base = None;
        self.undo.clear();
        self.redo.clear();
        self.saved = Saved::default();
        self.count(true);
        self.tell(RECORD_REPLACED, None);
    }

    /// What counts as saved now, for [`Session::saved_again`] once a save that marked the document saved is taken back.
    pub fn saved_mark(&self) -> SavedMark {
        SavedMark {
            saved: self.saved.clone(),
            undo: self.undo.len(),
        }
    }

    /// Counts what `mark` says as saved again, so its changes are listed as they were; the caller knows that nothing
    /// was edited since but what was undone. Where the undo steps are not as many as then, the saved state cannot be
    /// found from them: the document only counts as unsaved.
    pub fn saved_again(&mut self, mark: SavedMark) {
        if self.undo.len() == mark.undo {
            self.saved = mark.saved;
        } else {
            self.mark_unsaved();
        }
    }

    /// What the table was last saved as, for what is kept between views of the rows changed since: a save changes it
    /// and not the revision.
    fn saved_key(&self) -> (usize, usize, bool) {
        (self.saved.at, self.saved.since.len(), self.saved.gone)
    }

    /// Marks the document as differing from anything saved (its staged copy was unstaged or replaced).
    pub fn mark_unsaved(&mut self) {
        self.saved.gone = true;
        self.tell(RECORD_UNSAVED, None);
    }

    fn schema(&self) -> &Schema {
        &self.doc.schema
    }

    fn field_kind(&self, object: &Object, field: &Field) -> Option<FieldKind> {
        self.field_rule(object, &field.name).map(|r| r.kind)
    }

    /// The rule of a field. A column the file itself has is an ordinary number, whatever the older files' is.
    fn field_rule(&self, object: &Object, name: &str) -> Option<&'static FieldRule> {
        let rule = self.rules?.field(object.short_name(), name)?;
        let own = object.short_name() == "Monster";
        (!own || self.schema().columns.iter().all(|c| c != name)).then_some(rule)
    }

    fn field_note(&self, object: &Object, field: &Field) -> String {
        self.field_rule(object, &field.name)
            .map_or_else(String::new, |r| r.note.to_owned())
    }

    // ---- views ------------------------------------------------------------------------------------------------

    /// The main list's path (the root's first row list whose rows are not locked), or the root itself.
    pub fn main_path(&self) -> Path {
        match self
            .rules
            .and_then(|r| r.rows.iter().find(|row| row.identity != Identity::Locked))
        {
            Some(rows) => vec![Step::Field(rows.field.to_owned())],
            None => Vec::new(),
        }
    }

    /// The root lists the window has a tab for: those with a row rule that the layout has a field for (a game's own
    /// layout may keep a file another way, as GuildHouse.SData's bytes), without a server map's empty `objects`.
    pub fn lists(&self) -> impl Iterator<Item = &'static super::rules::RowRule> {
        let root = self.schema().object(self.doc.root.object).ok();
        let rows = self.rules.into_iter().flat_map(|r| r.rows);
        rows.filter(move |r| {
            root.is_some_and(|o| o.field_index(r.field).is_some())
                && (r.field != server_map::OBJECTS_LIST
                    || tables_of(self.schema(), &self.doc.root, r.field)
                        .is_ok_and(|t| !t.is_empty()))
        })
    }

    /// The row rule of the root-level list at `path`, if it is one.
    fn row_rule(&self, path: &[Step]) -> Option<&'static super::rules::RowRule> {
        let rules = self.rules?;
        match path {
            [Step::Field(name)] => rules.rows.iter().find(|r| r.field == name),
            _ => None,
        }
    }

    /// The cell for table field `fi` of `table`.
    fn table_cell(&self, table: &Table, fi: usize) -> CellView {
        #[cfg(test)]
        CELLS_SHOWN.with(|n| n.set(n.get() + 1));
        let schema = self.schema();
        let Ok(object) = schema.object(table.object) else {
            return CellView::new(String::new(), CellKind::Fixed, true, false);
        };
        let field = &object.fields[fi];
        let editable_root = self.editable() && !field.deprecated;
        let kind_rule = self.field_kind(object, field);
        let (kind, editable) = self.column_kind(object, field);
        let value = &table.fields[fi];
        let text = match value {
            None => {
                if field.ty.base.is_scalar() {
                    let default = Scalar::new(field.ty.base, default_bits(field));
                    show_scalar(as_shown(kind_rule, default))
                } else {
                    String::new()
                }
            }
            Some(Value::Scalar(s)) => show_scalar(as_shown(kind_rule, *s)),
            Some(Value::String(bytes)) => show_utf8(bytes),
            Some(Value::Struct(bytes)) => self.struct_summary(field, bytes),
            Some(Value::Table(_)) => "{…}".to_owned(),
            Some(Value::Vector(v)) => match (v, kind) {
                (Vector::Scalars { base, bytes }, CellKind::Numbers) => show_scalars(*base, bytes),
                (Vector::Scalars { bytes, .. }, CellKind::CodePage) => {
                    show_codepage(bytes, self.code_page)
                }
                _ => format!("[{}]", v.len(self.struct_size(field))),
            },
        };
        let absent = value.is_none();
        // An absent offset field can be created only for text and variable lists.
        let editable = editable_root
            && editable
            && (!absent
                || field.ty.base.is_scalar()
                || matches!(
                    kind_rule,
                    Some(FieldKind::Utf8Text | FieldKind::CodePageText)
                ));
        CellView::new(text, kind, absent, editable)
    }

    /// The cell of `table`, row `row` of its list.
    fn shown_cell(&self, row: usize, table: &Table, at: Shown) -> CellView {
        let stat = match at {
            Shown::Field(fi) => return self.table_cell(table, fi),
            Shown::Place(_) => {
                #[cfg(test)]
                CELLS_SHOWN.with(|n| n.set(n.get() + 1));
                return CellView::new(row.to_string(), CellKind::Integer, false, false);
            }
            Shown::KeyPart(part) => {
                #[cfg(test)]
                CELLS_SHOWN.with(|n| n.set(n.get() + 1));
                let text = (part.of)(self.item_key(table)).to_string();
                return CellView::new(text, CellKind::Integer, false, self.editable());
            }
            Shown::Stat(stat) => stat,
            Shown::Inside(inside) => {
                #[cfg(test)]
                CELLS_SHOWN.with(|n| n.set(n.get() + 1));
                return self.inside_cell(table, inside);
            }
        };
        #[cfg(test)]
        CELLS_SHOWN.with(|n| n.set(n.get() + 1));
        let text = number_at(self.schema(), table, &[Step::Field(stat.name.to_owned())]);
        let absent = text.is_none();
        let editable = self.editable() && !absent;
        CellView::new(
            text.unwrap_or_default(),
            scalar_kind(stat.base),
            absent,
            editable,
        )
    }

    fn item_key(&self, item: &Table) -> u64 {
        let key = number_at(
            self.schema(),
            item,
            &[Step::Field(item_record::KEY.to_owned())],
        );
        key.and_then(|k| k.parse().ok()).unwrap_or(0)
    }

    fn struct_size(&self, field: &Field) -> usize {
        usize::try_from(field.ty.index)
            .ok()
            .and_then(|i| self.schema().objects.get(i))
            .map_or(1, |o| o.bytesize.max(1))
    }

    fn struct_summary(&self, field: &Field, bytes: &[u8]) -> String {
        let Ok(index) = usize::try_from(field.ty.index) else {
            return String::new();
        };
        self.struct_text(index, bytes)
    }

    fn struct_text(&self, object: usize, bytes: &[u8]) -> String {
        let schema = self.schema();
        let Ok(obj) = schema.object(object) else {
            return String::new();
        };
        let mut parts = Vec::new();
        let mut order = obj.declared.clone();
        order.sort_by_key(|&i| obj.fields[i].offset);
        for i in order {
            let f = &obj.fields[i];
            let start = usize::from(f.offset);
            let Ok(inline) = inline_of(schema, f) else {
                continue;
            };
            let Ok(size) = inline.size(schema) else {
                continue;
            };
            let Some(slice) = bytes.get(start..start + size) else {
                continue;
            };
            parts.push(match inline {
                Inline::Scalar(b) => show_scalar(Scalar::from_le(b, slice)),
                Inline::Struct(o) => format!("({})", self.struct_text(o, slice)),
                Inline::Array {
                    element,
                    object: None,
                    ..
                } => format!("[{}]", show_scalars(element, slice)),
                Inline::Array { len, .. } => format!("[{len}]"),
            });
        }
        parts.join(", ")
    }

    /// The editor kind of a table field and whether the session lets it be edited.
    fn column_kind(&self, object: &Object, field: &Field) -> (CellKind, bool) {
        let rule = self.field_kind(object, field);
        let editable = self.editable() && !field.deprecated && rule != Some(FieldKind::Locked);
        match field.ty.base {
            _ if matches!(rule, Some(FieldKind::FloatBits(_))) => (CellKind::Float, editable),
            b if b.is_scalar() => (scalar_kind(b), editable),
            BaseType::String => (CellKind::Utf8, editable),
            BaseType::Obj => {
                let is_struct = usize::try_from(field.ty.index)
                    .ok()
                    .and_then(|i| self.schema().objects.get(i))
                    .is_some_and(|o| o.is_struct);
                (
                    if is_struct {
                        CellKind::Struct
                    } else {
                        CellKind::Record
                    },
                    editable,
                )
            }
            BaseType::Vector => match (field.ty.element, rule) {
                (BaseType::UByte, Some(FieldKind::CodePageText)) => (CellKind::CodePage, editable),
                (e, Some(FieldKind::Fixed(n))) if e.is_scalar() && n <= INLINE_VECTOR => {
                    (CellKind::Numbers, editable)
                }
                (e, Some(FieldKind::Variable)) if e.is_scalar() => (CellKind::Numbers, editable),
                _ => (CellKind::List, editable),
            },
            _ => (CellKind::Fixed, false),
        }
    }

    /// A page of the list or record at `path`, filtered and sorted. With `labels`, reference cells get the names of
    /// what their ids refer to and rows of a root list their own names, before filtering: a bare filter word also
    /// matches a row's name and the names in its cells, while `column op value` conditions compare the text only.
    pub fn view(
        &self,
        path: &[Step],
        offset: usize,
        limit: usize,
        filter: &str,
        sort: Option<(&str, bool)>,
        labels: Option<&dyn LabelSource>,
    ) -> Result<GridView> {
        self.view_sorted(path, offset, limit, filter, sort.as_slice(), labels)
    }

    /// [`Session::view`] with several sort keys: applied in order (`true` = descending), ties fall to the next key,
    /// then to row order; `#` sorts by row index, a condition of the filter grammar (`family@0..2`) puts the rows it
    /// holds for first, and an unknown key is ignored.
    pub fn view_sorted(
        &self,
        path: &[Step],
        offset: usize,
        limit: usize,
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
    ) -> Result<GridView> {
        Ok(self.view_page(path, offset, limit, filter, sort, labels)?.0)
    }

    /// [`Session::view_sorted`], also returning the order it used (document rows in view order).
    fn view_page(
        &self,
        path: &[Step],
        offset: usize,
        limit: usize,
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
    ) -> Result<(GridView, Arc<Vec<usize>>)> {
        let schema = self.schema();
        let icon_rule = self.rules.and_then(|r| icons::icon_rule(r.schema_id, path));
        let at = resolve_container(schema, &self.doc.root, path)?;
        let (kind, type_name, columns, count, rows_of): (
            &'static str,
            String,
            Vec<ColumnView>,
            usize,
            RowFn<'_>,
        ) = match at {
            At::Vector(Vector::Tables(items)) => {
                let object_index = self.list_object(path)?;
                let object = schema.object(object_index)?;
                let columns = self.table_columns(object, &self.protected_fields(path));
                let items_ref = items;
                (
                    "tables",
                    object.short_name().to_owned(),
                    columns.clone(),
                    items.len(),
                    Box::new(move |i| {
                        let t = &items_ref[i];
                        let cells = shown_fields(self.schema(), object)
                            .map(|at| self.shown_cell(i, t, at))
                            .collect();
                        RowView {
                            index: i,
                            step: Step::Index(i),
                            label: i.to_string(),
                            name: None,
                            name_placeholder: false,
                            cells,
                            icon: None,
                            form: None,
                        }
                    }),
                )
            }
            At::Vector(Vector::Structs { object: o, bytes }) => {
                let obj = schema.object(*o)?;
                let size = obj.bytesize.max(1);
                let columns = self.struct_columns(*o, &self.protected_fields(path));
                let o = *o;
                (
                    "structs",
                    obj.short_name().to_owned(),
                    columns,
                    bytes.len() / size,
                    Box::new(move |i| RowView {
                        index: i,
                        step: Step::Index(i),
                        label: i.to_string(),
                        name: None,
                        name_placeholder: false,
                        icon: None,
                        form: None,
                        cells: self.struct_cells(o, &bytes[i * size..(i + 1) * size]),
                    }),
                )
            }
            At::Vector(Vector::Scalars { base, bytes }) => {
                let base = *base;
                let size = base.size();
                (
                    "scalars",
                    base.fbs_name().to_owned(),
                    vec![self.value_column(base.fbs_name(), scalar_kind(base))],
                    bytes.len() / size,
                    Box::new(move |i| RowView {
                        index: i,
                        step: Step::Index(i),
                        label: i.to_string(),
                        name: None,
                        name_placeholder: false,
                        icon: None,
                        form: None,
                        cells: vec![CellView::new(
                            show_scalar(Scalar::from_le(base, &bytes[i * size..(i + 1) * size])),
                            scalar_kind(base),
                            false,
                            self.editable(),
                        )],
                    }),
                )
            }
            At::Vector(Vector::Strings { items, .. }) => (
                "strings",
                "string".to_owned(),
                vec![self.value_column("string", CellKind::Utf8)],
                items.len(),
                Box::new(move |i| RowView {
                    index: i,
                    step: Step::Index(i),
                    label: i.to_string(),
                    name: None,
                    name_placeholder: false,
                    icon: None,
                    form: None,
                    cells: vec![CellView::new(
                        show_utf8(&items[i]),
                        CellKind::Utf8,
                        false,
                        self.editable(),
                    )],
                }),
            ),
            At::Table(t) => {
                let object = schema.object(t.object)?;
                let fields: Vec<usize> = object
                    .declared
                    .iter()
                    .copied()
                    .filter(|&fi| !object.fields[fi].deprecated)
                    .collect();
                let fields_ref = fields.clone();
                (
                    "record",
                    object.short_name().to_owned(),
                    vec![self.value_column("value", CellKind::Fixed)],
                    fields.len(),
                    Box::new(move |i| {
                        let fi = fields_ref[i];
                        let name = object.fields[fi].name.clone();
                        RowView {
                            index: i,
                            step: Step::Field(name.clone()),
                            label: name,
                            name: None,
                            name_placeholder: false,
                            icon: None,
                            form: None,
                            cells: vec![self.table_cell(t, fi)],
                        }
                    }),
                )
            }
            At::Bytes(bytes, Inline::Struct(o)) => {
                let obj = schema.object(o)?;
                let mut fields = obj.declared.clone();
                fields.sort_by_key(|&i| obj.fields[i].offset);
                let cells = self.struct_cells(o, bytes);
                let names: Vec<String> =
                    fields.iter().map(|&i| obj.fields[i].name.clone()).collect();
                (
                    "struct",
                    obj.short_name().to_owned(),
                    vec![self.value_column("value", CellKind::Fixed)],
                    names.len(),
                    Box::new(move |i| RowView {
                        index: i,
                        step: Step::Field(names[i].clone()),
                        label: names[i].clone(),
                        name: None,
                        name_placeholder: false,
                        icon: None,
                        form: None,
                        cells: vec![cells[i].clone()],
                    }),
                )
            }
            At::Bytes(
                bytes,
                Inline::Array {
                    element,
                    object: None,
                    len,
                },
            ) => {
                let size = element.size();
                (
                    "array",
                    element.fbs_name().to_owned(),
                    vec![self.value_column(element.fbs_name(), scalar_kind(element))],
                    len,
                    Box::new(move |i| RowView {
                        index: i,
                        step: Step::Index(i),
                        label: i.to_string(),
                        name: None,
                        name_placeholder: false,
                        icon: None,
                        form: None,
                        cells: vec![CellView::new(
                            show_scalar(Scalar::from_le(element, &bytes[i * size..(i + 1) * size])),
                            scalar_kind(element),
                            false,
                            self.editable(),
                        )],
                    }),
                )
            }
            _ => return Err(refuse("that value has no list or record to show")),
        };
        let fill = labels.and_then(|source| self.labeller(at, path, &columns, source));
        let label = |i: usize, row: &mut RowView| {
            if let Some(fill) = &fill {
                #[cfg(test)]
                ROWS_LABELLED.with(|n| n.set(n.get() + 1));
                fill(i, row);
            }
        };
        let labelled = |i: usize| {
            let mut row = rows_of(i);
            label(i, &mut row);
            row
        };

        // Filter and sort over every row, then page. The order is kept for the next page of the same view, which then
        // builds only its own rows. A label source without a `cache_key` is never cached.
        let filter_text = filter;
        let mut filter = Filter::parse(filter, &columns);
        // `:edited` where the rows that hold a change cannot be told: it finds none there, and says why.
        if let Some((from, to)) = filter.edited {
            let why = if !matches!(at, At::Vector(Vector::Tables(_))) {
                Some(
                    "is for lists of rows: what this list holds are single values, so it finds none",
                )
            } else if self.saved.gone {
                Some(
                    "finds only the changes made since this table was last saved: that saved copy was taken back \
                     since, so other rows may differ from the file as well",
                )
            } else {
                None
            };
            if let Some(why) = why {
                filter.problems.push(FilterProblem {
                    from,
                    to,
                    message: format!("{EDITED} {why}"),
                });
            }
        }
        // An enchant material is another item's name: a word only it holds does not find the row.
        let unnamed: Vec<usize> = (columns.iter().enumerate())
            .filter(|(_, c)| {
                self.ref_rule(&type_name, &c.key)
                    .is_some_and(|r| r.formula == labels::Formula::MaterialId)
            })
            .map(|(ci, _)| ci)
            .collect();
        let needs_rows = !filter.is_empty() || !sort.is_empty();
        // Only a bare filter word reads labels (a row's name, the names in its cells): sorts and `column op value`
        // conditions compare the text, so their order is built from unlabelled rows and only the page is labelled.
        let label_all = !filter.text.is_empty();
        let mut cache: Vec<Option<RowView>> = Vec::new();
        let key = labels
            .map_or(Some(None), |l| l.cache_key().map(Some))
            .map(|labels| OrderKey {
                revision: self.revision,
                code_page: self.code_page.label(),
                path: path.to_vec(),
                filter: filter_text.to_owned(),
                sort: sort.iter().map(|&(k, d)| (k.to_owned(), d)).collect(),
                labels,
                saved: filter.edited.map(|_| self.saved_key()),
            });
        let kept = key.as_ref().and_then(|key| self.views.order(key));
        let order: Arc<Vec<usize>> = if !needs_rows {
            Arc::new((0..count).collect())
        } else if let Some(order) = kept {
            order
        } else {
            self.order_builds.fetch_add(1, Ordering::Relaxed);
            // A bare word over a list of tables reads each row's search text, kept between views ([`ViewCache`]);
            // elsewhere a row is built whole for it. A sort and a condition read their own columns.
            let searched = label_all
                && key.is_some()
                && matches!(at, At::Vector(Vector::Tables(_)))
                && filter.text.iter().all(|(word, _)| !word.contains('\0'));
            let fields = match at {
                At::Vector(Vector::Tables(items)) if !label_all || searched => {
                    let object = schema.object(self.list_object(path)?)?;
                    Some((items, shown_fields(schema, object).collect::<Vec<Shown>>()))
                }
                _ => None,
            };
            // The rows of a kept order of the same view whose filter holds for all the rows this one does: already in
            // its order, so they need no sort.
            let narrowed = key.as_ref().and_then(|key| {
                (self.views).narrower(key, |was| filter.narrows(&Filter::parse(was, &columns)))
            });
            let mut order: Vec<usize> = match &narrowed {
                Some(rows) => rows.to_vec(),
                None => (0..count).collect(),
            };
            // `:edited` first: the rows that hold a change are few, and the words and conditions then read only them.
            if filter.edited.is_some() {
                // Found once for the document and the list, whatever else the filter says: a word typed beside it
                // does not compare the whole document again.
                let key = ChangedKey {
                    revision: self.revision,
                    saved: self.saved_key(),
                    path: path.to_vec(),
                };
                let changed = self.views.changed(key, || self.changed_rows(path))?;
                order.retain(|i| changed.contains(i));
            }
            if fields.is_none() {
                cache = (0..count)
                    .map(|i| Some(if label_all { labelled(i) } else { rows_of(i) }))
                    .collect();
            }
            let text = |i: usize, ci: usize| match &fields {
                Some((items, shown)) => Some(self.shown_cell(i, &items[i], *shown.get(ci)?).text),
                None => Some(cache[i].as_ref()?.cells.get(ci)?.text.clone()),
            };
            let read = |i: usize, left: &Left| match (left, at) {
                (Left::Column(ci), _) => text(i, *ci),
                (Left::Inside(p), At::Vector(Vector::Tables(items))) => {
                    number_at(schema, items.get(i)?, p)
                }
                _ => None,
            };
            match (&fields, &key) {
                (Some((items, _)), Some(key)) if searched => {
                    let search = SearchKey {
                        code_page: key.code_page,
                        path: key.path.clone(),
                        labels: key.labels,
                    };
                    let hash = |i: usize| row_hash(&items[i]);
                    let text = |i: usize| search_text(&labelled(i), &unnamed);
                    (self.views).with_search(search, self.revision, count, hash, text, |texts| {
                        order.retain(|&i| {
                            filter.matches_text(&texts[i].1, |left| read(i, left))
                                && filter.matches_conditions(|left| read(i, left))
                        });
                    });
                }
                _ => order.retain(|&i| {
                    cache
                        .get(i)
                        .and_then(Option::as_ref)
                        .is_none_or(|r| filter.matches_words(r, &unnamed, |left| read(i, left)))
                        && filter.matches_conditions(|left| read(i, left))
                }),
            }
            let order = match narrowed {
                Some(_) => order,
                None => {
                    enum By {
                        Row,
                        Column(usize),
                        Holds(Filter),
                    }
                    let keys: Vec<(By, bool)> = sort
                        .iter()
                        .filter_map(|&(key, descending)| {
                            let by = if key == "#" {
                                By::Row
                            } else if let Some(ci) = columns.iter().position(|c| c.key == key) {
                                By::Column(ci)
                            } else {
                                let rule = Filter::parse(key, &columns);
                                if !rule.text.is_empty() || rule.conditions.is_empty() {
                                    return None;
                                }
                                By::Holds(rule)
                            };
                            Some((by, descending))
                        })
                        .collect();
                    let mut sorted: Vec<(Vec<SortText>, usize)> = order
                        .into_iter()
                        .map(|i| {
                            let texts = keys.iter().filter_map(|(by, _)| match by {
                                By::Row => None,
                                By::Column(ci) => {
                                    Some(SortText::of(text(i, *ci).unwrap_or_default()))
                                }
                                By::Holds(rule) => {
                                    let holds = rule.matches_conditions(|left| read(i, left));
                                    Some(SortText::Number(if holds { 0.0 } else { 1.0 }))
                                }
                            });
                            (texts.collect(), i)
                        })
                        .collect();
                    sorted.sort_by(|(a, ai), (b, bi)| {
                        let mut texts = a.iter().zip(b);
                        keys.iter()
                            .map(|(by, descending)| {
                                let ord = match by {
                                    By::Row => ai.cmp(bi),
                                    _ => texts
                                        .next()
                                        .map_or(std::cmp::Ordering::Equal, |(a, b)| a.compare(b)),
                                };
                                if *descending { ord.reverse() } else { ord }
                            })
                            .find(|o| o.is_ne())
                            .unwrap_or_else(|| ai.cmp(bi))
                    });
                    sorted.into_iter().map(|(_, i)| i).collect()
                }
            };
            let order = Arc::new(order);
            if let Some(key) = key {
                self.views.keep(key, order.clone());
            }
            order
        };
        let matched = order.len();
        // Icons only for the page's rows: filtering and sorting never read them.
        let icon_of = |i: usize| match (icon_rule, at) {
            (Some(rule), At::Vector(Vector::Tables(items))) => {
                icons::row_icon(rule, schema, &items[i])
            }
            _ => None,
        };
        let rows = order
            .iter()
            .skip(offset)
            .take(limit)
            .map(|&i| {
                let mut row = match cache.get_mut(i).and_then(Option::take) {
                    Some(row) if label_all => row,
                    Some(mut row) => {
                        label(i, &mut row);
                        row
                    }
                    None => labelled(i),
                };
                row.icon = icon_of(i);
                row.form = self
                    .rules
                    .and_then(|r| looks::row_form(r.schema_id, path, schema, &self.doc.root, i));
                row
            })
            .collect();
        let (growable, identity) = self.list_policy(path);
        Ok((
            GridView {
                path: path.to_vec(),
                kind,
                type_name,
                columns,
                count,
                matched,
                filter_problems: filter.problems,
                search: filter.text.into_iter().map(|(word, _)| word).collect(),
                rows,
                table_revision: self.revision,
                shape: self.shape,
                growable,
                identity,
                numbered: self.numbered(path),
                protected_fields: self.protected_fields(path),
                own_columns: !schema.columns.is_empty(),
                one_number: self.one_number(path),
                // A skill group's icon is its levels'.
                icon_field: icon_rule
                    .filter(|rule| *rule != IconRule::SkillGroup)
                    .map(|_| "icon".to_owned()),
                revision: None,
                pushes: None,
                names_late: false,
                names_failed: None,
                names: None,
            },
            order,
        ))
    }

    /// The icon values row `row` (a document index) of the list at `path` can take, with who else uses each
    /// ([`icons::icon_choices`]); rows are named by the list's label rule.
    pub fn icon_choices(
        &self,
        path: &[Step],
        row: usize,
        page: Option<u32>,
    ) -> Result<icons::IconChoices> {
        let rule = self
            .rules
            .and_then(|r| icons::icon_rule(r.schema_id, path))
            .ok_or_else(|| FormatError::Invalid("this list has no icons to pick".to_owned()))?;
        let schema = self.schema();
        let At::Vector(Vector::Tables(items)) = resolve_container(schema, &self.doc.root, path)?
        else {
            return Err(FormatError::Invalid(
                "this list has no icons to pick".to_owned(),
            ));
        };
        // A skill's levels are not a root list: each is named by its own `name` ("X Lv3"), as the group's label reads it.
        let level = labels::LabelRule {
            path: &["name"],
            strip_suffix: None,
        };
        let label = match rule {
            IconRule::SkillLevel => Some(level),
            _ => self.row_rule(path).and_then(|r| r.label),
        };
        let name = |t: &Table| {
            label
                .as_ref()
                .and_then(|l| labels::row_name(schema, t, l, self.code_page))
        };
        icons::icon_choices(rule, schema, items, row, page, &name)
    }

    /// Fills a row of the view of `at` from `source`: each reference cell gets the label of its id
    /// ([`labels::table_labels`]), and each row of a root list with a label rule its own name. `None` when the view
    /// has nothing to label (a session without rules, a list of scalars or strings).
    fn labeller<'a>(
        &'a self,
        at: At<'a>,
        path: &[Step],
        columns: &[ColumnView],
        source: &'a dyn LabelSource,
    ) -> Option<LabelFn<'a>> {
        let rules = self.rules?;
        let id = rules.schema_id;
        let schema = self.schema();
        // In a list a label goes in its field's column, in a record in its field's row.
        let keys: Vec<String> = columns.iter().map(|c| c.key.clone()).collect();
        // An item set is named beside its id, not beside the record that holds it.
        let set = keys.iter().any(|k| k == item_record::SET_ID);
        let by_column = move |row: &mut RowView, found: Vec<(&str, CellLabel)>| {
            for (field, label) in found {
                let field = match field {
                    item_record::RECORD if set => item_record::SET_ID,
                    other => other,
                };
                if let Some(cell) = keys
                    .iter()
                    .position(|k| k == field)
                    .and_then(|ci| row.cells.get_mut(ci))
                {
                    cell.set_label(label);
                }
            }
        };
        let by_row = |found: Vec<(&'a str, CellLabel)>| -> LabelFn<'a> {
            Box::new(move |_: usize, row: &mut RowView| {
                if let Step::Field(name) = &row.step
                    && let Some((_, label)) = found.iter().find(|(field, _)| *field == name)
                    && let Some(cell) = row.cells.first_mut()
                {
                    cell.set_label(label.clone());
                }
            })
        };
        match at {
            At::Vector(Vector::Tables(items)) => {
                let list = self.row_rule(path);
                let name = list.and_then(|rule| rule.label);
                let page = self.code_page;
                let costume = (id == "DLCL")
                    .then(|| {
                        schema
                            .object(items.first()?.object)
                            .ok()?
                            .field_index("index")
                    })
                    .flatten();
                Some(Box::new(move |i: usize, row: &mut RowView| {
                    let Some(t) = items.get(i) else {
                        return;
                    };
                    by_column(row, labels::table_labels(rules, schema, t, source));
                    by_column(row, labels::nested_item_labels(rules, schema, t, source));
                    by_column(row, labels::table_value_labels(id, schema, t));
                    by_column(row, server_map::map_labels(id, schema, t, source));
                    if let Some(rule) = &name {
                        row.name = labels::row_name(schema, t, rule, page);
                        row.name_placeholder =
                            row.name.as_deref().is_some_and(labels::is_placeholder);
                    }
                    // A costume is named after its item (labels::costume_names).
                    if let Some(index) = costume.and_then(|f| t.fields[f].as_ref())
                        && let Value::Scalar(s) = index
                        && let Some(item) = s
                            .as_u64()
                            .and_then(|n| source.label(labels::Target::Costume, n))
                    {
                        row.name = Some(item.name).filter(|n| !n.is_empty());
                        row.name_placeholder =
                            row.name.as_deref().is_some_and(labels::is_placeholder);
                    }
                    if let Some(name) = list.and_then(|l| source.row_name(l.field, i)) {
                        row.name = Some(name);
                        row.name_placeholder = false;
                    }
                }))
            }
            At::Vector(Vector::Structs { object, bytes }) => {
                let object = *object;
                let size = schema.object(object).ok()?.bytesize.max(1);
                Some(Box::new(move |i: usize, row: &mut RowView| {
                    if let Some(element) = bytes.get(i * size..(i + 1) * size) {
                        by_column(
                            row,
                            labels::struct_labels(rules, schema, object, element, source),
                        );
                    }
                }))
            }
            At::Table(t) => {
                let mut found = labels::table_labels(rules, schema, t, source);
                found.extend(labels::table_value_labels(id, schema, t));
                found.extend(server_map::map_labels(id, schema, t, source));
                found.extend(labels::nested_item_labels(rules, schema, t, source));
                Some(by_row(found))
            }
            At::Bytes(bytes, Inline::Struct(object)) => Some(by_row(labels::struct_labels(
                rules, schema, object, bytes, source,
            ))),
            _ => None,
        }
    }

    fn value_column(&self, ty: &str, kind: CellKind) -> ColumnView {
        ColumnView {
            key: "value".to_owned(),
            step: None,
            ty: ty.to_owned(),
            kind,
            editable: self.editable(),
            note: String::new(),
            fixed_len: None,
            part_of: None,
            refers: None,
            server: None,
        }
    }

    /// The reference rule whose id column is `column` of an `object` row, when a picker can find its target by name
    /// and write it back ([`labels::values_of`]); not for set ids, costumes, maps or messages.
    fn ref_rule(&self, object: &str, column: &str) -> Option<&'static labels::RefRule> {
        use labels::Target::{
            Action, Item, MeshFile, Monster, Npc, NpcSkill, PlayerSkill, Quest, TextureFile,
        };
        self.rules?.refs.iter().find(|r| {
            r.object == object
                && r.fields.last() == Some(&column)
                && matches!(
                    r.target,
                    Item | Monster
                        | Npc
                        | Quest
                        | PlayerSkill
                        | NpcSkill
                        | MeshFile
                        | TextureFile
                        | Action
                )
                && labels::values_of(r.formula, 0).is_some()
        })
    }

    /// Not for an identity column of the list (`protected`): `set_ref` always refuses those.
    fn refers_of(
        &self,
        object: &str,
        column: &str,
        kind: CellKind,
        protected: &[&str],
    ) -> Option<labels::Target> {
        let rule = self.ref_rule(object, column)?;
        (kind == CellKind::Integer && !rule.fields.iter().any(|f| protected.contains(f)))
            .then_some(rule.target)
    }

    fn table_columns(&self, object: &Object, protected: &[&str]) -> Vec<ColumnView> {
        shown_fields(self.schema(), object)
            .map(|at| {
                let fi = match at {
                    Shown::Inside(inside) => return self.inside_column(inside),
                    Shown::Field(fi) => fi,
                    Shown::Place((name, note)) => {
                        return ColumnView {
                            key: name.to_owned(),
                            step: Some(Step::Field(name.to_owned())),
                            ty: BaseType::UInt.fbs_name().to_owned(),
                            kind: CellKind::Integer,
                            editable: false,
                            note: note.to_owned(),
                            fixed_len: None,
                            part_of: Some("#"),
                            refers: None,
                            server: None,
                        };
                    }
                    Shown::KeyPart(part) => {
                        return ColumnView {
                            key: part.name.to_owned(),
                            step: Some(Step::Field(part.name.to_owned())),
                            ty: part.base.fbs_name().to_owned(),
                            kind: CellKind::Integer,
                            editable: self.editable(),
                            note: part.note.to_owned(),
                            fixed_len: None,
                            part_of: Some(item_record::KEY),
                            refers: None,
                            server: None,
                        };
                    }
                    Shown::Stat(stat) => {
                        return ColumnView {
                            key: stat.name.to_owned(),
                            step: Some(Step::Field(stat.name.to_owned())),
                            ty: stat.base.fbs_name().to_owned(),
                            kind: scalar_kind(stat.base),
                            editable: self.editable(),
                            note: stat.note.to_owned(),
                            fixed_len: None,
                            part_of: Some(item_record::RECORD),
                            refers: None,
                            server: None,
                        };
                    }
                };
                let field = &object.fields[fi];
                let (kind, editable) = self.column_kind(object, field);
                ColumnView {
                    key: field.name.clone(),
                    step: Some(Step::Field(field.name.clone())),
                    ty: match kind {
                        CellKind::Float if field.ty.base.is_integer() => "float".to_owned(),
                        _ => type_name(self.schema(), field),
                    },
                    kind,
                    editable,
                    note: self.field_note(object, field),
                    fixed_len: match self.field_kind(object, field) {
                        Some(FieldKind::Fixed(n)) => Some(n),
                        _ => None,
                    },
                    part_of: None,
                    refers: self.refers_of(object.short_name(), &field.name, kind, protected),
                    server: None,
                }
            })
            .collect()
    }

    fn struct_columns(&self, object: usize, protected: &[&str]) -> Vec<ColumnView> {
        let schema = self.schema();
        let Ok(obj) = schema.object(object) else {
            return Vec::new();
        };
        let mut fields = obj.declared.clone();
        fields.sort_by_key(|&i| obj.fields[i].offset);
        fields
            .iter()
            .map(|&i| {
                let f = &obj.fields[i];
                let kind = match inline_of(schema, f) {
                    Ok(Inline::Scalar(b)) => scalar_kind(b),
                    Ok(Inline::Struct(_)) => CellKind::Struct,
                    _ => CellKind::List,
                };
                ColumnView {
                    key: f.name.clone(),
                    step: Some(Step::Field(f.name.clone())),
                    ty: type_name(schema, f),
                    kind,
                    editable: self.editable(),
                    note: String::new(),
                    fixed_len: None,
                    part_of: None,
                    refers: self.refers_of(obj.short_name(), &f.name, kind, protected),
                    server: None,
                }
            })
            .collect()
    }

    fn struct_cells(&self, object: usize, bytes: &[u8]) -> Vec<CellView> {
        let schema = self.schema();
        let Ok(obj) = schema.object(object) else {
            return Vec::new();
        };
        let mut fields = obj.declared.clone();
        fields.sort_by_key(|&i| obj.fields[i].offset);
        fields
            .iter()
            .map(|&i| {
                let f = &obj.fields[i];
                let start = usize::from(f.offset);
                let inline = inline_of(schema, f).ok();
                let size = inline.and_then(|x| x.size(schema).ok()).unwrap_or(0);
                let slice = bytes.get(start..start + size).unwrap_or(&[]);
                match inline {
                    Some(Inline::Scalar(b)) if slice.len() == b.size() => CellView::new(
                        show_scalar(Scalar::from_le(b, slice)),
                        scalar_kind(b),
                        false,
                        self.editable(),
                    ),
                    Some(Inline::Struct(o)) => CellView::new(
                        self.struct_text(o, slice),
                        CellKind::Struct,
                        false,
                        self.editable(),
                    ),
                    Some(Inline::Array {
                        element,
                        object: None,
                        ..
                    }) => CellView::new(
                        show_scalars(element, slice),
                        CellKind::List,
                        false,
                        self.editable(),
                    ),
                    _ => CellView::new(String::new(), CellKind::Fixed, true, false),
                }
            })
            .collect()
    }

    /// The object of the tables in the vector at `path`.
    fn list_object(&self, path: &[Step]) -> Result<usize> {
        let (object, field) = self.vector_field(path)?;
        let _ = object;
        usize::try_from(field.ty.index).map_err(|_| refuse("not a list of tables"))
    }

    /// The table object and field that hold the vector at `path` (the last step must be a field name).
    fn vector_field(&self, path: &[Step]) -> Result<(&Object, &Field)> {
        let schema = self.schema();
        let Some((Step::Field(name), parent)) = path.split_last() else {
            return Err(refuse("a list path must end with a field name"));
        };
        let parent_object = match resolve(schema, &self.doc.root, parent)? {
            At::Table(t) => t.object,
            At::Slot(t, i) => match &t.fields[i] {
                Some(Value::Table(sub)) => sub.object,
                _ => return Err(refuse("the list's parent is not a table")),
            },
            _ => return Err(refuse("the list's parent is not a table")),
        };
        let object = schema.object(parent_object)?;
        let field = object
            .fields
            .iter()
            .find(|f| &f.name == name)
            .ok_or_else(|| refuse(format!("{} has no field {name}", object.short_name())))?;
        Ok((object, field))
    }

    /// Whether the list at `path` may grow or shrink, and how its rows are identified.
    fn list_policy(&self, path: &[Step]) -> (bool, Option<Identity>) {
        if !self.editable() {
            return (false, None);
        }
        let Ok((object, field)) = self.vector_field(path) else {
            return (false, None);
        };
        let kind = self.field_kind(object, field);
        if kind == Some(FieldKind::Locked)
            && let Some(rule) = self
                .rules
                .and_then(|r| r.field(object.short_name(), &field.name))
        {
            return (false, Some(Identity::ShownOnly { why: rule.note }));
        }
        let identity = match self.kill_levels(path) {
            true => Some(Identity::Position),
            false => self.row_rule(path).map(|r| r.identity),
        };
        let growable = kind == Some(FieldKind::Variable) && identity != Some(Identity::Locked);
        (growable, identity)
    }

    /// The fields that identify a row of the list at `path`, which a record paste never writes and an erase keeps: a
    /// root list's identity field, and the id and level its rows' nested list repeats (SKIL `levels`: the skill's id
    /// and the level's own number, which the client reads each level under).
    fn protected_fields(&self, path: &[Step]) -> Vec<&'static str> {
        let Some(rules) = self.rules else {
            return Vec::new();
        };
        match path {
            [Step::Field(_)] => {
                let mut fields: Vec<_> = self.identity_field(path).into_iter().collect();
                fields.extend(self.together(path));
                if self.item_list(path) {
                    fields.extend(KEY_COPIES);
                }
                fields.extend(self.key_parts(path).map(|p| p.name));
                // The key is in it already.
                fields.extend(self.one_number(path).iter().skip(1));
                fields
            }
            [Step::Field(list), Step::Index(_), Step::Field(nested)] => rules
                .rows
                .iter()
                .find(|r| r.field == list)
                .and_then(|r| r.inner)
                .filter(|inner| inner.list == nested)
                .map_or_else(Vec::new, |inner| vec![inner.id, inner.level]),
            _ => Vec::new(),
        }
    }

    /// Whether `path` is the item table's list, whose rows have a record.
    fn item_list(&self, path: &[Step]) -> bool {
        self.rules.is_some_and(|r| r.schema_id == "ITEM")
            && self.list_object(path).is_ok_and(|o| {
                let object = &self.schema().objects[o];
                item_record::stats(object).next().is_some()
                    && KEY_COPIES.iter().all(|f| object.field_index(f).is_some())
            })
    }

    /// The fields that name a row of `path` only together.
    fn together(&self, path: &[Step]) -> &'static [&'static str] {
        match self.row_rule(path).map(|r| r.identity) {
            Some(Identity::Together { fields }) => fields,
            _ => &[],
        }
    }

    /// The field a root list's rows are found by (its rule's identity), when they are found by one.
    fn identity_field(&self, path: &[Step]) -> Option<&'static str> {
        match self.row_rule(path)?.identity {
            Identity::UniqueKey { field }
            | Identity::FirstMatchId { field }
            | Identity::LastMatchId { field }
            | Identity::IdIsPosition { field }
            | Identity::FirstMatchText { field } => Some(field),
            Identity::Position
            | Identity::Locked
            | Identity::Free
            | Identity::ShownOnly { .. }
            | Identity::Together { .. } => None,
        }
    }

    /// Why the column `field` of the rows at `list` takes no value, when a rule locks it and no key finds the rows. A
    /// paste or an import with another value there is refused; where a key finds the row, locked columns are skipped.
    fn locked_note(&self, list: &[Step], field: &str) -> Option<&'static str> {
        if self.identity_field(list).is_some() || !self.together(list).is_empty() {
            return None;
        }
        let object = self.schema().object(self.list_object(list).ok()?).ok()?;
        let rule = self.field_rule(object, field)?;
        (rule.kind == FieldKind::Locked).then_some(rule.note)
    }

    // ---- edits ------------------------------------------------------------------------------------------------

    fn require_editable(&self) -> Result<()> {
        if self.editable() {
            Ok(())
        } else {
            Err(refuse(format!(
                "{} files are shown read-only: the client's rules for them are not ported yet",
                self.doc.root_name()
            )))
        }
    }

    fn apply(&mut self, edit: &Edit) -> Result<()> {
        let schema = self.doc.schema.clone();
        let root = &mut self.doc.root;
        match edit {
            Edit::Slot { path, new, .. } => match resolve_mut(&schema, root, path)? {
                AtMut::Slot(t, i) => t.fields[i] = new.clone(),
                _ => return Err(refuse("edit target is not a field")),
            },
            Edit::Bytes { path, new, .. } => match resolve_mut(&schema, root, path)? {
                AtMut::Bytes(b, _) if b.len() == new.len() => b.copy_from_slice(new),
                // One element, or the elements from it on that `new` fills.
                AtMut::Element(Vector::Scalars { base, bytes }, i) => {
                    let size = base.size();
                    let at = i * size;
                    match bytes.get_mut(at..at + new.len()) {
                        Some(old) if !new.is_empty() && new.len() % size == 0 => {
                            old.copy_from_slice(new);
                        }
                        _ => return Err(refuse("element size mismatch")),
                    }
                }
                _ => return Err(refuse("edit target is not an inline value")),
            },
            Edit::Str { path, new, .. } => match resolve_mut(&schema, root, path)? {
                AtMut::Element(Vector::Strings { items, .. }, i) => items[i] = new.clone(),
                _ => return Err(refuse("edit target is not a string element")),
            },
            Edit::Insert {
                path,
                index,
                element,
            } => {
                let v = vector_mut(&schema, root, path)?;
                insert_element(&schema, v, *index, element.clone())?;
            }
            Edit::Remove { path, index, .. } => {
                let v = vector_mut(&schema, root, path)?;
                remove_element(&schema, v, *index)?;
            }
            Edit::Group(edits) => {
                for (i, e) in edits.iter().enumerate() {
                    if let Err(why) = self.apply(e) {
                        // All or none: what came before it is taken back.
                        self.apply(&Edit::Group(edits[..i].to_vec()).inverse())?;
                        return Err(why);
                    }
                }
            }
            Edit::Source { path, new, .. } => match resolve_mut(&schema, root, path)? {
                AtMut::Table(row) => row.copied_from = new.clone(),
                _ => return Err(refuse("edit target is not a row")),
            },
            Edit::Base { new, .. } => self.base = new.clone(),
            Edit::Tag(_) => {}
        }
        Ok(())
    }

    /// The file the table's save starts from when a change of format read it again ([`Session::reread`]); `None`: the
    /// one it was opened from.
    pub fn base(&self) -> Option<&Base> {
        self.base.as_ref()
    }

    /// The table read again from `base`, its file in another form (`doc`), as one edit: the table
    /// takes `doc`'s values, and its save starts from `base` instead of the base of an earlier change, else `was` (`None`:
    /// the file it was opened from, which its owner keeps). Without `base` (a table document, which has no such
    /// file) only the values change. One Undo gives back the table with its edits and the file its
    /// save started from, exactly. Refused, with nothing changed, for a document of another table, layout or source.
    pub fn reread(
        &mut self,
        doc: TableDocument,
        base: Option<Base>,
        was: Option<Base>,
    ) -> Result<()> {
        self.require_editable()?;
        let same = (doc.schema_id, doc.layout_id) == (self.doc.schema_id, self.doc.layout_id)
            && doc.root_object == self.doc.root_object
            && doc.root.fields.len() == self.doc.root.fields.len();
        if !same {
            return Err(refuse(
                "the file read again is not this table: nothing was changed",
            ));
        }
        let object = self.schema().object(self.doc.root_object)?;
        let fields = object.fields.iter().zip(&self.doc.root.fields);
        let changed = fields
            .zip(doc.root.fields)
            .filter(|((_, old), new)| *old != new);
        let slots = changed.map(|((field, old), new)| Edit::Slot {
            path: vec![Step::Field(field.name.clone())],
            old: old.clone(),
            new,
        });
        let base = base.map(|base| Edit::Base {
            old: self.base.clone().or(was),
            new: Some(base),
        });
        let edit = Edit::Group(base.into_iter().chain(slots).collect());
        self.commit(edit)
    }

    /// The file the table's save starts from made `file`, in the table's own format, as one undo step: a server map's
    /// walls painted, which Undo, Redo and Revert then take as they take its rows.
    pub fn rebase(&mut self, file: Arc<[u8]>) -> Result<()> {
        self.require_editable()?;
        let old = self.base.clone();
        self.commit(Edit::Base {
            old,
            new: Some(Base { file, format: None }),
        })
    }

    /// The table at place `index` of `list`.
    pub fn row(&self, list: &[Step], index: usize) -> Option<&Table> {
        let path = [list, &[Step::Index(index)]].concat();
        match resolve(self.schema(), &self.doc.root, &path).ok()? {
            At::Table(row) => Some(row),
            _ => None,
        }
    }

    /// Refuses an edit after which an item of [`Session::kept_keys`] is gone.
    fn keep_keys(&self, edit: &Edit) -> Result<()> {
        if self.kept_keys.is_empty() {
            return Ok(());
        }
        let key = |value: Option<&Value>| match value {
            Some(Value::Scalar(key)) => key.as_u64(),
            _ => None,
        };
        let row_key = |row: &Table| {
            let at = self.schema().object(row.object).ok()?;
            key(row.fields[at.field_index(item_record::KEY)?].as_ref())
        };
        let of_row = |element: &Element| match element {
            Element::Table(row) => row_key(row),
            _ => None,
        };
        // A list replaced whole (a change of format read again): its rows.
        fn rows(value: &Option<Value>) -> &[Table] {
            match value {
                Some(Value::Vector(Vector::Tables(rows))) => rows,
                _ => &[],
            }
        }
        let mut gone = HashSet::new();
        let mut steps = vec![edit];
        while let Some(edit) = steps.pop() {
            match edit {
                Edit::Group(edits) => steps.extend(edits.iter().rev()),
                Edit::Remove { element, .. } => gone.extend(of_row(element)),
                Edit::Insert { element, .. } => {
                    of_row(element).map(|key| gone.remove(&key));
                }
                Edit::Slot { path, old, new } if matches!(&path[..], [_, _, Step::Field(f)] if f == item_record::KEY) =>
                {
                    gone.extend(key(old.as_ref()));
                    key(new.as_ref()).map(|key| gone.remove(&key));
                }
                Edit::Slot { path, old, new } if path.len() == 1 => {
                    gone.extend(rows(old).iter().filter_map(row_key));
                    for key in rows(new).iter().filter_map(row_key) {
                        gone.remove(&key);
                    }
                }
                _ => {}
            }
        }
        match gone.intersection(&self.kept_keys).min() {
            Some(key) => Err(refuse(format!(
                "the server has item {}, and players may hold it: its row and its ID stay while C+S is on. Copy the \
                 row to make a new item",
                (key >> 8) * 1000 + (key & 0xFF)
            ))),
            None => Ok(()),
        }
    }

    /// `edit`, with the copied rows forgetting the source whose key it changes: the server's row of that key is another
    /// one then. In the same step, so undo and redo take both. A row without such a field (a monster) goes by its place, which
    /// no edit changes: those rows are added and removed at the end only.
    fn forget_sources(&self, edit: Edit) -> Edit {
        let (mut forget, mut steps) = (Vec::new(), vec![&edit]);
        while let Some(step) = steps.pop() {
            let path = match step {
                Edit::Group(edits) => {
                    steps.extend(edits);
                    continue;
                }
                Edit::Slot { path, .. } | Edit::Bytes { path, .. } => path,
                _ => continue,
            };
            let [
                list @ Step::Field(_),
                Step::Index(row),
                Step::Field(column),
                ..,
            ] = &path[..]
            else {
                continue;
            };
            let list = std::slice::from_ref(list);
            if self.identity_field(list) != Some(column) {
                continue;
            }
            let rows = match resolve_container(self.schema(), &self.doc.root, list) {
                Ok(At::Vector(Vector::Tables(rows))) => rows,
                _ => continue,
            };
            if rows.iter().all(|r| r.copied_from.is_none()) {
                continue;
            }
            let Some(key) = source_key(&self.doc, list, *row, self.code_page) else {
                continue;
            };
            for (at, copy) in rows.iter().enumerate() {
                if copy.copied_from.as_ref() == Some(&key) {
                    forget.push(Edit::Source {
                        path: [list, &[Step::Index(at)]].concat(),
                        old: Some(key.clone()),
                        new: None,
                    });
                }
            }
        }
        if forget.is_empty() {
            return edit;
        }
        Edit::Group(std::iter::once(edit).chain(forget).collect())
    }

    /// Applies `edit` and [`records`](Session::record) it as one undo step; an NPC's Key, Type and Type ID stay one number.
    fn commit(&mut self, edit: Edit) -> Result<()> {
        let edit = self.keep_numbers(edit)?;
        self.commit_as_is(edit, Self::record)
    }

    /// [`Session::commit`] of what gives back values the table had, whatever they were, as the step `record` makes of it.
    fn commit_as_is(
        &mut self,
        edit: Edit,
        record: impl FnOnce(&mut Self, Edit) -> Result<()>,
    ) -> Result<()> {
        self.keep_keys(&edit)?;
        let edit = self.forget_sources(edit);
        let numbers = self.npc_numbers_before(&edit);
        if let Err(e) = self.apply(&edit) {
            // Still counted: an edit that fails part way may have changed the document.
            self.count(true);
            self.tell(RECORD_BROKE, None);
            return Err(e);
        }
        record(self, edit)?;
        self.moved = (self.revision, self.moved_since(numbers));
        Ok(())
    }

    /// The one bookkeeping step of an edit already applied: counts the change (the view order cache keys on
    /// [`Session::revision`]), makes it one undo step and drops the redo steps. Every edit but Undo comes through here, so
    /// here one that leaves a new gap in the NPC numbers is taken back and refused.
    fn record(&mut self, edit: Edit) -> Result<()> {
        if let Err(why) = self.refuse_new_gap(&edit) {
            if let Err(e) = self.apply(&edit.inverse()) {
                self.count(true); // as in `commit_as_is`
                self.tell(RECORD_BROKE, None);
                return Err(e);
            }
            return Err(why); // the bytes are the same again, and so is the revision
        }
        self.record_as_is(edit);
        Ok(())
    }

    /// [`Session::record`] without the rule: of what Undo would do too, and of an edit the rule let through.
    fn record_as_is(&mut self, edit: Edit) {
        self.count(edit.moves_rows());
        // After the count: a record names the revision the table has once its step is made.
        self.tell(RECORD_STEP, Some(&edit));
        // A saved state on the redo branch can no longer be reached once a new edit replaces that branch (checked
        // before the push: save, undo, edit leaves the undo depth equal to the saved depth with different content).
        if self.saved.at > self.undo.len() {
            let back = self.past_saved_depth().into_iter().map(Cow::into_owned);
            let back: Vec<Edit> = back.collect();
            self.saved.since.extend(back);
            self.saved.at = self.undo.len();
        }
        self.undo.push(edit);
        if self.undo.len() > MAX_UNDO {
            let first = self.undo.remove(0);
            self.fallen += 1;
            match self.saved.at.checked_sub(1) {
                Some(at) => self.saved.at = at,
                None => self.saved.since.push(first),
            }
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> Result<bool> {
        let Some(back) = self.undo.last().map(Edit::inverse) else {
            return Ok(false);
        };
        self.keep_keys(&back)?;
        let Some(edit) = self.undo.pop() else {
            return Ok(false);
        };
        self.count(back.moves_rows());
        if let Err(why) = self.apply(&back) {
            self.tell(RECORD_BROKE, None);
            return Err(why);
        }
        self.tell(RECORD_BACK, Some(&back));
        self.redo.push(edit);
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool> {
        if let Some(edit) = self.redo.last() {
            self.keep_keys(edit)?;
        }
        let Some(edit) = self.redo.pop() else {
            return Ok(false);
        };
        self.count(edit.moves_rows());
        if let Err(why) = self.apply(&edit) {
            self.tell(RECORD_BROKE, None);
            return Err(why);
        }
        self.tell(RECORD_AGAIN, Some(&edit));
        self.undo.push(edit);
        Ok(true)
    }

    /// Builds the edit that sets the value at `path` from typed text, without applying it. In an item it also writes
    /// the record's copy of the value.
    fn edit_for(&self, path: &[Step], text: &str) -> Result<Edit> {
        if let Some((key, text)) = self.key_part(path, text)? {
            return self.edit_for(&key, &text);
        }
        let edit = self.value_edit(path, text)?;
        let mut copies = self.record_copies(path, &edit)?;
        if copies.is_empty() {
            return Ok(edit);
        }
        copies.insert(0, edit);
        Ok(Edit::Group(copies))
    }

    /// [`Session::edit_for`] for a change of one column only. An item's name color is in the low byte of `record18` and
    /// in `stroke` (`ApplyEp64ItemRecord` reads both at byte 18 of the record), so the other one follows; its names
    /// follow each other too ([`Session::both_names`]). A paste may hold both columns: it writes what it holds.
    fn edit_alone(&self, path: &[Step], text: &str) -> Result<Edit> {
        let edit = self.edit_for(path, text)?;
        let [list @ .., row @ Step::Index(_), Step::Field(column)] = path else {
            return Ok(edit);
        };
        let other = match column.as_str() {
            "record18" if self.item_list(list) => "stroke",
            "stroke" if self.item_list(list) => "record18",
            "name" if self.item_list(list) => {
                return self.both_names(
                    &[list, std::slice::from_ref(row)].concat(),
                    "name_text",
                    edit,
                );
            }
            "name_text" if self.item_list(list) => {
                return self.both_names(&[list, std::slice::from_ref(row)].concat(), "name", edit);
            }
            _ => return Ok(edit),
        };
        let at = [list, &[row.clone(), Step::Field(other.to_owned())]].concat();
        let number = |text: &str| parse_scalar(BaseType::UShort, text).ok()?.as_u64();
        let old = number_at(self.schema(), &self.doc.root, &at).and_then(|t| number(&t));
        let (Some(old), Some(new)) = (old, number(text)) else {
            return Ok(edit);
        };
        let follows = match other {
            "stroke" => new & 0xFF,
            _ => old & 0xFF00 | new,
        };
        Ok(Edit::Group(vec![
            edit,
            self.value_edit(&at, &follows.to_string())?,
        ]))
    }

    /// `edit`, a new name of the item at `row`, with the same change of its `other` name: `name` is the UTF-8 copy of
    /// `name_text`. Only `edit` when the two already differ or the code page cannot hold
    /// the new name.
    fn both_names(&self, row: &[Step], other: &str, edit: Edit) -> Result<Edit> {
        let path = [row, &[Step::Field(other.to_owned())]].concat();
        let text = |v: &Option<Value>| match v {
            Some(Value::String(b)) => String::from_utf8_lossy(b).into_owned(),
            Some(Value::Vector(Vector::Scalars { bytes, .. })) => {
                self.code_page.decode_lossy(bytes)
            }
            _ => String::new(),
        };
        let (Edit::Slot { old, new, .. }, Ok(At::Slot(t, i))) =
            (&edit, resolve(self.schema(), &self.doc.root, &path))
        else {
            return Ok(edit);
        };
        let (was, name) = (t.fields[i].clone(), text(new));
        if text(old) != text(&was) {
            return Ok(edit);
        }
        let follows = match (other, self.code_page.encode_exact(&name)) {
            ("name", _) => Value::String(name.into_bytes()),
            (_, Ok(bytes)) => Value::Vector(Vector::Scalars {
                base: BaseType::UByte,
                bytes,
            }),
            (_, Err(_)) => return Ok(edit),
        };
        let follows = Edit::Slot {
            path,
            old: was,
            new: Some(follows),
        };
        Ok(Edit::Group(vec![edit, follows]))
    }

    /// The parts of the key that the rows of `list` show as columns ([`item_record::key_parts`]).
    fn key_parts(&self, list: &[Step]) -> impl Iterator<Item = &'static item_record::KeyPart> {
        let object = self.list_object(list).ok();
        let object = object.and_then(|o| self.schema().object(o).ok());
        object.into_iter().flat_map(item_record::key_parts)
    }

    /// Refuses a bulk change of `column` when it identifies the rows (keys are locked against Batch
    /// edit and a paste over several cells), repeats an item's key or is part of it.
    fn refuse_key_copy(&self, list: &[Step], column: &str) -> Result<()> {
        // The end of the whole change is what is looked at ([`Session::keep_numbers`]).
        if self.one_number(list).contains(&column) {
            return Ok(());
        }
        if self.key_parts(list).any(|p| p.name == column) {
            return Err(refuse(format!(
                "{column} is part of the item's key: change it one item at a time"
            )));
        }
        if KEY_COPIES.contains(&column) && self.item_list(list) {
            return Err(refuse(format!(
                "{column} repeats the item's key: change the key and it follows"
            )));
        }
        if self.protected_fields(list).contains(&column) {
            return Err(refuse(format!(
                "{column} identifies the row: change it one row at a time"
            )));
        }
        Ok(())
    }

    /// For the type, the type id or the ItemID of an item at `path`: the path of its key, and the key with `text` in that part.
    fn key_part(&self, path: &[Step], text: &str) -> Result<Option<(Path, String)>> {
        let Some((Step::Field(column), row)) = path.split_last() else {
            return Ok(None);
        };
        let Ok(At::Table(item)) = resolve_container(self.schema(), &self.doc.root, row) else {
            return Ok(None);
        };
        let object = self.schema().object(item.object)?;
        let Some(part) = item_record::key_parts(object).find(|p| p.name == column) else {
            return Ok(None);
        };
        let key = parse_scalar(part.base, text)
            .ok()
            .and_then(|s| (part.put)(self.item_key(item), s.as_u64()?))
            .ok_or_else(|| refuse(format!("{column}: {}", part.wants)))?;
        let at = [row, &[Step::Field(item_record::KEY.to_owned())]].concat();
        Ok(Some((at, key.to_string())))
    }

    /// The edits that keep an item's record in step with `edit`, a change of the column (or of one number of it) at
    /// `path`: the record's copy of it and, for a new key, every place that repeats the type and the id.
    fn record_copies(&self, path: &[Step], edit: &Edit) -> Result<Vec<Edit>> {
        let (row, column, index) = match path {
            [row @ .., Step::Field(column)] => (row, column.as_str(), None),
            [row @ .., Step::Field(column), Step::Index(i)] => (row, column.as_str(), Some(*i)),
            _ => return Ok(Vec::new()),
        };
        let Some((_, list)) = row.split_last() else {
            return Ok(Vec::new());
        };
        if !self.item_list(list) {
            return Ok(Vec::new());
        }
        let at_field = |name: &str| [row, &[Step::Field(name.to_owned())]].concat();
        let schema = self.schema();
        let record = resolve_container(schema, &self.doc.root, &at_field(item_record::RECORD));
        let record: &[u8] = match record {
            Ok(At::Vector(Vector::Scalars { bytes, .. })) => bytes,
            _ => &[],
        };
        let value = match edit {
            Edit::Slot { new: None, .. } => match resolve(schema, &self.doc.root, path)? {
                At::Slot(t, i) => {
                    let field = &schema.object(t.object)?.fields[i];
                    Scalar::new(field.ty.base, default_bits(field)).to_le_bytes()
                }
                _ => return Ok(Vec::new()),
            },
            Edit::Slot {
                new: Some(Value::Scalar(s)),
                ..
            } => s.to_le_bytes(),
            Edit::Slot {
                new: Some(Value::Vector(Vector::Scalars { bytes, .. })),
                ..
            }
            | Edit::Bytes { new: bytes, .. } => bytes.clone(),
            _ => return Ok(Vec::new()),
        };
        let mut edits = Vec::new();
        let mut write = |at: usize, new: &[u8]| {
            if let Some(old) = record.get(at..at + new.len()) {
                let mut path = at_field(item_record::RECORD);
                path.push(Step::Index(at));
                edits.push(Edit::Bytes {
                    path,
                    old: old.to_vec(),
                    new: new.to_vec(),
                });
            }
        };
        if let ("key", &[id, kind]) = (column, value.as_slice()) {
            for (at, byte) in item_record::ids(kind, id) {
                write(at, &[byte]);
            }
            for (name, byte) in [("record08", kind), ("record09", id)] {
                edits.push(self.value_edit(&at_field(name), &byte.to_string())?);
            }
            return Ok(edits);
        }
        let copies = item_record::copies(column, index);
        // A layout whose column is of another width than the record's copy is left alone.
        if copies.iter().map(|c| c.1).sum::<usize>() == value.len() {
            let mut rest = value.as_slice();
            for (at, width) in copies {
                let (new, after) = rest.split_at(width);
                write(at, new);
                rest = after;
            }
        }
        Ok(edits)
    }

    fn value_edit(&self, path: &[Step], text: &str) -> Result<Edit> {
        let schema = self.schema();
        match resolve(schema, &self.doc.root, path)? {
            At::Slot(t, i) => {
                let object = schema.object(t.object)?;
                let field = &object.fields[i];
                if field.deprecated {
                    return Err(refuse(format!(
                        "{} is deprecated: the client no longer reads it",
                        field.name
                    )));
                }
                let rule = self.field_kind(object, field);
                if rule == Some(FieldKind::Locked) {
                    let note = self.field_note(object, field);
                    return Err(refuse(format!("{} is locked: {note}", field.name)));
                }
                let old = t.fields[i].clone();
                let new = match field.ty.base {
                    b if b.is_scalar() => {
                        let s = match rule {
                            Some(FieldKind::FloatBits(max)) => {
                                Ok(Scalar::new(b, float_bits(&field.name, text, max)?))
                            }
                            _ => parse_scalar(b, text),
                        };
                        let is = |ok: fn(Scalar, u64) -> bool, max: usize| {
                            s.as_ref().is_ok_and(|&s| ok(s, max as u64))
                        };
                        let needs = match rule {
                            Some(FieldKind::UpTo(max))
                                if !is_plain(text, 0)
                                    || !is(|s, max| s.as_u64().is_some_and(|v| v <= max), max) =>
                            {
                                Some(format!("a whole number from 0 to {max}"))
                            }
                            Some(FieldKind::Percent)
                                if !is_plain(text, 4)
                                    || !is(|s, _| s.as_f64().is_some_and(is_percent), 0) =>
                            {
                                Some("a percent from 0 to 100 with up to 4 decimals".to_owned())
                            }
                            _ => None,
                        };
                        if let Some(needs) = needs {
                            return Err(refuse(format!(
                                "{} is {needs}: the server takes nothing else",
                                field.name
                            )));
                        }
                        let s = s.map_err(|e| refuse(format!("{}: {e}", field.name)))?;
                        // The client's builder leaves a value equal to the default out of the file.
                        if s.equals_default(field.default_integer, field.default_real) {
                            None
                        } else {
                            Some(Value::Scalar(s))
                        }
                    }
                    BaseType::String => Some(Value::String(parse_utf8(text)?)),
                    BaseType::Vector if field.ty.element.is_scalar() => {
                        let base = field.ty.element;
                        let bytes = match rule {
                            Some(FieldKind::CodePageText) => parse_codepage(text, self.code_page)?,
                            _ => parse_scalars(base, text)?,
                        };
                        let count = bytes.len() / base.size();
                        let current = match &old {
                            Some(Value::Vector(v)) => Some(v.len(1)),
                            _ => None,
                        };
                        match rule {
                            Some(FieldKind::Fixed(n)) if count != n => {
                                return Err(refuse(format!(
                                    "{} needs exactly {n} values (got {count}); the client rejects any other length",
                                    field.name
                                )));
                            }
                            Some(
                                FieldKind::Fixed(_) | FieldKind::Variable | FieldKind::CodePageText,
                            ) => {}
                            _ => {
                                if current != Some(count) {
                                    return Err(refuse(format!(
                                        "{} keeps its length of {} values: no rule says the client accepts another",
                                        field.name,
                                        current.unwrap_or(0)
                                    )));
                                }
                            }
                        }
                        Some(Value::Vector(Vector::Scalars { base, bytes }))
                    }
                    _ => {
                        return Err(refuse(format!(
                            "{} opens as a list or record; edit its values there",
                            field.name
                        )));
                    }
                };
                Ok(Edit::Slot {
                    path: path.to_vec(),
                    old,
                    new,
                })
            }
            At::Bytes(bytes, Inline::Scalar(b)) => {
                let s = parse_scalar(b, text)?;
                Ok(Edit::Bytes {
                    path: path.to_vec(),
                    old: bytes.to_vec(),
                    new: s.to_le_bytes(),
                })
            }
            At::Bytes(
                bytes,
                Inline::Array {
                    element,
                    object: None,
                    len,
                },
            ) => {
                let new = parse_scalars(element, text)?;
                if new.len() != bytes.len() {
                    return Err(refuse(format!("the array holds exactly {len} values")));
                }
                Ok(Edit::Bytes {
                    path: path.to_vec(),
                    old: bytes.to_vec(),
                    new,
                })
            }
            At::Element(Vector::Scalars { base, bytes }, i) => {
                let size = base.size();
                let s = parse_scalar(*base, text)?;
                Ok(Edit::Bytes {
                    path: path.to_vec(),
                    old: bytes[i * size..(i + 1) * size].to_vec(),
                    new: s.to_le_bytes(),
                })
            }
            At::Element(Vector::Strings { items, .. }, i) => Ok(Edit::Str {
                path: path.to_vec(),
                old: items[i].clone(),
                new: parse_utf8(text)?,
            }),
            _ => Err(refuse("that value cannot be typed into")),
        }
    }

    /// Sets the value at `path` from typed text.
    pub fn set(&mut self, path: &[Step], text: &str) -> Result<()> {
        self.require_editable()?;
        let edit = self.edit_alone(path, text)?;
        self.commit(edit)
    }

    /// Points the reference column `column` of the row at `row` at the row with `key`: the rule's fields (a pair's type
    /// field and id field) are set from [`labels::values_of`], each checked as a typed edit, as one undo step. A column
    /// without such a rule ([`ColumnView::refers`]) and a row's identity fields are refused.
    pub fn set_ref(&mut self, row: &[Step], column: &str, key: u64) -> Result<()> {
        self.require_editable()?;
        let edits: Vec<FieldEdit> = self
            .ref_values(row, column, key)?
            .into_iter()
            .map(|(field, text)| FieldEdit {
                path: vec![Step::Field(field.to_owned())],
                text,
            })
            .collect();
        self.set_fields(row, &edits)
    }

    /// The entity the reference column `column` of the row at `row` names, and that entity's key as the client makes
    /// it from the row's values ([`labels::key_of`]): what the column's label is read with. `None` for an empty
    /// reference. A column without a reference to one row ([`ColumnView::refers`]; a list of ids is none) is refused.
    pub fn ref_target(&self, row: &[Step], column: &str) -> Result<Option<(labels::Target, u64)>> {
        let schema = self.schema();
        let not_one = || refuse(format!("{column} does not name one row"));
        let (rule, held) = match resolve(schema, &self.doc.root, row)? {
            At::Table(t) => {
                let object = schema.object(t.object)?.short_name();
                let rule = self.ref_rule(object, column).ok_or_else(not_one)?;
                let held = labels::held(schema, rule, |name| labels::table_values(schema, t, name));
                (rule, held)
            }
            At::Bytes(bytes, Inline::Struct(o)) => {
                let object = schema.object(o)?.short_name();
                let rule = self.ref_rule(object, column).ok_or_else(not_one)?;
                let held = labels::held(schema, rule, |name| {
                    labels::struct_values(schema, o, bytes, name)
                });
                (rule, held)
            }
            _ => return Err(refuse("that is not a row")),
        };
        match held {
            Some(labels::Held::One(values)) => {
                Ok(labels::key_of(rule.formula, &values).map(|key| (rule.target, key)))
            }
            _ => Err(not_one()),
        }
    }

    /// The first row of this table the key `key` of `target` names: its root list and its place there. The first,
    /// as the client's lookups take the first match. `None` when this table's lists name no such rows
    /// ([`RowRule::names`](super::rules::RowRule::names)) or none has the key.
    pub fn row_named(
        &self,
        target: labels::Target,
        key: u64,
    ) -> Result<Option<(&'static str, usize)>> {
        let Some(rules) = self.rules else {
            return Ok(None);
        };
        for list in rules.rows {
            let Some((names, key_of)) = list.names else {
                continue;
            };
            if names != target {
                continue;
            }
            let rows = labels::read_rows(&self.doc, list.field, key_of, &[], &[])?;
            if let Some(place) = rows.iter().position(|r| r.key == key) {
                return Ok(Some((list.field, place)));
            }
        }
        Ok(None)
    }

    /// The fields [`Session::set_ref`] writes and their text.
    pub fn ref_values(
        &self,
        row: &[Step],
        column: &str,
        key: u64,
    ) -> Result<Vec<(&'static str, String)>> {
        let schema = self.schema();
        let (object, columns) = match resolve(schema, &self.doc.root, row)? {
            At::Table(t) => {
                let o = schema.object(t.object)?;
                (o.short_name(), self.table_columns(o, &[]))
            }
            At::Bytes(_, Inline::Struct(o)) => {
                (schema.object(o)?.short_name(), self.struct_columns(o, &[]))
            }
            _ => return Err(refuse("that is not a row")),
        };
        let rule = columns
            .iter()
            .find(|c| c.key == column && c.refers.is_some())
            .and_then(|_| self.ref_rule(object, column))
            .ok_or_else(|| refuse(format!("{column} does not hold a reference to pick")))?;
        let list = &row[..row.len().saturating_sub(1)];
        let protected = self.protected_fields(list);
        if let Some(field) = rule.fields.iter().find(|f| protected.contains(f)) {
            return Err(refuse(format!(
                "{field} identifies the row: it is never picked"
            )));
        }
        let values = labels::values_of(rule.formula, key)
            .filter(|v| v.len() == rule.fields.len())
            .ok_or_else(|| {
                refuse(match rule.formula {
                    labels::Formula::MaterialId => {
                        "the game reads an enchant material only as five characters: type x 1000 + id has five for \
                         types 10 to 99 (types 247 to 255 only as a negative number, typed)"
                    }
                    _ => "that reference cannot be written",
                })
            })?;
        Ok(rule
            .fields
            .iter()
            .zip(values)
            .map(|(field, value)| (*field, value.to_string()))
            .collect())
    }

    // ---- TSV export and import (the CSV and TSV files of session/transfer.rs) -------------------------------------

    // ---- rows -------------------------------------------------------------------------------------------------

    /// Inserts a new row at `index` (or the end) of the list at `list`: a copy of `duplicate` when given, else an
    /// empty row shaped like its neighbours. Returns the new row's index.
    pub fn insert_row(
        &mut self,
        list: &[Step],
        index: Option<usize>,
        duplicate: Option<usize>,
    ) -> Result<usize> {
        let (at, edit) = self.insert_edit(list, index, duplicate, None)?;
        self.commit(edit)?;
        Ok(at)
    }

    /// The edit [`Session::insert_row`] commits (the list's insert rules checked, the new row keyed), and the index
    /// the row goes to, without applying it. `like`: the key of the item an empty item is of the type of (the row before
    /// it when `None`).
    fn insert_edit(
        &self,
        list: &[Step],
        index: Option<usize>,
        duplicate: Option<usize>,
        like: Option<u64>,
    ) -> Result<(usize, Edit)> {
        self.insert_keyed(list, index, duplicate, like, None)
    }

    /// [`Session::insert_edit`] with the key, numbers or code `chosen` (free ones) for the new row.
    fn insert_keyed(
        &self,
        list: &[Step],
        index: Option<usize>,
        duplicate: Option<usize>,
        like: Option<u64>,
        chosen: Option<Chosen>,
    ) -> Result<(usize, Edit)> {
        self.require_editable()?;
        self.refuse_locked(list)?;
        let (growable, identity) = self.list_policy(list);
        if !growable {
            return Err(refuse(
                "this list has a fixed length: the client rejects any other",
            ));
        }
        // A new NPC of a kind asked for goes after that kind's NPCs (npcs.rs).
        let npcs = self.npc_list(list);
        let index = match (npcs, like, index, duplicate) {
            (true, Some(like), None, None) => {
                Some(self.npc_row(list, npcs::known_group(like >> 16)?)?)
            }
            _ => index,
        };
        let schema = self.doc.schema.clone();
        let (len, source, element) = {
            let v = match resolve_container(&schema, &self.doc.root, list)? {
                At::Vector(v) => v,
                _ => return Err(refuse("not a list")),
            };
            let len = v.len(self.vector_struct_size(v));
            let source = duplicate.or_else(|| numbers::source_row(len, index));
            let element = match v {
                Vector::Tables(items) => {
                    let object = self.list_object(list)?;
                    let mut t = match source {
                        Some(s) => items
                            .get(s)
                            .cloned()
                            .ok_or_else(|| refuse(format!("row {s} does not exist")))?,
                        None => self.empty_table(object)?,
                    };
                    // A copy of a new row keeps that one's.
                    if t.origin.is_some() {
                        t.made_from = source;
                    }
                    t.copied_from = duplicate.and_then(|at| {
                        let own = || source_key(&self.doc, list, at, self.code_page);
                        t.copied_from.take().or_else(own)
                    });
                    strip_origins(&mut t);
                    if duplicate.is_none() && source.is_some() {
                        self.clear_table(&mut t)?;
                    }
                    Element::Table(t)
                }
                Vector::Structs { object, bytes } => {
                    let size = schema.object(*object)?.bytesize;
                    Element::Bytes(match duplicate {
                        Some(s) => bytes
                            .get(s * size..(s + 1) * size)
                            .ok_or_else(|| refuse("row does not exist"))?
                            .to_vec(),
                        None => vec![0; size],
                    })
                }
                Vector::Scalars { base, bytes } => Element::Bytes(match duplicate {
                    Some(s) => bytes
                        .get(s * base.size()..(s + 1) * base.size())
                        .ok_or_else(|| refuse("row does not exist"))?
                        .to_vec(),
                    None => vec![0; base.size()],
                }),
                Vector::Strings { items, .. } => Element::Str(match duplicate {
                    Some(s) => items
                        .get(s)
                        .cloned()
                        .ok_or_else(|| refuse("row does not exist"))?,
                    None => Vec::new(),
                }),
            };
            (len, source, element)
        };
        let mut element = element;
        let at = match identity {
            Some(Identity::Position | Identity::IdIsPosition { .. }) => {
                if index.is_some_and(|i| i != len) {
                    return Err(refuse(
                        "rows here are numbered by position: a new row goes at the end, or every later row would be renumbered",
                    ));
                }
                len
            }
            _ => index.unwrap_or(match duplicate {
                Some(d) => d + 1,
                None => len,
            }),
        }
        .min(len);
        // A new key or id, the next free one.
        match (identity, &mut element) {
            (
                Some(
                    Identity::UniqueKey { field }
                    | Identity::FirstMatchId { field }
                    | Identity::LastMatchId { field },
                ),
                Element::Table(t),
            ) => {
                let next = match chosen {
                    Some(Chosen::Key(key)) => key,
                    Some(Chosen::Columns(columns)) => columns.last().map_or(0, |(_, n)| *n),
                    _ => match self.new_numbers(list, source, like)? {
                        Some(numbers) => numbers.stored,
                        None => return Err(refuse(format!("{field} holds no number"))),
                    },
                };
                self.set_table_scalar(t, field, next)?;
                if npcs || self.actors(list) {
                    self.shape_npc(t, next)?;
                }
                if self.item_list(list) {
                    self.set_item_ids(t, next)?;
                }
            }
            // The numbers that find a row together: the next of the group of the row it goes after.
            (Some(Identity::Together { .. } | Identity::Free) | None, Element::Table(t)) => {
                let columns = match chosen {
                    Some(Chosen::Columns(columns)) => columns,
                    _ => self
                        .new_numbers(list, source, None)?
                        .map_or_else(Vec::new, Numbers::columns),
                };
                for (field, value) in columns {
                    self.set_table_scalar(t, field, value)?;
                }
            }
            // The row says its place again.
            (Some(Identity::IdIsPosition { .. } | Identity::Position), Element::Table(t)) => {
                if let Some((field, first)) = self.place_column(list) {
                    self.set_table_scalar(t, field, at as u64 + first)?;
                }
            }
            // A new row or a copy must not answer to another's code (the client finds the first match): the next free code
            // like the one of the row it goes after, or none when that has no number in it.
            (Some(Identity::FirstMatchText { field }), Element::Table(t)) => {
                let object = self.schema().object(t.object)?;
                if let Some(fi) = object.field_index(field)
                    && let Some(Value::Vector(Vector::Scalars { bytes, .. })) =
                        t.fields[fi].as_mut()
                {
                    *bytes = match chosen {
                        Some(Chosen::Code(code)) => code,
                        _ => self.next_code(list, field, source)?.unwrap_or_default(),
                    };
                }
                if let Some(id) = self.new_goods_id(list)? {
                    self.set_table_scalar(t, numbers::GOODS_ID, id)?;
                }
            }
            _ => {}
        }
        // Nested rows that repeat the row's id and their own position (a skill group's levels).
        if let (Some(inner), Element::Table(t)) =
            (self.row_rule(list).and_then(|r| r.inner), &mut element)
        {
            self.set_inner_ids(t, &inner, at as u64 + 1)?;
        }
        Ok((
            at,
            Edit::Insert {
                path: list.to_vec(),
                index: at,
                element,
            },
        ))
    }

    /// Removes rows (indices into the list at `list`) as one undo step.
    pub fn remove_rows(&mut self, list: &[Step], rows: &[usize]) -> Result<usize> {
        self.require_editable()?;
        self.refuse_locked(list)?;
        let (growable, identity) = self.list_policy(list);
        if !growable {
            return Err(refuse(
                "this list has a fixed length: the client rejects any other",
            ));
        }
        let mut rows: Vec<usize> = rows.to_vec();
        rows.sort_unstable();
        rows.dedup();
        if let Some(why) = self.npc_gap(list, &rows) {
            return Err(refuse(why));
        }
        let schema = self.doc.schema.clone();
        let len = match resolve_container(&schema, &self.doc.root, list)? {
            At::Vector(v) => v.len(self.vector_struct_size(v)),
            _ => return Err(refuse("not a list")),
        };
        if matches!(
            identity,
            Some(Identity::Position | Identity::IdIsPosition { .. })
        ) {
            let tail_start = len.saturating_sub(rows.len());
            if rows.iter().copied().ne(tail_start..len) {
                return Err(refuse(
                    "rows here are numbered by position: only rows at the end can be removed, or every later row would be renumbered",
                ));
            }
        }
        // Apply in descending index order so earlier indices stay valid.
        let edits = rows.iter().rev().map(|&r| self.remove_edit(list, r));
        let edits = edits.collect::<Result<Vec<_>>>()?;
        let count = edits.len();
        self.commit(Edit::Group(edits))?;
        Ok(count)
    }

    /// Refuses a change of a locked list's rows ([`Identity::Locked`], [`Identity::ShownOnly`]): nothing may be
    /// inserted, removed or moved.
    fn refuse_locked(&self, list: &[Step]) -> Result<()> {
        if let (_, Some(Identity::ShownOnly { why })) = self.list_policy(list) {
            return Err(refuse(format!("these rows are locked: {why}")));
        }
        match self.row_rule(list) {
            Some(rule) if rule.identity == Identity::Locked => Err(refuse(format!(
                "{} keep their count and order: {}",
                rule.field, rule.referenced_by
            ))),
            _ => Ok(()),
        }
    }

    fn vector_struct_size(&self, v: &Vector) -> usize {
        match v {
            Vector::Structs { object, .. } => self
                .schema()
                .objects
                .get(*object)
                .map_or(1, |o| o.bytesize.max(1)),
            _ => 1,
        }
    }

    /// The type and id of `key` in a new item's record and the columns that repeat them.
    fn set_item_ids(&self, t: &mut Table, key: u64) -> Result<()> {
        let (kind, id) = ((key >> 8) as u8, key as u8);
        self.set_table_scalar(t, "record08", kind.into())?;
        self.set_table_scalar(t, "record09", id.into())?;
        let record = self
            .schema()
            .object(t.object)?
            .field_index(item_record::RECORD);
        if let Some(Value::Vector(Vector::Scalars { bytes, .. })) =
            record.and_then(|fi| t.fields[fi].as_mut())
        {
            for (at, byte) in item_record::ids(kind, id) {
                if let Some(b) = bytes.get_mut(at) {
                    *b = byte;
                }
            }
        }
        Ok(())
    }

    /// Field `field` of every row of the list of tables at `list` (an absent one is 0).
    fn scalars_of(&self, list: &[Step], field: &str) -> Result<Vec<u64>> {
        let schema = self.schema();
        let At::Vector(Vector::Tables(items)) = resolve_container(schema, &self.doc.root, list)?
        else {
            return Err(refuse("not a list of tables"));
        };
        let fi = schema
            .object(self.list_object(list)?)?
            .field_index(field)
            .ok_or_else(|| refuse(format!("no field {field}")))?;
        let value = |t: &Table| match &t.fields[fi] {
            Some(Value::Scalar(s)) => s.as_u64().unwrap_or(0),
            _ => 0,
        };
        Ok(items.iter().map(value).collect())
    }

    /// The id and level each nested row of `inner.list` must hold for a row whose id is `id`.
    fn inner_expected(inner: &super::rules::InnerIds, id: u64, k: usize) -> (u64, u64) {
        let level = match (k, inner.first_level) {
            (0, Some(first)) => first,
            _ => k as u64 + 1,
        };
        (id, level)
    }

    /// Sets the id and level of every nested row of `inner.list` in `t` for a row whose id is `id`.
    fn set_inner_ids(&self, t: &mut Table, inner: &super::rules::InnerIds, id: u64) -> Result<()> {
        let schema = self.doc.schema.clone();
        let object = schema.object(t.object)?;
        let Some(fi) = object.field_index(inner.list) else {
            return Ok(());
        };
        if let Some(Value::Vector(Vector::Tables(rows))) = t.fields[fi].as_mut() {
            for (k, row) in rows.iter_mut().enumerate() {
                let (row_id, level) = Self::inner_expected(inner, id, k);
                self.set_table_scalar(row, inner.id, row_id)?;
                self.set_table_scalar(row, inner.level, level)?;
            }
        }
        Ok(())
    }

    fn set_table_scalar(&self, t: &mut Table, field: &str, value: u64) -> Result<()> {
        let object = self.schema().object(t.object)?;
        let fi = object
            .field_index(field)
            .ok_or_else(|| refuse(format!("no field {field}")))?;
        let base = object.fields[fi].ty.base;
        t.fields[fi] = if value == 0 {
            None
        } else {
            Some(Value::Scalar(Scalar::new(base, value)))
        };
        Ok(())
    }

    /// Resets a copied row: scalars to their defaults, text emptied, variable lists emptied, fixed-length vectors
    /// zeroed at their length, nested tables cleared the same way.
    fn clear_table(&self, t: &mut Table) -> Result<()> {
        let schema = self.doc.schema.clone();
        let object = schema.object(t.object)?;
        for (fi, slot) in t.fields.iter_mut().enumerate() {
            let field = &object.fields[fi];
            let rule = self.field_kind(object, field);
            match slot {
                None => {}
                Some(Value::Scalar(_)) => *slot = None,
                Some(Value::String(s)) => s.clear(),
                Some(Value::Struct(b)) => b.iter_mut().for_each(|x| *x = 0),
                Some(Value::Table(sub)) => self.clear_table(sub)?,
                Some(Value::Vector(v)) => match (v, rule) {
                    (
                        v,
                        Some(FieldKind::Variable | FieldKind::CodePageText | FieldKind::Utf8Text),
                    ) => clear_vector(v),
                    (Vector::Scalars { bytes, .. } | Vector::Structs { bytes, .. }, _) => {
                        bytes.iter_mut().for_each(|x| *x = 0)
                    }
                    (Vector::Strings { items, .. }, _) => items.iter_mut().for_each(Vec::clear),
                    (Vector::Tables(items), _) => {
                        for sub in items {
                            self.clear_table(sub)?;
                        }
                    }
                },
            }
        }
        Ok(())
    }

    /// An empty row built from the schema and the rules (for an empty list).
    fn empty_table(&self, object_index: usize) -> Result<Table> {
        let schema = self.doc.schema.clone();
        let object = schema.object(object_index)?;
        let mut t = Table::new(object_index, object.fields.len());
        for (fi, field) in object.fields.iter().enumerate() {
            if field.deprecated {
                continue;
            }
            let rule = self.field_kind(object, field);
            t.fields[fi] = match (field.ty.base, rule) {
                (BaseType::String, _) => Some(Value::String(Vec::new())),
                (BaseType::Vector, Some(FieldKind::Fixed(n))) => {
                    Some(Value::Vector(match field.ty.element {
                        BaseType::Obj => {
                            let sub_index =
                                usize::try_from(field.ty.index).map_err(|_| refuse("bad index"))?;
                            let sub = schema.object(sub_index)?;
                            if sub.is_struct {
                                Vector::Structs {
                                    object: sub_index,
                                    bytes: vec![0; n * sub.bytesize],
                                }
                            } else {
                                Vector::Tables(
                                    (0..n)
                                        .map(|_| self.empty_table(sub_index))
                                        .collect::<Result<_>>()?,
                                )
                            }
                        }
                        BaseType::String => Vector::Strings {
                            items: vec![Vec::new(); n],
                            at: Vec::new(),
                        },
                        e => Vector::Scalars {
                            base: e,
                            bytes: vec![0; n * e.size()],
                        },
                    }))
                }
                (BaseType::Vector, Some(_)) => Some(Value::Vector(match field.ty.element {
                    BaseType::Obj => {
                        let sub_index =
                            usize::try_from(field.ty.index).map_err(|_| refuse("bad index"))?;
                        if schema.object(sub_index)?.is_struct {
                            Vector::Structs {
                                object: sub_index,
                                bytes: Vec::new(),
                            }
                        } else {
                            Vector::Tables(Vec::new())
                        }
                    }
                    BaseType::String => Vector::Strings {
                        items: Vec::new(),
                        at: Vec::new(),
                    },
                    e => Vector::Scalars {
                        base: e,
                        bytes: Vec::new(),
                    },
                })),
                (BaseType::Obj, _) => {
                    let sub_index =
                        usize::try_from(field.ty.index).map_err(|_| refuse("bad index"))?;
                    let sub = schema.object(sub_index)?;
                    if sub.is_struct {
                        Some(Value::Struct(vec![0; sub.bytesize]))
                    } else {
                        Some(Value::Table(self.empty_table(sub_index)?))
                    }
                }
                _ => None,
            };
        }
        Ok(t)
    }

    // ---- validation and saving --------------------------------------------------------------------------------

    /// Checks the document against the rules: errors block saving.
    pub fn validate(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let Some(rules) = self.rules else {
            return issues;
        };
        let schema = self.schema();
        // Fixed lengths and text everywhere in the tree.
        walk(schema, &self.doc.root, &mut Vec::new(), &mut |path, t| {
            let Ok(object) = schema.object(t.object) else {
                return;
            };
            for (fi, field) in object.fields.iter().enumerate() {
                let Some(rule) = rules.field(object.short_name(), &field.name) else {
                    continue;
                };
                let mut p = path.to_vec();
                p.push(Step::Field(field.name.clone()));
                match (&t.fields[fi], rule.kind) {
                    (Some(Value::Vector(v)), FieldKind::Fixed(n)) => {
                        let len = v.len(self.vector_struct_size(v));
                        if len != n {
                            issues.push(Issue {
                                severity: "error",
                                message: format!(
                                    "{} has {len} values; the client needs exactly {n}",
                                    field.name
                                ),
                                path: p,
                            });
                        }
                    }
                    (None, FieldKind::Fixed(n)) => {
                        issues.push(Issue {
                            severity: "error",
                            message: format!(
                                "{} is missing; the client needs {n} values",
                                field.name
                            ),
                            path: p,
                        });
                    }
                    (Some(Value::String(s)), FieldKind::Utf8Text)
                        if std::str::from_utf8(s).is_err() =>
                    {
                        issues.push(Issue {
                            severity: "error",
                            message: format!(
                                "{} is not valid UTF-8; the client rejects the table",
                                field.name
                            ),
                            path: p,
                        });
                    }
                    _ => {}
                }
            }
        });
        // Row identities.
        for rows in rules.rows {
            let list = vec![Step::Field(rows.field.to_owned())];
            let Ok(At::Vector(Vector::Tables(items))) =
                resolve_container(schema, &self.doc.root, &list)
            else {
                continue;
            };
            let id_of = |t: &Table, field: &str| -> u64 {
                schema
                    .object(t.object)
                    .ok()
                    .and_then(|o| o.field_index(field))
                    .and_then(|fi| match &t.fields[fi] {
                        Some(Value::Scalar(s)) => s.as_u64(),
                        _ => Some(0),
                    })
                    .unwrap_or(0)
            };
            match rows.identity {
                Identity::UniqueKey { field }
                | Identity::FirstMatchId { field }
                | Identity::LastMatchId { field } => {
                    let unique = matches!(rows.identity, Identity::UniqueKey { .. });
                    let last = matches!(rows.identity, Identity::LastMatchId { .. });
                    let mut seen: std::collections::HashMap<u64, usize> =
                        std::collections::HashMap::new();
                    for (i, t) in items.iter().enumerate() {
                        let v = id_of(t, field);
                        if let Some(&first) = seen.get(&v) {
                            issues.push(Issue {
                                severity: if unique { "error" } else { "warning" },
                                message: if rules.schema_id == "MONX" {
                                    format!("monster {v} is in rows {first} and {i}: give one of them another number")
                                } else if unique {
                                    format!("{}: {field} {v} is used by rows {first} and {i}; the client rejects the table", rows.field)
                                } else {
                                    format!("{}: {field} {v} is used by rows {first} and {i}; the client only finds row {}", rows.field, if last { i } else { first })
                                },
                                path: at_field(rows.field, i, field),
                            });
                        } else {
                            seen.insert(v, i);
                        }
                    }
                }
                Identity::IdIsPosition { field } => {
                    for (i, t) in items.iter().enumerate() {
                        let v = id_of(t, field);
                        if v != i as u64 + 1 {
                            issues.push(Issue {
                                severity: "warning",
                                message: format!(
                                    "{} row {i} has {field} {v}; the client looks for {field} {} there, so this row is unreachable",
                                    rows.field,
                                    i + 1
                                ),
                                path: at_field(rows.field, i, field),
                            });
                        }
                    }
                }
                Identity::FirstMatchText { field } => {
                    let mut seen: std::collections::HashMap<Vec<u8>, usize> =
                        std::collections::HashMap::new();
                    // As a new row's code is judged (`Session::pasted`).
                    let mut folded: std::collections::HashMap<Vec<u8>, usize> =
                        std::collections::HashMap::new();
                    for (i, t) in items.iter().enumerate() {
                        let value = schema
                            .object(t.object)
                            .ok()
                            .and_then(|o| o.field_index(field))
                            .and_then(|fi| match &t.fields[fi] {
                                Some(Value::Vector(Vector::Scalars { bytes, .. })) => {
                                    Some(bytes.clone())
                                }
                                _ => None,
                            })
                            .unwrap_or_default();
                        let path = at_field(rows.field, i, field);
                        let shown = show_codepage(&value, self.code_page);
                        if value.is_empty() {
                            issues.push(Issue {
                                severity: "warning",
                                message: format!(
                                    "{} row {i} has no {field}; the client can never find it",
                                    rows.field
                                ),
                                path,
                            });
                        } else if let Some(&first) = seen.get(&value) {
                            issues.push(Issue {
                                severity: "warning",
                                message: format!(
                                    "{}: {field} {shown} is used by rows {first} and {i}; the client only finds row {first}",
                                    rows.field
                                ),
                                path,
                            });
                        } else {
                            let same = value.to_ascii_lowercase();
                            let first = *folded.entry(same).or_insert(i);
                            if first != i && rules.schema_id == "CASH" {
                                let of = seen.iter().find(|(_, row)| **row == first);
                                let other = of.map_or_else(String::new, |(code, _)| {
                                    show_codepage(code, self.code_page)
                                });
                                issues.push(Issue {
                                    severity: "warning",
                                    message: format!(
                                        "{}: {field} {shown} (row {i}) and {other} (row {first}) differ only in capitals; the portal reads both as one",
                                        rows.field
                                    ),
                                    path,
                                });
                            }
                            seen.insert(value, i);
                        }
                    }
                }
                Identity::Together { fields } => {
                    let mut seen = std::collections::HashMap::new();
                    for (i, t) in items.iter().enumerate() {
                        let key: Vec<u64> = fields.iter().map(|f| id_of(t, f)).collect();
                        if let Some(first) = seen.insert(key, i) {
                            issues.push(Issue {
                                severity: "error",
                                message: format!(
                                    "rows {first} and {i} have the same {}: change one",
                                    fields.join(", ")
                                ),
                                path: vec![Step::Field(rows.field.to_owned()), Step::Index(i)],
                            });
                        }
                    }
                }
                Identity::Position
                | Identity::Locked
                | Identity::Free
                | Identity::ShownOnly { .. } => {}
            }
            // Nested rows must repeat the row's id and their own level.
            if let Some(inner) = rows.inner {
                for (i, t) in items.iter().enumerate() {
                    let Ok(object) = schema.object(t.object) else {
                        continue;
                    };
                    let Some(fi) = object.field_index(inner.list) else {
                        continue;
                    };
                    let Some(Value::Vector(Vector::Tables(nested))) = &t.fields[fi] else {
                        continue;
                    };
                    let wrong = nested.iter().enumerate().find(|(k, row)| {
                        let (id, level) = Self::inner_expected(&inner, i as u64 + 1, *k);
                        id_of(row, inner.id) != id || id_of(row, inner.level) != level
                    });
                    if let Some((k, row)) = wrong {
                        let (id, level) = Self::inner_expected(&inner, i as u64 + 1, k);
                        issues.push(Issue {
                            severity: "warning",
                            message: format!(
                                "{} row {i}, {} {k}: {} {} and {} {} (the client expects {id} and {level}; buffs and effects are keyed on them)",
                                rows.field,
                                inner.list,
                                inner.id,
                                id_of(row, inner.id),
                                inner.level,
                                id_of(row, inner.level)
                            ),
                            path: vec![
                                Step::Field(rows.field.to_owned()),
                                Step::Index(i),
                                Step::Field(inner.list.to_owned()),
                                Step::Index(k),
                            ],
                        });
                    }
                }
            }
        }
        // Kill status: every country keeps at least one level (reads the last one).
        if rules.schema_id == "KILL" {
            walk(schema, &self.doc.root, &mut Vec::new(), &mut |path, t| {
                let Ok(object) = schema.object(t.object) else {
                    return;
                };
                if object.short_name() != "KillStatusCountry" {
                    return;
                }
                let empty = object
                    .field_index("levels")
                    .map(|fi| match &t.fields[fi] {
                        None => true,
                        Some(Value::Vector(Vector::Tables(v))) => v.is_empty(),
                        _ => false,
                    })
                    .unwrap_or(false);
                if empty {
                    issues.push(Issue {
                        severity: "error",
                        message: "a country has no levels; the client reads the last level of each country".to_owned(),
                        path: path.to_vec(),
                    });
                }
            });
        }
        // The root's deeper rules (the world tables: the client's decoder, ValidateWorldFile and the scene loader).
        if let Some(semantic) = rules.semantic {
            issues.extend(semantic(&self.doc, self.entry_name.as_deref()));
        }
        issues
    }

    /// Refuses a table with errors ([`Session::validate`]).
    pub fn require_valid(&self) -> Result<()> {
        let errors: Vec<String> = self
            .validate()
            .into_iter()
            .filter(|i| i.severity == "error")
            .map(|i| i.message)
            .collect();
        if errors.is_empty() {
            return Ok(());
        }
        Err(refuse(format!(
            "the table cannot be saved: {}",
            errors.join("; ")
        )))
    }

    /// The file to save: validated, with key-identified rows in ascending key order (the client's encoder iterates
    /// a `std::map`), encoded in the source layout and decoded again to check it holds exactly the edited values.
    pub fn save_bytes(&self, layouts: &LayoutStore) -> Result<Vec<u8>> {
        self.require_editable()?;
        self.require_valid()?;
        save_doc(self.rules, self.doc.clone(), layouts)
    }

    /// [`Session::save_bytes`] of a session needed no more (a [`Session::for_save`] copy): its document is encoded
    /// without another copy.
    pub fn into_save_bytes(self, layouts: &LayoutStore) -> Result<Vec<u8>> {
        self.require_editable()?;
        self.require_valid()?;
        save_doc(self.rules, self.doc, layouts)
    }
}

/// [`Session::save_bytes`] of `doc`, the document of a session with `rules`.
fn save_doc(
    rules: Option<&'static RootRules>,
    mut doc: TableDocument,
    layouts: &LayoutStore,
) -> Result<Vec<u8>> {
    if doc.layout_id == LAYOUT && !doc.schema.columns.is_empty() {
        // The file's own columns are in no other store of the built-in layout.
        layouts.insert(LAYOUT, Schema::clone(&doc.schema));
    }
    for rows in rules.map_or(&[][..], |r| r.rows) {
        let Identity::UniqueKey { field } = rows.identity else {
            continue;
        };
        let schema = doc.schema.clone();
        if let Ok(AtMut::Slot(t, i)) = resolve_mut(
            &schema,
            &mut doc.root,
            &[Step::Field(rows.field.to_owned())],
        ) && let Some(Value::Vector(Vector::Tables(items))) = t.fields[i].as_mut()
        {
            let key_of = |t: &Table| -> u64 {
                schema
                    .object(t.object)
                    .ok()
                    .and_then(|o| o.field_index(field))
                    .and_then(|fi| match &t.fields[fi] {
                        Some(Value::Scalar(s)) => s.as_u64(),
                        _ => Some(0),
                    })
                    .unwrap_or(0)
            };
            // Stable: rows with equal keys cannot occur (validation refused them).
            items.sort_by_key(key_of);
        }
    }
    doc.encode_verified_with(layouts, rules.map_or(&[][..], |r| r.recipes))
}

fn escape_tsv(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn unescape_tsv(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn default_bits(field: &Field) -> u64 {
    match field.ty.base {
        BaseType::Float => u64::from((field.default_real as f32).to_bits()),
        BaseType::Double => field.default_real.to_bits(),
        _ => field.default_integer as u64,
    }
}

fn clear_vector(v: &mut Vector) {
    match v {
        Vector::Scalars { bytes, .. } | Vector::Structs { bytes, .. } => bytes.clear(),
        Vector::Strings { items, at } => {
            items.clear();
            at.clear();
        }
        Vector::Tables(items) => items.clear(),
    }
}

fn strip_origins(t: &mut Table) {
    t.origin = None;
    for v in t.fields.iter_mut().flatten() {
        match v {
            Value::Table(sub) => strip_origins(sub),
            Value::Vector(Vector::Tables(items)) => items.iter_mut().for_each(strip_origins),
            Value::Vector(Vector::Strings { at, .. }) => at.clear(),
            _ => {}
        }
    }
}

/// Where a problem with the number or code of row `row` of `list` is: the row's own `field`, which the grid stands on.
fn at_field(list: &str, row: usize, field: &str) -> Path {
    vec![
        Step::Field(list.to_owned()),
        Step::Index(row),
        Step::Field(field.to_owned()),
    ]
}

fn walk(schema: &Schema, t: &Table, path: &mut Path, f: &mut dyn FnMut(&[Step], &Table)) {
    f(path, t);
    let Ok(object) = schema.object(t.object) else {
        return;
    };
    for (fi, value) in t.fields.iter().enumerate() {
        let name = object.fields[fi].name.clone();
        match value {
            Some(Value::Table(sub)) => {
                path.push(Step::Field(name));
                walk(schema, sub, path, f);
                path.pop();
            }
            Some(Value::Vector(Vector::Tables(items))) => {
                path.push(Step::Field(name));
                for (i, sub) in items.iter().enumerate() {
                    path.push(Step::Index(i));
                    walk(schema, sub, path, f);
                    path.pop();
                }
                path.pop();
            }
            _ => {}
        }
    }
}

fn vector_mut<'a>(schema: &Schema, root: &'a mut Table, path: &[Step]) -> Result<&'a mut Vector> {
    match resolve_mut(schema, root, path)? {
        AtMut::Vector(v) => Ok(v),
        AtMut::Slot(t, i) => match t.fields[i].as_mut() {
            Some(Value::Vector(v)) => Ok(v),
            _ => Err(refuse("not a list")),
        },
        _ => Err(refuse("not a list")),
    }
}

fn element_at(schema: &Schema, v: &Vector, i: usize) -> Result<Element> {
    Ok(match v {
        Vector::Tables(items) => Element::Table(
            items
                .get(i)
                .cloned()
                .ok_or_else(|| refuse("row does not exist"))?,
        ),
        Vector::Structs { object, bytes } => {
            let size = schema.object(*object)?.bytesize;
            Element::Bytes(
                bytes
                    .get(i * size..(i + 1) * size)
                    .ok_or_else(|| refuse("row does not exist"))?
                    .to_vec(),
            )
        }
        Vector::Scalars { base, bytes } => Element::Bytes(
            bytes
                .get(i * base.size()..(i + 1) * base.size())
                .ok_or_else(|| refuse("row does not exist"))?
                .to_vec(),
        ),
        Vector::Strings { items, .. } => Element::Str(
            items
                .get(i)
                .cloned()
                .ok_or_else(|| refuse("row does not exist"))?,
        ),
    })
}

fn insert_element(schema: &Schema, v: &mut Vector, index: usize, element: Element) -> Result<()> {
    match (v, element) {
        (Vector::Tables(items), Element::Table(t)) => {
            if index > items.len() {
                return Err(refuse("insert past the end"));
            }
            items.insert(index, t);
        }
        (Vector::Structs { object, bytes }, Element::Bytes(b)) => {
            let size = schema.object(*object)?.bytesize;
            splice_bytes(bytes, index * size, &b, size)?;
        }
        (Vector::Scalars { base, bytes }, Element::Bytes(b)) => {
            let size = base.size();
            splice_bytes(bytes, index * size, &b, size)?;
        }
        (Vector::Strings { items, at }, Element::Str(s)) => {
            if index > items.len() {
                return Err(refuse("insert past the end"));
            }
            items.insert(index, s);
            if !at.is_empty() {
                at.insert(index.min(at.len()), 0);
            }
        }
        _ => return Err(refuse("element does not match the list")),
    }
    Ok(())
}

fn splice_bytes(bytes: &mut Vec<u8>, at: usize, b: &[u8], size: usize) -> Result<()> {
    if b.len() != size || at > bytes.len() {
        return Err(refuse("element does not fit the list"));
    }
    bytes.splice(at..at, b.iter().copied());
    Ok(())
}

fn remove_element(schema: &Schema, v: &mut Vector, index: usize) -> Result<()> {
    match v {
        Vector::Tables(items) => {
            if index >= items.len() {
                return Err(refuse("row does not exist"));
            }
            items.remove(index);
        }
        Vector::Structs { object, bytes } => {
            let size = schema.object(*object)?.bytesize;
            if (index + 1) * size > bytes.len() {
                return Err(refuse("row does not exist"));
            }
            bytes.drain(index * size..(index + 1) * size);
        }
        Vector::Scalars { base, bytes } => {
            let size = base.size();
            if (index + 1) * size > bytes.len() {
                return Err(refuse("row does not exist"));
            }
            bytes.drain(index * size..(index + 1) * size);
        }
        Vector::Strings { items, at } => {
            if index >= items.len() {
                return Err(refuse("row does not exist"));
            }
            items.remove(index);
            if index < at.len() {
                at.remove(index);
            }
        }
    }
    Ok(())
}

/// The id of a row that is found by its place and stores none, a column of its own: its name and note.
fn place_of(object: &Object) -> Option<(&'static str, &'static str)> {
    let (name, note) = match object.short_name() {
        "Monster" | "MonsterNameplate" => (
            "mob_id",
            "the server's MobID: the monster's place in the table, so it cannot be changed",
        ),
        "ModelRecord" | "MappingEntry" => (
            "model_id",
            "the number the other tables' model column names: the row's place, so it cannot be changed",
        ),
        _ => return None,
    };
    object.field_index(name).is_none().then_some((name, note))
}

/// A column of a list of tables: the row's place, a field, part of an item's key, a value of an item's record that has
/// no field, or a value inside the row ([`inside`]).
#[derive(Clone, Copy)]
enum Shown {
    Place((&'static str, &'static str)),
    Field(usize),
    KeyPart(&'static item_record::KeyPart),
    Stat(&'static item_record::Stat),
    Inside(inside::Inside),
}

/// The columns of `object`'s rows in order: an item's type and id come before its key, and its record values after its
/// HP, SP and MP; the values inside a list after that list.
fn shown_fields<'a>(schema: &'a Schema, object: &'a Object) -> impl Iterator<Item = Shown> + 'a {
    let fields = object.declared.iter().copied();
    let place = place_of(object).map(Shown::Place).into_iter();
    let fields = fields
        .filter(|&fi| !object.fields[fi].deprecated)
        .flat_map(move |fi| {
            let here = object.fields[fi].name == "restore";
            let stats = here.then(|| item_record::stats(object).map(Shown::Stat));
            let key = object.fields[fi].name == item_record::KEY;
            let parts = key.then(|| item_record::key_parts(object).map(Shown::KeyPart));
            let field = std::iter::once(Shown::Field(fi));
            let before = parts.into_iter().flatten();
            let inner = inside::after(schema, object, fi);
            before
                .chain(field)
                .chain(stats.into_iter().flatten())
                .chain(inner)
        });
    place.chain(fields)
}

/// A cell's text as a sort compares it, read once per row: numerically when both are numbers, else ignoring case.
///
/// A total order (the standard sort may panic on one that is not): numbers first by value, then text by its lower
/// case and then its exact form. NaN counts as text.
enum SortText {
    Number(f64),
    Text { lower: String, exact: String },
}

impl SortText {
    fn of(text: String) -> Self {
        match text.parse::<f64>() {
            Ok(v) if !v.is_nan() => Self::Number(v),
            _ => Self::Text {
                lower: text.to_lowercase(),
                exact: text,
            },
        }
    }

    fn compare(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering::{Greater, Less};
        match (self, other) {
            (Self::Number(x), Self::Number(y)) => x.total_cmp(y),
            (Self::Number(_), Self::Text { .. }) => Less,
            (Self::Text { .. }, Self::Number(_)) => Greater,
            (Self::Text { lower: a, exact: x }, Self::Text { lower: b, exact: y }) => {
                a.cmp(b).then_with(|| x.cmp(y))
            }
        }
    }
}

/// What a bare filter word finds a row by ([`Filter::matches_words`]): its number, its name, its cells' texts and the names
/// their labels show (but those of the columns in `unnamed`), lowercased and each after a NUL, which no word holds.
fn search_text(row: &RowView, unnamed: &[usize]) -> String {
    let names = (row.cells.iter().enumerate())
        .filter(|(ci, _)| !unnamed.contains(ci))
        .filter_map(|(_, c)| label_names(c));
    let parts = std::iter::once(row.label.as_str())
        .chain(row.name.as_deref())
        .chain(row.cells.iter().map(|c| c.text.as_str()))
        .chain(names);
    let mut text = String::new();
    for part in parts {
        text.push('\0');
        text.push_str(&part.to_lowercase());
    }
    text
}

/// The names a cell's label shows: none when the label is only the word for a missing or sentinel id.
fn label_names(cell: &CellView) -> Option<&str> {
    let label = cell.label.as_deref()?;
    let status = matches!(
        cell.label_state,
        Some(LabelState::Unresolved | LabelState::Sentinel)
    ) && matches!(label, labels::NO_ROW_LABEL | labels::NONE_LABEL);
    (!status).then_some(label)
}

/// The trimmed, non-empty parts of a filter, split at each `separator` outside double quotes.
fn split_parts<'a>(input: &'a str, separator: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let (mut start, mut quoted) = (0, false);
    for (i, ch) in input.char_indices() {
        if ch == '"' {
            quoted = !quoted;
        } else if !quoted && i >= start && input[i..].starts_with(separator) {
            parts.push(&input[start..i]);
            start = i + separator.len();
        }
    }
    parts.push(&input[start..]);
    parts
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect()
}

/// `"text"` is its text (`""` inside is one `"`); anything else is as written.
fn unquote(s: &str) -> String {
    match s.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        Some(inner) => inner.replace("\"\"", "\""),
        None => s.to_owned(),
    }
}

/// What a condition compares: a column, or a number inside one (`jobs[2]`, `levels[0].level`).
enum Left {
    Column(usize),
    Inside(Path),
    /// Every column whose name has a number where the filter has `#` (`grade#`: `grade1` to `grade9`).
    Each(Vec<usize>),
}

impl Left {
    /// `text` as a column key (any case), or as a path that starts at one: names joined by dots, `[n]` after a list.
    fn parse(text: &str, columns: &[ColumnView]) -> Option<Self> {
        let column = |name: &str| {
            columns
                .iter()
                .position(|c| c.key.eq_ignore_ascii_case(name))
        };
        if let Some(ci) = column(text) {
            return Some(Self::Column(ci));
        }
        if let Some((before, after)) = text.split_once('#') {
            let numbered = |key: &str| {
                let key = key.to_lowercase();
                let rest = key.strip_prefix(&before.to_lowercase())?;
                let number = rest.strip_suffix(&after.to_lowercase())?;
                (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(())
            };
            let each: Vec<usize> = (0..columns.len())
                .filter(|&c| numbered(&columns[c].key).is_some())
                .collect();
            return (!each.is_empty()).then_some(Self::Each(each));
        }
        let mut path = Vec::new();
        for part in text.split('.') {
            let (name, indexes) = part
                .split_once('[')
                .map_or((part, None), |(n, i)| (n, Some(i)));
            path.push(Step::Field(match path.is_empty() {
                true => columns[column(name)?].key.clone(),
                false => name.to_owned(),
            }));
            for index in indexes.into_iter().flat_map(|i| i.split('[')) {
                path.push(Step::Index(index.strip_suffix(']')?.parse().ok()?));
            }
        }
        (path.len() > 1).then_some(Self::Inside(path))
    }
}

/// The text of the number at `path` in `table`; `None` when there is none.
fn number_at(schema: &Schema, table: &Table, path: &[Step]) -> Option<String> {
    let scalar = match resolve(schema, table, path).ok()? {
        At::Slot(t, i) => {
            let field = &schema.object(t.object).ok()?.fields[i];
            match &t.fields[i] {
                Some(Value::Scalar(s)) => *s,
                None if field.ty.base.is_scalar() => {
                    Scalar::new(field.ty.base, default_bits(field))
                }
                _ => return None,
            }
        }
        At::Bytes(b, Inline::Scalar(base)) => Scalar::from_le(base, b),
        At::Element(Vector::Scalars { base, bytes }, i) => {
            Scalar::from_le(*base, bytes.get(i * base.size()..(i + 1) * base.size())?)
        }
        _ => return None,
    };
    Some(show_scalar(scalar))
}

/// The ranges of `5|20..30`; `None` when that is not what `text` is.
fn ranges(text: &str) -> Option<Vec<std::ops::RangeInclusive<f64>>> {
    let number = |s: &str| s.trim().parse::<f64>().ok();
    text.split('|')
        .map(|range| {
            let (from, to) = range.split_once("..").unwrap_or((range, range));
            Some(number(from)?..=number(to)?)
        })
        .collect()
}

struct Condition {
    left: Left,
    op: &'static str,
    value: String,
    /// Of `@`.
    ranges: Vec<std::ops::RangeInclusive<f64>>,
}

struct Filter {
    /// Each word, with the conditions that may hold in its place (`*~word || key@5`).
    text: Vec<(String, Vec<Condition>)>,
    /// Every entry must hold: one of its conditions does.
    conditions: Vec<Vec<Condition>>,
    /// Every part written with `&&` or brackets must hold (`session/expr.rs`).
    exprs: Vec<expr::Expr>,
    /// The part [`EDITED`]: only rows that hold a change since the table was last saved
    /// ([`Session::changed_rows`]). Where it stands in the text, as [`FilterProblem`] counts it.
    edited: Option<(usize, usize)>,
    problems: Vec<FilterProblem>,
}

/// Whether [`EDITED`] is a side of `||` or `&&` in `part`, or stands in brackets there: outside quotes, with nothing
/// else on that side. (Alone it is the part itself, which the caller has taken already.)
fn edited_side(part: &str) -> bool {
    let bare = |side: &str| {
        side.trim_matches(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '!'))
            .eq_ignore_ascii_case(EDITED)
    };
    split_parts(part, "||")
        .into_iter()
        .flat_map(|side| split_parts(side, "&&"))
        .any(bare)
}

/// The filter part that leaves only the rows holding a change since the last save. A colon opens no column key and
/// no number, so until now the part was a plain word that found nothing but a cell with that very text.
pub const EDITED: &str = ":edited";

impl Filter {
    /// The filter grammar (the chip writer in `src/features/table/filters.ts` emits it). The input splits at commas
    /// outside double quotes into trimmed parts, and every part must hold. A part is a condition `col op value` when
    /// an operator splits it with a column key on its left, or a number inside a column ([`Left::parse`]); operators
    /// are tried in the order `!~ <= >= != ^= ~ = < > @`, each at its first occurrence: `=` and `!=` compare as numbers
    /// when both sides are numbers and as text otherwise, `< <= > >=` hold only for numbers, `~` contains, `!~` does not
    /// contain, `^=` starts with and `@` is in one of the ranges (`5|20..30`). Where the row has no such number no
    /// condition holds. `grade# = 5` holds when one of `grade1`, `grade2`, … does, `grade# != 5` when all do. `a=1 || b=2` holds
    /// when one of its conditions does; with a side that is no condition it is one part like any other, never only some
    /// of its sides. `*~word` is the plain text `word`, which as the first side may stand beside conditions
    /// (`*~"ring" || key@5632..5887`). Anything else is plain text, as `Filter::matches_words` says. A value or a plain-text part may be
    /// double-quoted to hold commas (`""` inside is one `"`); every comparison ignores case.
    ///
    /// The part `:edited` (any case) holds for the rows that hold a change since the table was last saved
    /// ([`Session::changed_rows`]): it stands beside the other parts like any of them, and is no side of a `||`.
    ///
    /// A part with `&&` outside quotes, or one that opens with a bracket, is first read as an expression over such
    /// conditions: `Level>=60 && (Country=0 || Country=2)`, `!(grade=0)` (`session/expr.rs`). When it is one, it must
    /// hold. When none of its leaves is a condition it is plain text as before. When some are and it still does not
    /// read, the place and the reason are kept in `problems` and the part is read as before.
    fn parse(input: &str, columns: &[ColumnView]) -> Self {
        let mut f = Filter {
            text: Vec::new(),
            conditions: Vec::new(),
            exprs: Vec::new(),
            edited: None,
            problems: Vec::new(),
        };
        // `part` is a slice of `input`: where it starts and ends there, in UTF-16 units.
        let place = |part: &str| {
            let at = part.as_ptr() as usize - input.as_ptr() as usize;
            let units = |byte: usize| input[..byte].encode_utf16().count();
            (units(at), units(at + part.len()))
        };
        let condition = |part: &str| -> Option<Condition> {
            expr::SIGNS.into_iter().find_map(|op| {
                let (left, value) = part.split_once(op)?;
                let left = Left::parse(left.trim(), columns)?;
                let value = unquote(value.trim()).to_lowercase();
                let ranges = if op == "@" {
                    ranges(&value)?
                } else {
                    Vec::new()
                };
                Some(Condition {
                    left,
                    op,
                    value,
                    ranges,
                })
            })
        };
        for part in split_parts(input, ",") {
            if part.eq_ignore_ascii_case(EDITED) {
                f.edited = Some(place(part));
                continue;
            }
            // As a side of `||` or `&&`, or in brackets, it is the plain text it always was, which finds no row: said,
            // since it was meant as the part.
            if edited_side(part) {
                let (from, to) = place(part);
                f.problems.push(FilterProblem {
                    from,
                    to,
                    message: format!(
                        "{EDITED} stands as a part of its own, between commas: here it is read as plain text"
                    ),
                });
            }
            if expr::looks_like(part) {
                match expr::parse(part, &condition, columns) {
                    expr::Parsed::Expr(e) => {
                        f.exprs.push(e);
                        continue;
                    }
                    expr::Parsed::Problem(p) => {
                        // `part` is a slice of `input`: where it starts there.
                        let at = part.as_ptr() as usize - input.as_ptr() as usize;
                        let units = |byte: usize| input[..at + byte].encode_utf16().count();
                        f.problems.push(FilterProblem {
                            from: units(p.from),
                            to: units(p.to),
                            message: p.message,
                        });
                    }
                    expr::Parsed::Plain => {}
                }
            }
            let mut sides = split_parts(part, "||").into_iter();
            if let Some(word) = part.strip_prefix("*~").and(sides.next()) {
                let word = unquote(word[2..].trim()).to_lowercase();
                let others = sides.clone().map(condition).collect::<Option<Vec<_>>>();
                if let Some(others) = others.filter(|_| !word.is_empty()) {
                    f.text.push((word, others));
                    continue;
                }
            }
            let sides = split_parts(part, "||").into_iter().map(condition);
            let any = sides
                .collect::<Option<Vec<_>>>()
                .filter(|any| !any.is_empty());
            if let Some(any) = any.or_else(|| condition(part).map(|one| vec![one])) {
                f.conditions.push(any);
                continue;
            }
            let word = unquote(part).to_lowercase();
            if !word.is_empty() {
                f.text.push((word, Vec::new()));
            }
        }
        f
    }

    fn is_empty(&self) -> bool {
        self.text.is_empty()
            && self.conditions.is_empty()
            && self.exprs.is_empty()
            && self.edited.is_none()
    }

    /// Plain text matches the row number, the row's name, any cell's text or the names a cell's label shows (a label
    /// that is only "no row" or "none" names nothing), except the labels of the columns in `unnamed`.
    fn matches_words(
        &self,
        row: &RowView,
        unnamed: &[usize],
        text: impl Fn(&Left) -> Option<String>,
    ) -> bool {
        let has = |text: &str, needle: &str| text.to_lowercase().contains(needle);
        self.text.iter().all(|(needle, others)| {
            has(&row.label, needle)
                || row.name.as_deref().is_some_and(|name| has(name, needle))
                || row.cells.iter().enumerate().any(|(ci, c)| {
                    has(&c.text, needle)
                        || (!unnamed.contains(&ci)
                            && label_names(c).is_some_and(|names| has(names, needle)))
                })
                || others.iter().any(|c| c.holds(&text))
        })
    }

    /// [`Filter::matches_words`] over a row's [`search_text`].
    fn matches_text(&self, search: &str, text: impl Fn(&Left) -> Option<String>) -> bool {
        (self.text.iter()).all(|(needle, others)| {
            search.contains(needle.as_str()) || others.iter().any(|c| c.holds(&text))
        })
    }

    /// Whether every row this filter holds for, `was` holds for too: both are plain words only, and each word of `was`
    /// is inside one of these.
    fn narrows(&self, was: &Filter) -> bool {
        let plain = |f: &Filter| {
            f.conditions.is_empty()
                && f.exprs.is_empty()
                && f.edited.is_none()
                && f.text.iter().all(|(_, others)| others.is_empty())
        };
        plain(self)
            && plain(was)
            && (was.text.iter())
                .all(|(old, _)| self.text.iter().any(|(new, _)| new.contains(old.as_str())))
    }

    /// Conditions compare cell text only: `text` gives it.
    fn matches_conditions(&self, text: impl Fn(&Left) -> Option<String>) -> bool {
        (self.conditions.iter()).all(|any| any.iter().any(|c| c.holds(&text)))
            && self.exprs.iter().all(|e| e.holds(&text))
    }
}

impl Condition {
    fn holds(&self, text: &impl Fn(&Left) -> Option<String>) -> bool {
        let (op, value) = (self.op, &self.value);
        let holds = |left: &Left| {
            let Some(text) = text(left) else {
                return false;
            };
            let text = text.to_lowercase();
            let num = |s: &str| s.parse::<f64>().ok();
            match op {
                "@" => num(&text).is_some_and(|n| self.ranges.iter().any(|r| r.contains(&n))),
                "~" => text.contains(value.as_str()),
                "^=" => text.starts_with(value.as_str()),
                "!~" => !text.contains(value.as_str()),
                "=" => num(&text)
                    .zip(num(value))
                    .map_or(text == *value, |(a, b)| a == b),
                "!=" => num(&text)
                    .zip(num(value))
                    .map_or(text != *value, |(a, b)| a != b),
                "<" => num(&text).zip(num(value)).is_some_and(|(a, b)| a < b),
                "<=" => num(&text).zip(num(value)).is_some_and(|(a, b)| a <= b),
                ">" => num(&text).zip(num(value)).is_some_and(|(a, b)| a > b),
                ">=" => num(&text).zip(num(value)).is_some_and(|(a, b)| a >= b),
                _ => false,
            }
        };
        match &self.left {
            Left::Each(columns) => {
                let mut each = columns.iter().map(|&c| holds(&Left::Column(c)));
                if op.starts_with('!') {
                    each.all(|h| h)
                } else {
                    each.any(|h| h)
                }
            }
            left => holds(left),
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
