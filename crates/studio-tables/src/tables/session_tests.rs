//! Unit tests of [`Session`]: id labels in grid views over an in-memory NPCQ document, filters over labels, and the
//! revision counter.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicU64;

use super::records::is_header_row;
use super::*;
use crate::fb::Type;
use crate::tables::labels::{Formula, Label, LabelSource, LabelState, Target};

const LAYOUT: u32 = 0x0BAD_F00D;

fn ty(base: BaseType, element: BaseType, index: i32) -> Type {
    Type {
        base,
        element,
        index,
        fixed_length: 0,
    }
}

fn field(name: &str, ty: Type, id: u16, offset: u16) -> Field {
    Field {
        name: name.to_owned(),
        ty,
        id,
        offset,
        default_integer: 0,
        default_real: 0.0,
        deprecated: false,
        required: false,
        optional: false,
        padding: 0,
        order: None,
    }
}

fn object(name: &str, mut fields: Vec<Field>, is_struct: bool, bytesize: usize) -> Object {
    fields.sort_by(|a, b| a.name.cmp(&b.name));
    let mut declared: Vec<usize> = (0..fields.len()).collect();
    declared.sort_by_key(|&i| fields[i].id);
    Object {
        name: name.to_string(),
        fields,
        is_struct,
        minalign: 1,
        bytesize,
        declared,
    }
}

/// A table object with fields in declared order.
fn table_object(name: &str, fields: &[(&str, Type)]) -> Object {
    let fields = fields
        .iter()
        .zip(0u16..)
        .map(|((name, ty), id)| field(name, *ty, id, 4 + 2 * id))
        .collect();
    object(name, fields, false, 0)
}

/// NpcQuestTable 0, Npc 1, ShopItem 2 (a struct), Quest 3, QuestItem 4 (a table): the real objects' names, so the
/// real NPCQ rules apply.
fn schema() -> Schema {
    let ubyte = ty(BaseType::UByte, BaseType::None, -1);
    let ushort = ty(BaseType::UShort, BaseType::None, -1);
    let uint = ty(BaseType::UInt, BaseType::None, -1);
    let string = ty(BaseType::String, BaseType::None, -1);
    let list = |object| ty(BaseType::Vector, BaseType::Obj, object);
    Schema {
        objects: vec![
            table_object(
                "NpcQuestTable",
                &[
                    ("npcs", list(1)),
                    ("quests", list(3)),
                    ("item_links", list(5)),
                ],
            ),
            table_object(
                "Npc",
                &[
                    ("key", uint),
                    ("name", string),
                    ("shop_items", list(2)),
                    ("start_quests", ty(BaseType::Vector, BaseType::UShort, -1)),
                ],
            ),
            object(
                "ShopItem",
                vec![field("type", ubyte, 0, 0), field("type_id", ubyte, 1, 1)],
                true,
                2,
            ),
            table_object(
                "Quest",
                &[
                    ("id", ushort),
                    ("name", string),
                    ("start_npc_type", ubyte),
                    ("start_npc_template_id", ushort),
                    ("previous_quest_id", ushort),
                    ("start_items", list(4)),
                ],
            ),
            table_object(
                "QuestItem",
                &[("type", ubyte), ("type_id", ubyte), ("count", ubyte)],
            ),
            table_object("ItemQuestLink", &[("key", uint)]),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    }
}

fn row(s: &Schema, object: usize, values: Vec<(&str, Value)>) -> Table {
    let obj = &s.objects[object];
    let mut t = Table::new(object, obj.fields.len());
    for (name, value) in values {
        t.fields[obj.field_index(name).unwrap()] = Some(value);
    }
    t
}

fn number(base: BaseType, v: u64) -> Value {
    Value::Scalar(Scalar::new(base, v))
}

fn text(s: &str) -> Value {
    Value::String(s.as_bytes().to_vec())
}

fn rows(items: Vec<Table>) -> Value {
    Value::Vector(Vector::Tables(items))
}

fn shop(items: &[(u8, u8)]) -> Value {
    Value::Vector(Vector::Structs {
        object: 2,
        bytes: items.iter().flat_map(|&(t, id)| [t, id]).collect(),
    })
}

fn quest_ids(ids: &[u16]) -> Value {
    Value::Vector(Vector::Scalars {
        base: BaseType::UShort,
        bytes: ids.iter().flat_map(|id| id.to_le_bytes()).collect(),
    })
}

/// Two NPCs (Beika Guard with four shop slots and a short quest list, and one without a name with 300 quests) and
/// three quests (start NPCs Beika Guard, the (7, 0) sentinel and an unknown (8, 999); previous quests none, 9999 and
/// 65535).
pub(super) fn document() -> Table {
    let s = schema();
    let npc = |key: u64, name: &str, items: &[(u8, u8)], quests: &[u16]| {
        row(
            &s,
            1,
            vec![
                ("key", number(BaseType::UInt, key)),
                ("name", text(name)),
                ("shop_items", shop(items)),
                ("start_quests", quest_ids(quests)),
            ],
        )
    };
    let quest_item = |t: u64, id: u64| {
        row(
            &s,
            4,
            vec![
                ("type", number(BaseType::UByte, t)),
                ("type_id", number(BaseType::UByte, id)),
                ("count", number(BaseType::UByte, 1)),
            ],
        )
    };
    let quest = |id: u64, name: &str, npc: (u64, u64), previous: u64, items: Vec<Table>| {
        row(
            &s,
            3,
            vec![
                ("id", number(BaseType::UShort, id)),
                ("name", text(name)),
                ("start_npc_type", number(BaseType::UByte, npc.0)),
                ("start_npc_template_id", number(BaseType::UShort, npc.1)),
                ("previous_quest_id", number(BaseType::UShort, previous)),
                ("start_items", rows(items)),
            ],
        )
    };
    let many: Vec<u16> = (1..=300).collect();
    row(
        &s,
        0,
        vec![
            (
                "npcs",
                rows(vec![
                    npc(
                        (8 << 16) | 83,
                        "Beika Guard",
                        &[(1, 1), (0, 86), (0, 0), (2, 5)],
                        &[1, 2, 0, 400],
                    ),
                    npc((1 << 16) | 2, "", &[], &many),
                ]),
            ),
            (
                "item_links",
                rows(vec![row(
                    &s,
                    5,
                    vec![("key", number(BaseType::UInt, 0x0205))],
                )]),
            ),
            (
                "quests",
                rows(vec![
                    quest(
                        1,
                        "First Mission",
                        (8, 83),
                        0,
                        vec![quest_item(1, 1), quest_item(0, 0)],
                    ),
                    quest(2, "Second Mission", (7, 0), 9999, Vec::new()),
                    quest(3, "Third Mission", (8, 999), 65535, Vec::new()),
                ]),
            ),
        ],
    )
}

pub(super) fn session(root: Table) -> Session {
    let layouts = LayoutStore::default();
    layouts.insert(LAYOUT, schema());
    Session {
        doc: TableDocument::from_root(*b"NPCQ", LAYOUT, &layouts, root).unwrap(),
        rules: rules_for(b"NPCQ"),
        code_page: CodePage::default(),
        entry_name: None,
        kept_keys: HashSet::new(),
        note: None,
        undo: Vec::new(),
        redo: Vec::new(),
        fallen: 0,
        saved: Saved::default(),
        revision: 0,
        shape: 0,
        views: ViewCache::default(),
        moved: (0, Vec::new()),
        order_builds: AtomicU64::new(0),
        base: None,
        journal: None,
    }
}

/// A source over fixed names.
#[derive(Default)]
struct Names(HashMap<(Target, u64), Label>);

impl Names {
    fn entry(mut self, target: Target, key: u64, label: Label) -> Self {
        self.0.insert((target, key), label);
        self
    }

    fn with(self, target: Target, key: u64, name: &str) -> Self {
        self.entry(target, key, label(name, None, None))
    }

    fn renamed(self, target: Target, key: u64, name: &str, server: &str) -> Self {
        self.entry(target, key, label(name, Some(server), None))
    }
}

fn label(name: &str, server: Option<&str>, note: Option<&str>) -> Label {
    Label {
        name: name.to_owned(),
        server: server.map(str::to_owned),
        note: note.map(str::to_owned),
    }
}

impl LabelSource for Names {
    fn label(&self, target: Target, key: u64) -> Option<Label> {
        self.0.get(&(target, key)).cloned()
    }
}

/// A source that found only the table of one target.
struct Only(Target, Names);

impl LabelSource for Only {
    fn label(&self, target: Target, key: u64) -> Option<Label> {
        self.1.label(target, key)
    }

    fn covers(&self, target: Target) -> bool {
        target == self.0
    }
}

/// Items 257 (Long Sword) and (2, 5) (Short Bow), NPC (8, 83) (Beika Guard), quests 1..=300 (A, B, C, then Q4..).
fn names() -> Names {
    let mut names = Names::default()
        .with(Target::Item, 257, "Long Sword")
        .with(Target::Item, (2 << 8) | 5, "Short Bow")
        .with(Target::Npc, (8 << 16) | 83, "Beika Guard");
    for k in 1..=300u64 {
        let name = match k {
            1 => "A".to_owned(),
            2 => "B".to_owned(),
            3 => "C".to_owned(),
            _ => format!("Q{k}"),
        };
        names = names.with(Target::Quest, k, &name);
    }
    names
}

pub(super) fn path(steps: &[&str]) -> Path {
    steps
        .iter()
        .map(|s| {
            s.parse()
                .map_or_else(|_| Step::Field((*s).to_owned()), Step::Index)
        })
        .collect()
}

fn view(s: &Session, steps: &[&str], filter: &str, labels: Option<&dyn LabelSource>) -> GridView {
    s.view(&path(steps), 0, 1000, filter, None, labels).unwrap()
}

fn cell<'a>(view: &'a GridView, row: usize, key: &str) -> &'a CellView {
    let column = view.columns.iter().position(|c| c.key == key).unwrap();
    &view.rows[row].cells[column]
}

fn shown(cell: &CellView) -> (Option<&str>, Option<LabelState>) {
    (cell.label.as_deref(), cell.label_state)
}

fn matched(view: &GridView) -> Vec<usize> {
    view.rows.iter().map(|r| r.index).collect()
}

/// A TSV export filters as the labelled view does (a bare word that only a label matches exports that row), and
/// still writes each cell's text, never its label.
#[test]
fn tsv_export_filters_like_the_labelled_view() {
    let s = session(document());
    let names = names();
    let shop = path(&["npcs", "0", "shop_items"]);
    let tsv = s
        .export_tsv(&shop, "long sword", &[], Some(&names))
        .unwrap();
    assert_eq!(tsv, "#\ttype\ttype_id\n0\t1\t1\n");
    assert_eq!(
        s.export_tsv(&shop, "long sword", &[], None).unwrap(),
        "#\ttype\ttype_id\n",
        "without a source the word matches no text"
    );
}

/// A list of items is shown as its first items with their type and type id, and a bare word finds the row by them.
#[test]
fn a_list_of_items_names_them_in_its_rows_cell() {
    let s = session(document());
    let names = names();
    let npcs = view(&s, &["npcs"], "", Some(&names));
    let shop = cell(&npcs, 0, "shop_items");
    let (label, _) = shown(shop);
    assert_eq!(
        label,
        Some("1:1 Long Sword, 2:5 Short Bow"),
        "{:?}",
        shop.label_detail
    );
    assert_eq!(
        matched(&view(&s, &["npcs"], "long sword", Some(&names))),
        [0]
    );
    assert_eq!(matched(&view(&s, &["npcs"], "1:1", Some(&names))), [0]);
    let one = labels::reference_label(Target::Item, Formula::CashItemId, &[1_001], &names).unwrap();
    assert_eq!(one.text, "1:1 Long Sword");
}

#[test]
fn refs_label_the_value_cell() {
    let s = session(document());
    let names = names();
    // A list of structs: (type, type id) shop slots.
    let shop = view(&s, &["npcs", "0", "shop_items"], "", Some(&names));
    let type_id = cell(&shop, 0, "type_id");
    assert_eq!(type_id.text, "1", "a label never changes the text");
    assert_eq!(
        shown(type_id),
        (Some("Long Sword"), Some(LabelState::Resolved))
    );
    assert_eq!(type_id.label_detail, None);
    assert_eq!(
        shown(cell(&shop, 0, "type")),
        (None, None),
        "the type column is unlabelled"
    );
    assert_eq!(shown(cell(&shop, 3, "type_id")).0, Some("Short Bow"));
    assert_eq!(
        shown(cell(&shop, 2, "type_id")),
        (None, None),
        "(0, 0) is an empty slot"
    );
    // A list of tables: a quest's (type, type id) items.
    let items = view(&s, &["quests", "0", "start_items"], "", Some(&names));
    assert_eq!(
        shown(cell(&items, 0, "type_id")),
        (Some("Long Sword"), Some(LabelState::Resolved))
    );
    assert_eq!(shown(cell(&items, 0, "type")), (None, None));
    assert_eq!(shown(cell(&items, 0, "count")), (None, None));
    assert_eq!(shown(cell(&items, 1, "type_id")), (None, None));
    // A pair of the row's own fields labels its second column, in the list and in the row's record view.
    let quests = view(&s, &["quests"], "", Some(&names));
    assert_eq!(
        shown(cell(&quests, 0, "start_npc_template_id")).0,
        Some("Beika Guard")
    );
    assert_eq!(shown(cell(&quests, 0, "start_npc_type")), (None, None));
    assert_eq!(shown(cell(&quests, 0, "name")), (None, None));
    let record = view(&s, &["quests", "0"], "", Some(&names));
    let template = record
        .rows
        .iter()
        .find(|r| r.step == Step::Field("start_npc_template_id".to_owned()))
        .unwrap();
    assert_eq!(template.cells[0].label.as_deref(), Some("Beika Guard"));
    let labelled: Vec<_> = record
        .rows
        .iter()
        .filter(|r| r.cells[0].label.is_some())
        .map(|r| r.label.as_str())
        .collect();
    assert_eq!(labelled, ["start_npc_template_id", "start_items"]);
    // A single struct's view: its fields are rows.
    let slot = view(&s, &["npcs", "0", "shop_items", "0"], "", Some(&names));
    assert_eq!(slot.kind, "struct");
    let row = |field: &str| {
        let r = slot
            .rows
            .iter()
            .find(|r| r.step == Step::Field(field.to_owned()))
            .unwrap();
        shown(&r.cells[0])
    };
    assert_eq!(
        row("type_id"),
        (Some("Long Sword"), Some(LabelState::Resolved))
    );
    assert_eq!(row("type"), (None, None));
}

#[test]
fn unresolved_and_sentinels() {
    let s = session(document());
    let names = names();
    let quests = view(&s, &["quests"], "", Some(&names));
    let npc = |r| cell(&quests, r, "start_npc_template_id");
    assert_eq!(
        shown(npc(1)),
        (Some("none"), Some(LabelState::Sentinel)),
        "NPC (7, 0)"
    );
    assert_eq!(
        shown(npc(2)),
        (Some("no row"), Some(LabelState::Unresolved))
    );
    let detail = npc(2).label_detail.as_deref().unwrap();
    assert!(
        detail.contains(&((8u64 << 16) | 999).to_string()),
        "{detail}"
    );
    assert!(detail.contains("(8, 999)"), "{detail}");
    let previous = |r| cell(&quests, r, "previous_quest_id");
    assert_eq!(shown(previous(0)), (None, None), "quest 0 is no reference");
    assert_eq!(
        shown(previous(1)),
        (Some("none"), Some(LabelState::Sentinel)),
        "quest 9999"
    );
    assert_eq!(
        shown(previous(2)),
        (Some("none"), Some(LabelState::Sentinel)),
        "quest 65535"
    );
    let shop = view(&s, &["npcs", "0", "shop_items"], "", Some(&names));
    assert_eq!(
        shown(cell(&shop, 1, "type_id")),
        (Some("none"), Some(LabelState::Sentinel)),
        "item (0, 86)"
    );
    // A source that could not find a target's table leaves that target's ids unlabelled, not "no row".
    let items_only = Only(Target::Item, names);
    let quests = view(&s, &["quests"], "", Some(&items_only));
    assert_eq!(
        shown(cell(&quests, 2, "start_npc_template_id")),
        (None, None)
    );
    assert_eq!(shown(cell(&quests, 1, "previous_quest_id")), (None, None));
    let shop = view(&s, &["npcs", "0", "shop_items"], "", Some(&items_only));
    assert_eq!(shown(cell(&shop, 0, "type_id")).0, Some("Long Sword"));
}

#[test]
fn placeholder_names_are_marked() {
    let s = session(document());
    let names = Names::default().with(Target::Item, 257, "???");
    let shop = view(&s, &["npcs", "0", "shop_items"], "", Some(&names));
    let type_id = cell(&shop, 0, "type_id");
    assert_eq!(shown(type_id), (Some("???"), Some(LabelState::Placeholder)));
    assert_eq!(
        type_id.label_detail.as_deref(),
        Some("a lost name: only ? bytes are left")
    );
    // The grid's filter still finds lost names, to fix them.
    let found = view(&s, &["npcs", "0", "shop_items"], "???", Some(&names));
    assert_eq!(matched(&found), [0]);

    // A lost name stays a placeholder when the server names the row; the tooltip has the server's name.
    let renamed = Names::default().renamed(Target::Item, 257, "?? ????ED", "Long Sword");
    let shop = view(&s, &["npcs", "0", "shop_items"], "", Some(&renamed));
    let type_id = cell(&shop, 0, "type_id");
    assert_eq!(
        shown(type_id),
        (Some("?? ????ED"), Some(LabelState::Placeholder))
    );
    assert_eq!(
        type_id.label_detail.as_deref(),
        Some("a lost name: only ? bytes are left; server: Long Sword")
    );

    // In an id list a lost name outranks a server rename too (NPC 0's list is 1, 2, 0, 400).
    let quests = Names::default()
        .renamed(Target::Quest, 1, "A", "Alpha")
        .with(Target::Quest, 2, "???")
        .with(Target::Quest, 400, "D");
    let npcs = view(&s, &["npcs"], "", Some(&quests));
    let list = cell(&npcs, 0, "start_quests");
    assert_eq!(
        shown(list),
        (Some("A, ???, D"), Some(LabelState::Placeholder))
    );
    assert_eq!(
        list.label_detail.as_deref(),
        Some("1 A (server: Alpha)\n2 ???\n400 D")
    );
}

#[test]
fn notes_reach_the_detail() {
    let s = session(document());
    let note = Some("copies differ: Long Sword+");
    let names = Names::default()
        .entry(Target::Item, 257, label("Long Sword", None, note))
        .entry(
            Target::Item,
            (2 << 8) | 5,
            label("Short Bow", Some("Bow"), note),
        );
    let shop = view(&s, &["npcs", "0", "shop_items"], "", Some(&names));
    let plain = cell(&shop, 0, "type_id");
    assert_eq!(
        shown(plain),
        (Some("Long Sword"), Some(LabelState::Resolved))
    );
    assert_eq!(
        plain.label_detail.as_deref(),
        Some("copies differ: Long Sword+")
    );
    let renamed = cell(&shop, 3, "type_id");
    assert_eq!(renamed.label_state, Some(LabelState::ServerDiffers));
    assert_eq!(
        renamed.label_detail.as_deref(),
        Some("server: Bow; copies differ: Long Sword+")
    );
    // In an id list the note follows its id.
    let quests = Names::default()
        .entry(Target::Quest, 1, label("A", None, Some("copies differ: a")))
        .with(Target::Quest, 2, "B")
        .with(Target::Quest, 400, "D");
    let npcs = view(&s, &["npcs"], "", Some(&quests));
    let list = cell(&npcs, 0, "start_quests");
    assert_eq!(shown(list), (Some("A, B, D"), Some(LabelState::Resolved)));
    assert_eq!(
        list.label_detail.as_deref(),
        Some("1 A (copies differ: a)\n2 B\n400 D")
    );
}

#[test]
fn server_rename_is_marked() {
    let s = session(document());
    let names = Names::default().renamed(Target::Item, 257, "Long Sword", "X");
    let shop = view(&s, &["npcs", "0", "shop_items"], "", Some(&names));
    let type_id = cell(&shop, 0, "type_id");
    assert_eq!(
        shown(type_id),
        (Some("Long Sword"), Some(LabelState::ServerDiffers))
    );
    assert!(type_id.label_detail.as_deref().unwrap().contains('X'));
}

#[test]
fn long_id_lists_have_bounded_labels() {
    let s = session(document());
    let names = names();
    let npcs = view(&s, &["npcs"], "", Some(&names));
    let many = cell(&npcs, 1, "start_quests");
    assert_eq!(many.text.split(' ').count(), 300, "the text keeps every id");
    assert_eq!(
        shown(many),
        (Some("A, B, C +297 more"), Some(LabelState::Resolved))
    );
    let lines: Vec<&str> = many.label_detail.as_deref().unwrap().lines().collect();
    assert_eq!(lines.len(), 51, "50 ids, then a count");
    assert_eq!(lines[0], "1 A");
    assert_eq!(lines[49], "50 Q50");
    assert_eq!(lines[50], "+250 more");
    // A short list names every id; an empty id is left out and a missing one makes the list unresolved.
    let short = cell(&npcs, 0, "start_quests");
    assert_eq!(short.text, "1 2 0 400");
    assert_eq!(
        shown(short),
        (Some("A, B, no row"), Some(LabelState::Unresolved))
    );
    assert_eq!(short.label_detail.as_deref(), Some("1 A\n2 B\n400 no row"));
}

#[test]
fn row_names_from_label_rules() {
    let s = session(document());
    let names = names();
    let npcs = view(&s, &["npcs"], "", Some(&names));
    assert_eq!(npcs.rows[0].name.as_deref(), Some("Beika Guard"));
    assert_eq!(npcs.rows[1].name, None, "an empty name is no name");
    // Row names come from the document itself, whatever the source knows.
    let quests = view(&s, &["quests"], "", Some(&Names::default()));
    let quest_names: Vec<Option<&str>> = quests.rows.iter().map(|r| r.name.as_deref()).collect();
    assert_eq!(
        quest_names,
        [
            Some("First Mission"),
            Some("Second Mission"),
            Some("Third Mission")
        ]
    );
    // Nested lists have no row names; without a source nothing is named.
    let shop = view(&s, &["npcs", "0", "shop_items"], "", Some(&names));
    assert!(shop.rows.iter().all(|r| r.name.is_none()));
    let plain = view(&s, &["npcs"], "", None);
    assert!(plain.rows.iter().all(|r| r.name.is_none()));
    assert!(npcs.rows.iter().all(|r| !r.name_placeholder));
}

#[test]
fn placeholder_row_names_are_marked() {
    let mut s = session(document());
    s.set(&path(&["npcs", "1", "name"]), "??? 177").unwrap();
    let names = names();
    let npcs = view(&s, &["npcs"], "", Some(&names));
    assert_eq!(npcs.rows[1].name.as_deref(), Some("??? 177"));
    assert!(npcs.rows[1].name_placeholder);
    assert!(!npcs.rows[0].name_placeholder);
    let json = serde_json::to_value(&npcs).unwrap();
    assert_eq!(json["rows"][1]["namePlaceholder"], true);
    assert!(
        json["rows"][0].get("namePlaceholder").is_none(),
        "skipped when false"
    );
    assert!(!view(&s, &["npcs"], "", None).rows[1].name_placeholder);
}

#[test]
fn bare_words_match_labels_operators_match_text() {
    let s = session(document());
    let names = names();
    let shop = |filter: &str| view(&s, &["npcs", "0", "shop_items"], filter, Some(&names));
    assert_eq!(
        matched(&shop("long sword")),
        [0],
        "a bare word matches a label"
    );
    assert_eq!(
        matched(&shop("type_id=1")),
        [0],
        "an operator compares the text"
    );
    assert!(
        matched(&shop("type_id=long sword")).is_empty(),
        "never the label"
    );
    assert!(matched(&shop("type_id~sword")).is_empty());
    assert!(
        matched(&shop("none")).is_empty(),
        "\"none\" and \"no row\" are not names"
    );
    assert!(matched(&shop("no row")).is_empty());
    let quests = view(&s, &["quests"], "beika guard", Some(&names));
    assert_eq!(matched(&quests), [0]);
    assert_eq!(quests.matched, 1);
    // An id list with a missing id still matches by the names it shows (NPC 0's list is 1, 2, 0, 400; NPC 1's is
    // 1..=300).
    let hunt = Names::default().with(Target::Quest, 400, "Wolf Hunt");
    let npcs = view(&s, &["npcs"], "wolf hunt", Some(&hunt));
    assert_eq!(matched(&npcs), [0]);
    assert_eq!(
        shown(cell(&npcs, 0, "start_quests")),
        (
            Some("no row, no row, Wolf Hunt"),
            Some(LabelState::Unresolved)
        )
    );
    // Without a source a bare word sees only the text.
    assert!(matched(&view(&s, &["npcs", "0", "shop_items"], "long sword", None)).is_empty());
    // A sorted page carries its labels too.
    let sorted = s
        .view(
            &path(&["npcs", "0", "shop_items"]),
            0,
            1,
            "",
            Some(("type_id", true)),
            Some(&names),
        )
        .unwrap();
    assert_eq!(sorted.rows[0].index, 1);
    assert_eq!(
        shown(&sorted.rows[0].cells[1]).1,
        Some(LabelState::Sentinel)
    );
}

#[test]
fn views_without_labels_are_unchanged() {
    let s = session(document());
    let paths: [&[&str]; 5] = [
        &["npcs"],
        &["quests"],
        &["quests", "0"],
        &["npcs", "0", "shop_items"],
        &["quests", "0", "start_items"],
    ];
    for steps in paths {
        let plain = view(&s, steps, "", None);
        for r in &plain.rows {
            assert_eq!(r.name, None, "{steps:?}");
            for c in &r.cells {
                assert!(
                    c.label.is_none() && c.label_state.is_none() && c.label_detail.is_none(),
                    "{steps:?}"
                );
            }
        }
        let json = serde_json::to_value(&plain).unwrap();
        for r in json["rows"].as_array().unwrap() {
            let mut keys: Vec<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
            keys.sort_unstable();
            assert_eq!(keys, ["cells", "index", "label", "step"], "{steps:?}");
            for c in r["cells"].as_array().unwrap() {
                let mut keys: Vec<&str> =
                    c.as_object().unwrap().keys().map(String::as_str).collect();
                keys.sort_unstable();
                assert_eq!(keys, ["absent", "editable", "kind", "text"], "{steps:?}");
            }
        }
    }
    // With labels, the new fields are camelCase.
    let names = names();
    let shop = view(&s, &["npcs", "0", "shop_items"], "", Some(&names));
    let json = serde_json::to_value(&shop.rows[1].cells[1]).unwrap();
    assert_eq!(json["label"], "none");
    assert_eq!(json["labelState"], "sentinel");
    assert!(json["labelDetail"].is_string());
    let npcs = serde_json::to_value(view(&s, &["npcs"], "", Some(&names))).unwrap();
    assert_eq!(npcs["rows"][0]["name"], "Beika Guard");
}

#[test]
fn revision_counts_edits() {
    let mut s = session(document());
    let quests = path(&["quests"]);
    let previous = path(&["quests", "0", "previous_quest_id"]);
    let start = s.revision();
    s.set(&previous, "2").unwrap();
    assert!(s.undo().unwrap());
    assert!(s.redo().unwrap());
    assert_eq!(s.revision(), start + 3);
    // Nothing changes: a refused value, an undo with nothing to undo.
    assert!(s.set(&previous, "70000").is_err());
    assert!(s.undo().unwrap());
    assert!(!s.undo().unwrap());
    assert_eq!(s.revision(), start + 4);
    // Batch edits, new and removed rows and imports count once each.
    assert_eq!(
        s.batch(&quests, &[0, 1], "previous_quest_id", "=3")
            .unwrap(),
        2
    );
    assert_eq!(s.revision(), start + 5);
    s.insert_row(&quests, None, None).unwrap();
    assert_eq!(s.revision(), start + 6);
    s.remove_rows(&quests, &[3]).unwrap();
    assert_eq!(s.revision(), start + 7);
    assert_eq!(
        s.import_tsv(&quests, "#\tid\tprevious_quest_id\n0\t1\t5\n")
            .unwrap(),
        1
    );
    assert_eq!(s.revision(), start + 8);
    assert_eq!(
        s.import_tsv(&quests, "#\tid\tprevious_quest_id\n0\t1\t5\n")
            .unwrap(),
        0
    );
    assert_eq!(s.revision(), start + 8, "an import that changes nothing");
}

/// An ITEM session of rows (key, icon, name, jobs, family, model), in the real object names so the real rules
/// apply.
#[allow(clippy::type_complexity)] // the signature is fixed
fn item_session(rows_in: &[(u16, u8, &str, [u8; 6], u8, u8)]) -> Session {
    let ubyte = ty(BaseType::UByte, BaseType::None, -1);
    let bytes = ty(BaseType::Vector, BaseType::UByte, -1);
    let schema = Schema {
        objects: vec![
            table_object(
                "ItemTable",
                &[("items", ty(BaseType::Vector, BaseType::Obj, 1))],
            ),
            table_object(
                "Item",
                &[
                    ("key", ty(BaseType::UShort, BaseType::None, -1)),
                    ("icon", ubyte),
                    ("model", ubyte),
                    ("family", ubyte),
                    ("jobs", bytes),
                    ("name_text", bytes),
                ],
            ),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    };
    let list = |b: Vec<u8>| {
        Value::Vector(Vector::Scalars {
            base: BaseType::UByte,
            bytes: b,
        })
    };
    let items = rows_in
        .iter()
        .map(|&(key, icon, name, jobs, family, model)| {
            row(
                &schema,
                1,
                vec![
                    ("key", number(BaseType::UShort, key.into())),
                    ("icon", number(BaseType::UByte, icon.into())),
                    ("model", number(BaseType::UByte, model.into())),
                    ("family", number(BaseType::UByte, family.into())),
                    ("jobs", list(jobs.to_vec())),
                    ("name_text", list(name.bytes().collect())),
                ],
            )
        })
        .collect();
    let root = row(&schema, 0, vec![("items", rows(items))]);
    session_of(*b"ITEM", 78, schema, root)
}

#[test]
fn item_rows_show_their_classes_and_races() {
    let s = item_session(&[
        (0x2D01, 3, "Sword", [1, 0, 0, 0, 0, 1], 5, 0),
        (0x2D02, 3, "Axe", [0; 6], 0, 0),
    ]);
    let v = s
        .view_sorted(&path(&["items"]), 0, 10, "", &[], Some(&Names::default()))
        .unwrap();
    let label = |k: &str| cell(&v, 0, k).label.clone();
    assert_eq!(
        label("jobs").as_deref(),
        Some("Fighter / Warrior, Priest / Oracle")
    );
    assert_eq!(label("family").as_deref(), Some("Deatheater, Vail"));
    assert_eq!(cell(&v, 0, "jobs").label_state, Some(LabelState::Resolved));
    assert_eq!(cell(&v, 1, "jobs").label.as_deref(), Some("No class"));
    let f = s
        .view_sorted(
            &path(&["items"]),
            0,
            10,
            "priest",
            &[],
            Some(&Names::default()),
        )
        .unwrap();
    assert_eq!(f.matched, 1);
    // A record shows the same label on its field's row.
    let r = s
        .view_sorted(
            &path(&["items", "0"]),
            0,
            20,
            "",
            &[],
            Some(&Names::default()),
        )
        .unwrap();
    let jobs = r.rows.iter().find(|x| x.label == "jobs").unwrap();
    assert_eq!(
        jobs.cells[0].label.as_deref(),
        Some("Fighter / Warrior, Priest / Oracle")
    );
}

#[test]
fn item_rows_carry_their_icon_cell_and_name_the_icon_field() {
    let s = item_session(&[
        (0x2D01, 3, "Sword", [0; 6], 0, 0),
        (0x9605, 20, "Robe", [0; 6], 0, 0),
    ]);
    let v = s
        .view_sorted(&path(&["items"]), 0, 10, "", &[], None)
        .unwrap();
    let cells: Vec<_> = v
        .rows
        .iter()
        .map(|r| r.icon.as_ref().map(|c| (c.file.clone(), c.column, c.row)))
        .collect();
    assert_eq!(
        cells,
        vec![
            Some(("01.dds".to_owned(), 2, 0)),
            Some(("icon_DualLayer.dds".to_owned(), 3, 1))
        ]
    );
    assert_eq!(v.icon_field.as_deref(), Some("icon"));
}

#[test]
fn a_sorted_view_builds_icons_for_the_rows_of_its_page_only() {
    let s = item_session(&[
        (0x2D01, 3, "Sword", [0; 6], 0, 0),
        (0x2D02, 5, "Axe", [0; 6], 0, 0),
        (0x9605, 20, "Robe", [0; 6], 0, 0),
    ]);
    let built = || icons::ROW_ICONS_BUILT.with(std::cell::Cell::get);
    let page = |offset| {
        let before = built();
        let v = s
            .view_sorted(&path(&["items"]), offset, 1, "", &[("#", true)], None)
            .unwrap();
        let cells: Vec<_> = v
            .rows
            .iter()
            .map(|r| r.icon.clone().map(|c| (c.file, c.column, c.row)))
            .collect();
        (cells, built() - before)
    };
    // The order is built over every row (first call) and kept (second); icons only for the page's rows.
    assert_eq!(
        page(0),
        (vec![Some(("icon_DualLayer.dds".to_owned(), 3, 1))], 1)
    );
    assert_eq!(page(1), (vec![Some(("01.dds".to_owned(), 0, 1))], 1));
}

#[test]
fn only_a_bare_filter_word_labels_every_row_of_the_list() {
    let s = item_session(&[
        (0x2D01, 3, "Sword", [1, 0, 0, 0, 0, 1], 5, 0),
        (0x2D02, 5, "Axe", [0; 6], 0, 0),
        (0x9605, 20, "Robe", [0; 6], 0, 0),
    ]);
    let names = Names::default();
    let page = |filter: &str, sort: &[(&str, bool)]| {
        let before = ROWS_LABELLED.with(std::cell::Cell::get);
        let v = s
            .view_sorted(&path(&["items"]), 0, 1, filter, sort, Some(&names))
            .unwrap();
        let shown = (
            v.matched,
            v.rows[0].name.clone(),
            cell(&v, 0, "jobs").label.clone(),
        );
        (shown, ROWS_LABELLED.with(std::cell::Cell::get) - before)
    };
    let some = |s: &str| Some(s.to_owned());
    // A sort and a `column op value` condition compare the text: only the page's row is labelled.
    assert_eq!(
        page("", &[("#", true)]),
        ((3, some("Robe"), some("No class")), 1)
    );
    assert_eq!(
        page("model=0", &[]),
        (
            (3, some("Sword"), some("Fighter / Warrior, Priest / Oracle")),
            1
        )
    );
    // A bare word may match a name or a label, so every row is labelled to filter.
    assert_eq!(
        page("priest", &[]),
        (
            (1, some("Sword"), some("Fighter / Warrior, Priest / Oracle")),
            3
        )
    );
}

#[test]
fn cash_products_carry_their_icon_and_offer_the_picker() {
    let uint = ty(BaseType::UInt, BaseType::None, -1);
    let string = ty(BaseType::String, BaseType::None, -1);
    let schema = Schema {
        objects: vec![
            table_object(
                "CashTable",
                &[("products", ty(BaseType::Vector, BaseType::Obj, 1))],
            ),
            table_object("CashProduct", &[("name", string), ("icon", uint)]),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    };
    let product = |name: &str, icon: u64| {
        let icon = number(BaseType::UInt, icon);
        row(&schema, 1, vec![("name", text(name)), ("icon", icon)])
    };
    let products = rows(vec![product("Starter", 18), product("Wings", 1018)]);
    let root = row(&schema, 0, vec![("products", products)]);
    let s = session_of(*b"CASH", 75, schema, root);
    let list = path(&["products"]);
    let v = s.view(&list, 0, 9, "", None, None).unwrap();
    assert_eq!(v.icon_field.as_deref(), Some("icon"));
    let files: Vec<String> = v
        .rows
        .iter()
        .map(|r| r.icon.as_ref().unwrap().file.clone())
        .collect();
    assert_eq!(files, ["icon_somo2.dds", "icon_somo3.dds"]);
    assert_eq!(s.icon_choices(&list, 1, None).unwrap().page, Some(1));
}

#[test]
fn icon_choices_of_an_item_row_name_the_other_rows_by_the_list_label_rule() {
    let s = item_session(&[
        (0x2D01, 3, "Sword", [0; 6], 0, 0),
        (0x2D02, 3, "Axe", [0; 6], 0, 0),
    ]);
    let c = s.icon_choices(&path(&["items"]), 0, None).unwrap();
    assert_eq!((c.field.as_str(), c.current, c.page), ("icon", 3, None));
    let three = c.choices.iter().find(|x| x.value == 3).unwrap();
    assert_eq!(three.users, vec!["Axe".to_owned()]);
    assert!(s.icon_choices(&path(&["items"]), 5, None).is_err());
    assert!(s.icon_choices(&[], 0, None).is_err());
}

#[test]
fn skill_icons_past_the_three_pages_the_client_loads_are_not_shown() {
    let schema = Schema {
        objects: vec![table_object(
            "SkillLevel",
            &[("icon", ty(BaseType::UShort, BaseType::None, -1))],
        )],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    };
    let icon = |code| {
        let level = row(&schema, 0, vec![("icon", number(BaseType::UShort, code))]);
        icons::row_icon(IconRule::SkillLevel, &schema, &level).map(|c| (c.file, c.column, c.row))
    };
    assert_eq!(icon(2999), Some(("icon_skill3.dds".to_owned(), 6, 62)));
    assert_eq!(icon(3000), None);
}

// ---- map ids: map NPC placements and portals, NPCQ gatekeeper destinations ----------------------------------------

/// A session over `root` in a layout of its own (`schema`), under the real rules of `schema_id`.
fn session_of(schema_id: [u8; 4], layout: u32, schema: Schema, root: Table) -> Session {
    let layouts = LayoutStore::default();
    layouts.insert(layout, schema);
    Session {
        doc: TableDocument::from_root(schema_id, layout, &layouts, root).unwrap(),
        rules: rules_for(&schema_id),
        code_page: CodePage::default(),
        entry_name: None,
        kept_keys: HashSet::new(),
        note: None,
        undo: Vec::new(),
        redo: Vec::new(),
        fallen: 0,
        saved: Saved::default(),
        revision: 0,
        shape: 0,
        views: ViewCache::default(),
        moved: (0, Vec::new()),
        order_builds: AtomicU64::new(0),
        base: None,
        journal: None,
    }
}

/// A gatekeeper destination's map (NPCQ `Gate.map`) is labelled with the map's client name.
#[test]
fn gate_destination_maps_are_labelled() {
    let ushort = ty(BaseType::UShort, BaseType::None, -1);
    let uint = ty(BaseType::UInt, BaseType::None, -1);
    let string = ty(BaseType::String, BaseType::None, -1);
    let list = |object| ty(BaseType::Vector, BaseType::Obj, object);
    let s = Schema {
        objects: vec![
            table_object("NpcQuestTable", &[("npcs", list(1))]),
            table_object(
                "Npc",
                &[("key", uint), ("name", string), ("gates", list(2))],
            ),
            table_object("Gate", &[("map", ushort), ("label", string)]),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    };
    let gate = |map: u64, label: &str| {
        row(
            &s,
            2,
            vec![
                ("map", number(BaseType::UShort, map)),
                ("label", text(label)),
            ],
        )
    };
    let npc = row(
        &s,
        1,
        vec![
            ("key", number(BaseType::UInt, (2 << 16) | 1)),
            ("name", text("Gatekeeper")),
            (
                "gates",
                rows(vec![gate(1, "To Erina"), gate(80, "Somewhere")]),
            ),
        ],
    );
    let root = row(&s, 0, vec![("npcs", rows(vec![npc]))]);
    let session = session_of(*b"NPCQ", 0x0BAD_F00F, s, root);
    let names = Names::default().with(Target::Map, 1, "Erina");
    let gates = view(&session, &["npcs", "0", "gates"], "", Some(&names));
    assert_eq!(
        shown(cell(&gates, 0, "map")),
        (Some("Erina"), Some(LabelState::Resolved))
    );
    assert_eq!(
        shown(cell(&gates, 1, "map")),
        (Some("no client name"), Some(LabelState::Unresolved))
    );
    assert_eq!(shown(cell(&gates, 0, "label")), (None, None));
}

#[test]
fn view_sorts_by_several_keys_in_order() {
    let s = session(document());
    let v = s
        .view_sorted(
            &path(&["quests"]),
            0,
            10,
            "",
            &[("start_npc_type", true), ("id", true)],
            None,
        )
        .unwrap();
    assert_eq!(matched(&v), vec![2, 0, 1]);
}

/// A sort by a condition puts the rows it holds for first; `||` is one condition or the other, and one over a column
/// the list does not have counts for nothing.
#[test]
fn a_condition_sorts_and_two_conditions_make_one() {
    let s = session(document());
    let quests = path(&["quests"]);
    let view = |filter: &str, sort: &[(&str, bool)]| {
        matched(&s.view_sorted(&quests, 0, 10, filter, sort, None).unwrap())
    };
    let ids = s.view(&quests, 0, 10, "", None, None).unwrap();
    let at = ids.columns.iter().position(|c| c.key == "id").unwrap();
    let id = |row: usize| ids.rows[row].cells[at].text.clone();
    let last = format!("id={}", id(2));
    assert_eq!(view("", &[(&last, false), ("#", false)]), vec![2, 0, 1]);
    assert_eq!(view("", &[(&last, true), ("#", false)]), vec![0, 1, 2]);
    assert_eq!(view("", &[("no such word", false)]), vec![0, 1, 2]);
    assert_eq!(view(&format!("id={} || {last}", id(0)), &[]), vec![0, 2]);
    // A part with a word or an unknown column in it is one text, as any other: never some of what was asked.
    for half in ["nothing=1", "sword", "id"] {
        for typed in [format!("{half} || {last}"), format!("{last} || {half}")] {
            assert_eq!(view(&typed, &[]), Vec::<usize>::new(), "{typed}");
        }
    }
    assert_eq!(view(&format!("{last} ||"), &[]), vec![2]);
    assert_eq!(view("||", &[]), Vec::<usize>::new());
    assert_eq!(view("\"a || b\"", &[]), Vec::<usize>::new());
}

#[test]
fn a_word_may_stand_beside_conditions_and_is_still_a_word() {
    let s = session(document());
    let quests = path(&["quests"]);
    let view = |filter: &str| s.view(&quests, 0, 10, filter, None, None).unwrap();
    let all = view("");
    let at = all.columns.iter().position(|c| c.key == "id").unwrap();
    let last = format!("id@{}", all.rows[2].cells[at].text);
    assert_eq!(
        matched(&view(&format!("*~\"no such word\" || {last}"))),
        [2]
    );
    let first = all.rows[0].cells[at].text.clone();
    let alone = view(&first);
    let both = view(&format!("*~{first} || {last}"));
    assert_eq!(matched(&view(&format!("*~{first}"))), matched(&alone));
    assert!(
        matched(&alone)
            .iter()
            .chain(&[2])
            .all(|r| matched(&both).contains(r))
    );
    assert_eq!(
        both.search, alone.search,
        "it is marked and found as a word"
    );
    // With a side that is no condition it is one text.
    assert!(matched(&view(&format!("*~{first} || sword"))).is_empty());
    // A quote is written twice, a backslash as it is: neither ends the word or changes what stands beside it.
    for (typed, word) in [
        (r#"a\\"#, r"a\\"),
        (r#"a""b"#, r#"a"b"#),
        (r#""" || x"#, r#"" || x"#),
    ] {
        let found = view(&format!("*~\"{typed}\" || {last}"));
        assert_eq!(
            (matched(&found), found.search),
            (vec![2], vec![word.to_owned()])
        );
    }
}

#[test]
fn view_breaks_sort_ties_by_row_order() {
    let s = session(document());
    let v = s
        .view_sorted(
            &path(&["quests"]),
            0,
            10,
            "",
            &[("start_npc_type", false)],
            None,
        )
        .unwrap();
    assert_eq!(matched(&v), vec![1, 0, 2]);
}

#[test]
fn export_follows_every_sort_key() {
    let s = session(document());
    let tsv = s
        .export_tsv(
            &path(&["quests"]),
            "",
            &[("start_npc_type", true), ("id", true)],
            None,
        )
        .unwrap();
    let firsts: Vec<&str> = tsv
        .lines()
        .skip(1)
        .map(|l| l.split('\t').next().unwrap())
        .collect();
    assert_eq!(firsts, vec!["2", "0", "1"]);
}

fn quests() -> Path {
    path(&["quests"])
}

#[test]
fn identity_columns_never_offer_a_picker() {
    let s = session(document());
    let v = view(&s, &["item_links"], "", None);
    assert!(v.protected_fields.contains(&"key"));
    let key = v.columns.iter().find(|c| c.key == "key").unwrap();
    assert_eq!(
        key.refers, None,
        "set_ref always refuses an identity column"
    );
}

fn texts(s: &Session, col: &str) -> Vec<String> {
    let v = view(s, &["quests"], "", None);
    (0..v.rows.len())
        .map(|r| cell(&v, r, col).text.clone())
        .collect()
}

/// Replaces the quests with `n` clones of quest row 0, ids 1..=n.
fn set_quest_count(root: &mut Table, n: usize) {
    let s = schema();
    let quests = root.fields[s.objects[0].field_index("quests").unwrap()]
        .as_mut()
        .unwrap();
    let Value::Vector(Vector::Tables(items)) = quests else {
        panic!("quests is a list of tables");
    };
    let first = items[0].clone();
    let id = s.objects[3].field_index("id").unwrap();
    *items = (1..=n)
        .map(|i| {
            let mut q = first.clone();
            q.fields[id] = Some(number(BaseType::UShort, i as u64));
            q
        })
        .collect();
}

#[test]
fn copy_block_writes_the_shown_rows_in_view_order() {
    let s = session(document());
    let b = Block {
        top: 0,
        left: 0,
        rows: 2,
        cols: 2,
    };
    assert_eq!(
        s.copy_block(&quests(), "", &[("id", true)], None, b, &[])
            .unwrap(),
        "3\tThird Mission\r\n2\tSecond Mission"
    );
}

#[test]
fn paste_fills_a_selection_with_one_value_as_one_undo_step() {
    let mut s = session(document());
    let b = Block {
        top: 0,
        left: 4,
        rows: 3,
        cols: 1,
    };
    assert_eq!(
        s.paste_block(&quests(), "", &[], None, b, "7", &[])
            .unwrap(),
        3
    );
    assert_eq!(texts(&s, "previous_quest_id"), vec!["7", "7", "7"]);
    assert!(s.undo().unwrap());
    assert_eq!(texts(&s, "previous_quest_id"), vec!["0", "9999", "65535"]);
}

#[test]
fn paste_places_a_block_at_the_top_left() {
    let mut s = session(document());
    let b = Block {
        top: 1,
        left: 1,
        rows: 1,
        cols: 1,
    };
    assert_eq!(
        s.paste_block(&quests(), "", &[], None, b, "A\r\nB\r\n", &[])
            .unwrap(),
        2
    );
    assert_eq!(texts(&s, "name"), vec!["First Mission", "A", "B"]);
}

#[test]
fn paste_targets_the_rows_the_view_shows() {
    let mut s = session(document());
    let b = Block {
        top: 0,
        left: 1,
        rows: 1,
        cols: 1,
    };
    s.paste_block(&quests(), "", &[("id", true)], None, b, "Z", &[])
        .unwrap();
    assert_eq!(
        texts(&s, "name"),
        vec!["First Mission", "Second Mission", "Z"]
    );
}

#[test]
fn paste_refuses_a_block_that_runs_past_the_list() {
    let mut s = session(document());
    let b = Block {
        top: 2,
        left: 1,
        rows: 1,
        cols: 1,
    };
    let e = s
        .paste_block(&quests(), "", &[], None, b, "a\nb", &[])
        .unwrap_err();
    assert!(e.to_string().contains("rows"), "{e}");
    assert!(!s.can_undo());
}

#[test]
fn paste_refuses_a_drill_cell_and_changes_nothing() {
    let mut s = session(document());
    let b = Block {
        top: 0,
        left: 4,
        rows: 1,
        cols: 1,
    };
    let e = s
        .paste_block(&quests(), "", &[], None, b, "5\tx", &[])
        .unwrap_err();
    assert!(e.to_string().contains("start_items"), "{e}");
    assert_eq!(texts(&s, "previous_quest_id")[0], "0");
}

#[test]
fn paste_refuses_an_invalid_value_and_changes_nothing() {
    let mut s = session(document());
    let b = Block {
        top: 0,
        left: 4,
        rows: 2,
        cols: 1,
    };
    let e = s
        .paste_block(&quests(), "", &[], None, b, "1\n99999", &[])
        .unwrap_err();
    let m = e.to_string();
    assert!(
        m.contains("row 1") && m.contains("previous_quest_id"),
        "{m}"
    );
    assert_eq!(texts(&s, "previous_quest_id"), vec!["0", "9999", "65535"]);
}

#[test]
fn paste_refuses_an_empty_clipboard() {
    let mut s = session(document());
    let b = Block {
        top: 0,
        left: 1,
        rows: 1,
        cols: 1,
    };
    assert!(s.paste_block(&quests(), "", &[], None, b, "", &[]).is_err());
    assert!(!s.can_undo());
}

/// A key changes only one row at a time.
#[test]
fn a_bulk_change_never_writes_the_fields_that_identify_rows() {
    let mut s = session(document());
    let before = (texts(&s, "id"), texts(&s, "name"));
    for op in ["=7", "+1"] {
        let e = s.batch(&quests(), &[0, 1], "id", op).unwrap_err();
        assert!(e.to_string().contains("id identifies the row"), "{e}");
    }
    // One value over two keys, and a row's block with another key in it.
    for (b, text) in [(blk(0, 0, 2, 1), "7"), (blk(0, 0, 1, 2), "77\tNew name")] {
        let e = s
            .paste_block(&quests(), "", &[], None, b, text, &[])
            .unwrap_err();
        assert!(e.to_string().contains("identifies the row"), "{e}");
    }
    assert_eq!((texts(&s, "id"), texts(&s, "name")), before);
    assert!(!s.can_undo());
    // One key is typed or pasted as before.
    s.paste_block(&quests(), "", &[], None, blk(0, 0, 1, 1), "77", &[])
        .unwrap();
}

#[test]
fn paste_skips_unchanged_cells() {
    let mut s = session(document());
    let b = Block {
        top: 0,
        left: 1,
        rows: 1,
        cols: 1,
    };
    assert_eq!(
        s.paste_block(&quests(), "", &[], None, b, "First Mission", &[])
            .unwrap(),
        0
    );
    assert!(!s.can_undo());
}

#[test]
fn clear_block_resets_values_and_skips_lists() {
    let mut s = session(document());
    let b = Block {
        top: 0,
        left: 4,
        rows: 3,
        cols: 2,
    };
    let c = s.clear_block(&quests(), "", &[], None, b, &[]).unwrap();
    assert_eq!(
        c,
        Cleared {
            cleared: 2,
            skipped: 3
        }
    );
    assert_eq!(texts(&s, "previous_quest_id"), vec!["0", "0", "0"]);
    assert!(s.undo().unwrap());
    assert_eq!(texts(&s, "previous_quest_id"), vec!["0", "9999", "65535"]);
}

#[test]
fn blocks_span_rows_the_grid_never_loaded() {
    let mut root = document();
    set_quest_count(&mut root, 700);
    let mut s = session(root);
    let b = Block {
        top: 0,
        left: 4,
        rows: 700,
        cols: 1,
    };
    assert_eq!(
        s.paste_block(&quests(), "", &[], None, b, "5", &[])
            .unwrap(),
        700
    );
    let v = s.view(&quests(), 650, 50, "", None, None).unwrap();
    assert!(v.rows.iter().all(|r| r.cells[4].text == "5"));
}

fn blk(top: usize, left: usize, rows: usize, cols: usize) -> Block {
    Block {
        top,
        left,
        rows,
        cols,
    }
}

#[test]
fn copy_block_follows_the_display_column_order() {
    let s = session(document());
    assert_eq!(
        s.copy_block(&quests(), "", &[], None, blk(0, 0, 1, 2), &[1, 0])
            .unwrap(),
        "First Mission	1"
    );
}

#[test]
fn paste_block_lands_in_the_displayed_columns() {
    let mut s = session(document());
    assert_eq!(
        s.paste_block(&quests(), "", &[], None, blk(0, 0, 1, 1), "Z	7", &[1, 4])
            .unwrap(),
        2
    );
    assert_eq!(texts(&s, "name")[0], "Z");
    assert_eq!(texts(&s, "previous_quest_id")[0], "7");
    assert_eq!(texts(&s, "start_npc_type")[0], "8");
}

#[test]
fn clear_block_clears_only_the_displayed_columns() {
    let mut s = session(document());
    let c = s
        .clear_block(&quests(), "", &[], None, blk(1, 0, 1, 1), &[4])
        .unwrap();
    assert_eq!(
        c,
        Cleared {
            cleared: 1,
            skipped: 0
        }
    );
    assert_eq!(texts(&s, "previous_quest_id"), vec!["0", "0", "65535"]);
}

#[test]
fn blocks_refuse_a_column_outside_the_list() {
    let mut s = session(document());
    assert!(
        s.copy_block(&quests(), "", &[], None, blk(0, 0, 1, 1), &[99])
            .is_err()
    );
    assert!(
        s.clear_block(&quests(), "", &[], None, blk(0, 1, 1, 2), &[4, 1])
            .is_err()
    );
}

#[test]
fn clear_block_with_nothing_to_change_leaves_no_undo_entry() {
    let mut s = session(document());
    // start_items cells open lists, so all three are skipped and none changes.
    let c = s
        .clear_block(&quests(), "", &[], None, blk(0, 5, 3, 1), &[])
        .unwrap();
    assert_eq!(
        c,
        Cleared {
            cleared: 0,
            skipped: 3
        }
    );
    assert!(!s.can_undo());
}

#[test]
fn clear_block_skips_numbers_cells_that_must_keep_their_length() {
    // ITEM `jobs` is a fixed six-number list (a Numbers cell): clearing it would make the client reject the file.
    let ubyte = ty(BaseType::UByte, BaseType::None, -1);
    let ty_list = |object| ty(BaseType::Vector, BaseType::Obj, object);
    let schema = Schema {
        objects: vec![
            table_object("ItemTable", &[("items", ty_list(1))]),
            table_object(
                "Item",
                &[
                    ("name", ty(BaseType::String, BaseType::None, -1)),
                    ("jobs", ty(BaseType::Vector, BaseType::UByte, -1)),
                    ("size", ubyte),
                ],
            ),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    };
    let item = row(
        &schema,
        1,
        vec![
            ("name", text("Sword")),
            (
                "jobs",
                Value::Vector(Vector::Scalars {
                    base: BaseType::UByte,
                    bytes: vec![1; 6],
                }),
            ),
            ("size", number(BaseType::UByte, 4)),
        ],
    );
    let root = row(&schema, 0, vec![("items", rows(vec![item]))]);
    let mut s = session_of(*b"ITEM", 77, schema, root);
    let p = path(&["items"]);
    let v = s.view(&p, 0, 10, "", None, None).unwrap();
    assert_eq!(
        cell(&v, 0, "jobs").kind,
        CellKind::Numbers,
        "the fixture makes a Numbers cell"
    );
    let c = s
        .clear_block(&p, "", &[], None, blk(0, 0, 1, 3), &[])
        .unwrap();
    assert_eq!(
        c,
        Cleared {
            cleared: 2,
            skipped: 1
        }
    );
    let v = s.view(&p, 0, 10, "", None, None).unwrap();
    assert_eq!(cell(&v, 0, "jobs").text, "1 1 1 1 1 1");
    assert_eq!(cell(&v, 0, "name").text, "");
    assert_eq!(cell(&v, 0, "size").text, "0");
}

#[test]
fn clear_block_empties_a_variable_length_number_list() {
    let mut s = session(document());
    // By its key: the count columns after the lists (session/inside.rs) take places too.
    let v = s.view(&path(&["npcs"]), 0, 10, "", None, None).unwrap();
    let at = v
        .columns
        .iter()
        .position(|c| c.key == "start_quests")
        .unwrap();
    let c = s
        .clear_block(&path(&["npcs"]), "", &[], None, blk(0, at, 2, 1), &[])
        .unwrap();
    assert_eq!(
        c,
        Cleared {
            cleared: 2,
            skipped: 0
        }
    );
    let v = s.view(&path(&["npcs"]), 0, 10, "", None, None).unwrap();
    assert_eq!(cell(&v, 0, "start_quests").text, "");
    assert!(s.undo().unwrap());
}

/// Delete, Backspace, Cut and the menu's Clear never clear the fields that identify the rows (`protected_fields`): a
/// select-all clear keeps every id (counted as skipped) in one undo step, a block of key cells only is refused with the
/// reason, a skill's levels keep their id and level, and a record view of a row takes no block at all.
#[test]
fn clear_block_never_clears_the_fields_that_identify_rows() {
    let mut s = session(document());
    let c = s
        .clear_block(&quests(), "", &[], None, blk(0, 0, 3, 6), &[])
        .unwrap();
    assert_eq!(c.skipped, 6, "three ids and three start_items lists");
    assert_eq!(texts(&s, "id"), vec!["1", "2", "3"]);
    assert_eq!(texts(&s, "name"), vec!["", "", ""]);
    assert!(s.undo().unwrap());
    assert!(!s.can_undo(), "one undo step");
    assert_eq!(texts(&s, "name")[0], "First Mission");
    let e = s
        .clear_block(&quests(), "", &[], None, blk(0, 0, 3, 1), &[])
        .unwrap_err();
    assert!(e.to_string().contains("identified by id;"), "{e}");
    assert!(!s.can_undo());
    assert!(
        s.clear_block(&path(&["quests", "0"]), "", &[], None, blk(0, 0, 1, 1), &[])
            .is_err()
    );
    assert_eq!(texts(&s, "id"), vec!["1", "2", "3"]);

    let mut k = skill_session();
    let levels = path(&["skills", "1", "levels"]);
    let v = k.view(&levels, 0, 100, "", None, None).unwrap();
    let all = blk(0, 0, v.rows.len(), v.columns.len());
    k.clear_block(&levels, "", &[], None, all, &[]).unwrap();
    let v = k.view(&levels, 0, 100, "", None, None).unwrap();
    assert_eq!(texts_of(&v, "id"), vec!["2"; 15]);
    let numbers: Vec<String> = (1..=15).map(|l| l.to_string()).collect();
    assert_eq!(texts_of(&v, "level"), numbers);
    assert_eq!(texts_of(&v, "power"), vec!["0"; 15]);
}

#[test]
fn a_read_only_table_refuses_paste_and_clear() {
    let mut s = session(document());
    s.rules = None;
    let e = s
        .paste_block(&quests(), "", &[], None, blk(0, 1, 1, 1), "x", &[])
        .unwrap_err();
    assert!(e.to_string().contains("read-only"), "{e}");
    let e = s
        .clear_block(&quests(), "", &[], None, blk(0, 1, 1, 1), &[])
        .unwrap_err();
    assert!(e.to_string().contains("read-only"), "{e}");
    assert!(!s.can_undo());
}

#[test]
fn blocks_refuse_an_overflowing_block() {
    let mut s = session(document());
    let e = s
        .clear_block(&quests(), "", &[], None, blk(0, usize::MAX, 1, 2), &[])
        .unwrap_err();
    assert!(e.to_string().contains("columns"), "{e}");
    assert!(
        s.copy_block(&quests(), "", &[], None, blk(0, usize::MAX, 1, 2), &[])
            .is_err()
    );
}

#[test]
fn blocks_address_the_rows_of_a_filtered_view() {
    let mut s = session(document());
    let filter = "id>1";
    assert_eq!(
        s.copy_block(&quests(), filter, &[], None, blk(0, 1, 2, 1), &[])
            .unwrap(),
        "Second Mission\r\nThird Mission"
    );
    assert_eq!(
        s.paste_block(&quests(), filter, &[], None, blk(0, 1, 1, 1), "Z", &[])
            .unwrap(),
        1
    );
    assert_eq!(
        texts(&s, "name"),
        vec!["First Mission", "Z", "Third Mission"]
    );
    let c = s
        .clear_block(&quests(), filter, &[], None, blk(1, 4, 1, 1), &[])
        .unwrap();
    assert_eq!(c.cleared, 1);
    assert_eq!(texts(&s, "previous_quest_id"), vec!["0", "9999", "0"]);
}

#[test]
fn blocks_work_in_a_scalars_list_without_a_column_step() {
    let mut s = session(document());
    let p = path(&["npcs", "0", "start_quests"]);
    assert_eq!(
        s.copy_block(&p, "", &[], None, blk(0, 0, 2, 1), &[])
            .unwrap(),
        "1\r\n2"
    );
    assert_eq!(
        s.paste_block(&p, "", &[], None, blk(0, 0, 1, 1), "7\r\n8", &[])
            .unwrap(),
        2
    );
    let v = s.view(&p, 0, 10, "", None, None).unwrap();
    let shown: Vec<_> = v.rows.iter().map(|r| r.cells[0].text.clone()).collect();
    assert_eq!(shown, vec!["7", "8", "0", "400"]);
    let c = s
        .clear_block(&p, "", &[], None, blk(0, 0, 1, 1), &[])
        .unwrap();
    assert_eq!(c.cleared, 1);
}

#[test]
fn blocks_work_in_a_struct_list() {
    let mut s = session(document());
    let p = path(&["npcs", "0", "shop_items"]);
    assert_eq!(
        s.paste_block(&p, "", &[], None, blk(1, 0, 1, 1), "3\t4", &[])
            .unwrap(),
        2
    );
    let v = s.view(&p, 0, 10, "", None, None).unwrap();
    assert_eq!(cell(&v, 1, "type").text, "3");
    assert_eq!(cell(&v, 1, "type_id").text, "4");
    let c = s
        .clear_block(&p, "", &[], None, blk(1, 0, 1, 2), &[])
        .unwrap();
    assert_eq!(c.cleared, 2);
    assert!(s.undo().unwrap());
    let v = s.view(&p, 0, 10, "", None, None).unwrap();
    assert_eq!(cell(&v, 1, "type").text, "3");
}

#[test]
fn a_ragged_clipboard_leaves_the_missing_cells_alone() {
    let mut s = session(document());
    // name and start_npc_type: row 0 gets both values, row 1 only a name.
    assert_eq!(
        s.paste_block(&quests(), "", &[], None, blk(0, 1, 1, 1), "A\t9\r\nB", &[])
            .unwrap(),
        3
    );
    assert_eq!(texts(&s, "name")[..2], ["A", "B"]);
    assert_eq!(texts(&s, "start_npc_type"), vec!["9", "7", "8"]);
}

#[test]
fn copy_block_gives_a_list_cells_summary() {
    let s = session(document());
    let v = view(&s, &["quests"], "", None);
    let summary = cell(&v, 0, "start_items").text.clone();
    assert!(!summary.is_empty());
    assert_eq!(
        s.copy_block(&quests(), "", &[], None, blk(0, 5, 1, 1), &[])
            .unwrap(),
        summary
    );
}

/// Timing, not a check: `cargo test -p studio-formats --lib --release -- --ignored --nocapture view_sorted_timing`.
/// There is no time threshold on purpose: the numbers depend on the machine; the first call builds the order, the
/// later pages (other offsets) reuse it.
#[test]
#[ignore = "timing only"]
fn view_sorted_timing_over_50000_rows() {
    let s = schema();
    let quests: Vec<Table> = (0..50_000u64)
        .map(|i| {
            row(
                &s,
                3,
                vec![
                    ("id", number(BaseType::UShort, i % 65_536)),
                    ("name", text(&format!("Quest {i}"))),
                    ("start_npc_type", number(BaseType::UByte, i % 9)),
                ],
            )
        })
        .collect();
    let session = session(row(&s, 0, vec![("quests", rows(quests))]));
    let sort = [("start_npc_type", true), ("id", false)];
    let mut ms = Vec::new();
    for i in 0..5 {
        let t = std::time::Instant::now();
        let v = session
            .view_sorted(&path(&["quests"]), i * 60, 60, "", &sort, None)
            .unwrap();
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(v.matched, 50_000);
    }
    println!("view_sorted, 50000 rows, two keys, 60-row page, ms per call: {ms:.1?}");
    let t = std::time::Instant::now();
    let all = [Span {
        top: 0,
        rows: 50_000,
    }];
    let n = session
        .rows_at(&path(&["quests"]), "", &sort, None, &all)
        .unwrap()
        .len();
    println!(
        "rows_at, 50000 rows, one span: {n} rows in {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
}

/// An order reads only the columns it compares (an edit rebuilds it, over every row); a bare word reads every cell.
#[test]
fn an_order_reads_only_its_sort_and_condition_columns() {
    let s = session(document());
    let read = |filter: &str, sort: &[(&str, bool)]| {
        let before = CELLS_SHOWN.with(std::cell::Cell::get);
        let v = s.view_sorted(&quests(), 0, 0, filter, sort, None).unwrap();
        (v.matched, CELLS_SHOWN.with(std::cell::Cell::get) - before)
    };
    assert_eq!(read("", &[("id", true)]), (3, 3));
    assert_eq!(read("", &[("id", true), ("name", false)]), (3, 6));
    assert_eq!(read("id>1", &[]), (2, 3));
    // The filtered-out row's sort cell is not read.
    assert_eq!(read("id>1", &[("name", false)]), (2, 5));
    let columns = s.view(&quests(), 0, 0, "", None, None).unwrap().columns;
    assert_eq!(read("mission", &[]), (3, 3 * columns.len()));
}

/// Columns leave deprecated fields out, so a column's number is not its field's number.
#[test]
fn an_order_reads_the_right_column_behind_a_deprecated_field() {
    let mut schema = schema();
    let name = schema.objects[3].field_index("name").unwrap();
    schema.objects[3].fields[name].deprecated = true;
    let s = session_of(*b"NPCQ", 76, schema, document());
    let order = |filter: &str, sort: &[(&str, bool)]| -> Vec<usize> {
        let v = s.view_sorted(&quests(), 0, 9, filter, sort, None).unwrap();
        assert!(v.columns.iter().all(|c| c.key != "name"));
        v.rows.iter().map(|r| r.index).collect()
    };
    // Start NPC template ids 83, 0 and 999.
    assert_eq!(order("", &[("start_npc_template_id", false)]), [1, 0, 2]);
    assert_eq!(order("start_npc_template_id>50", &[("id", true)]), [2, 0]);
}

/// An ITEM list of 50,000 rows of `width` columns, for the timings.
pub(super) fn many_items(width: usize) -> Session {
    let ubyte = ty(BaseType::UByte, BaseType::None, -1);
    let ushort = ty(BaseType::UShort, BaseType::None, -1);
    let bytes = ty(BaseType::Vector, BaseType::UByte, -1);
    let extra: Vec<String> = (6..width).map(|k| format!("extra_{k:03}")).collect();
    let mut fields: Vec<(&str, Type)> = vec![
        ("key", ushort),
        ("icon", ubyte),
        ("model", ubyte),
        ("family", ubyte),
        ("jobs", bytes),
        ("name_text", bytes),
    ];
    fields.extend(extra.iter().map(|k| (k.as_str(), ushort)));
    let schema = Schema {
        objects: vec![
            table_object(
                "ItemTable",
                &[("items", ty(BaseType::Vector, BaseType::Obj, 1))],
            ),
            table_object("Item", &fields),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    };
    let list = |b: Vec<u8>| {
        Value::Vector(Vector::Scalars {
            base: BaseType::UByte,
            bytes: b,
        })
    };
    let items = (0..50_000u64)
        .map(|i| {
            let mut v = vec![
                ("key", number(BaseType::UShort, 0x0100 + i)),
                ("icon", number(BaseType::UByte, 1 + i % 64)),
                ("model", number(BaseType::UByte, i % 40)),
                ("family", number(BaseType::UByte, i % 6)),
                (
                    "jobs",
                    list((0..6).map(|j| u8::from((i >> j) & 1 == 1)).collect()),
                ),
                ("name_text", list(format!("Item {i}").into_bytes())),
            ];
            v.extend(
                extra
                    .iter()
                    .map(|k| (k.as_str(), number(BaseType::UShort, i % 1000))),
            );
            row(&schema, 1, v)
        })
        .collect();
    let root = row(&schema, 0, vec![("items", rows(items))]);
    session_of(*b"ITEM", 78, schema, root)
}

/// Timing, not a check: `cargo test -p studio-formats --lib --release -j 6 -- --ignored --nocapture item_view_timing`.
/// An ITEM list of 50,000 rows (14 and 100 columns) read as the app reads it: a label source with a cache key (row
/// names, value labels, icons), a 60-row page unsorted and sorted, the typed commit's one-row count check, `rows_at`
/// and `positions_of` before and after an edit. It compiles unchanged on the earlier code.
#[test]
#[ignore = "timing only"]
fn item_view_timing_over_50000_rows() {
    struct Keyed;
    impl LabelSource for Keyed {
        fn label(&self, _: Target, _: u64) -> Option<Label> {
            None
        }
        fn cache_key(&self) -> Option<u64> {
            Some(1)
        }
    }
    let ms = |t: std::time::Instant| (t.elapsed().as_secs_f64() * 10_000.0).round() / 10.0;
    for width in [14usize, 100] {
        let mut s = many_items(width);
        let p = path(&["items"]);
        let labels: Option<&dyn LabelSource> = Some(&Keyed);
        for (name, sort, value) in [
            ("unsorted", &[][..], "39"),
            (
                "sorted model desc, key",
                &[("model", true), ("key", false)][..],
                "38",
            ),
        ] {
            let builds = s.order_builds();
            let mut pages = Vec::new();
            for k in 0..5 {
                let t = std::time::Instant::now();
                let v = s.view_sorted(&p, k * 60, 60, "", sort, labels).unwrap();
                pages.push(ms(t));
                assert_eq!((v.matched, v.rows.len()), (50_000, 60));
            }
            let t = std::time::Instant::now();
            s.view_sorted(&p, 0, 1, "", &[], labels).unwrap();
            let count = ms(t);
            let t = std::time::Instant::now();
            let at = s
                .rows_at(&p, "", sort, labels, &[Span { top: 0, rows: 3 }])
                .unwrap();
            let rows_at = ms(t);
            s.set(&path(&["items", "5", "model"]), value).unwrap();
            let t = std::time::Instant::now();
            s.positions_of(&p, "", sort, labels, &at).unwrap();
            let positions = ms(t);
            let t = std::time::Instant::now();
            s.view_sorted(&p, 0, 60, "", sort, labels).unwrap();
            let after = ms(t);
            println!(
                "ITEM {width} cols, 50000 rows, {name}: page ms {pages:?}; count check {count}; rows_at {rows_at}; \
                 after an edit: positions_of {positions}, page {after}; order builds {}",
                s.order_builds() - builds
            );
        }
    }
}

#[test]
fn rows_at_maps_view_positions_to_rows() {
    let s = session(document());
    let spans = [Span { top: 0, rows: 1 }, Span { top: 2, rows: 1 }];
    assert_eq!(
        s.rows_at(&quests(), "", &[("id", true)], None, &spans)
            .unwrap(),
        vec![2, 0]
    );
}
#[test]
fn rows_at_lists_overlapping_spans_once() {
    let s = session(document());
    let spans = [Span { top: 0, rows: 2 }, Span { top: 1, rows: 2 }];
    assert_eq!(
        s.rows_at(&quests(), "", &[], None, &spans).unwrap(),
        vec![0, 1, 2]
    );
}
#[test]
fn rows_at_refuses_a_span_past_the_view() {
    let s = session(document());
    assert!(
        s.rows_at(&quests(), "", &[], None, &[Span { top: 2, rows: 2 }])
            .is_err()
    );
    assert!(
        s.rows_at(
            &quests(),
            "",
            &[],
            None,
            &[Span {
                top: usize::MAX,
                rows: 2
            }]
        )
        .is_err()
    );
}
#[test]
fn rows_at_reaches_rows_the_grid_never_loaded() {
    let mut root = document();
    set_quest_count(&mut root, 700);
    let s = session(root);
    let rows = s
        .rows_at(
            &quests(),
            "",
            &[("id", true)],
            None,
            &[Span { top: 0, rows: 700 }],
        )
        .unwrap();
    assert_eq!((rows.len(), rows[0]), (700, 699));
}
#[test]
fn rows_at_reuses_the_cached_order() {
    let s = session(document());
    s.view_sorted(&quests(), 0, 10, "", &[("id", true)], None)
        .unwrap();
    let before = s.order_builds();
    s.rows_at(
        &quests(),
        "",
        &[("id", true)],
        None,
        &[Span { top: 0, rows: 3 }],
    )
    .unwrap();
    assert_eq!(s.order_builds(), before);
}
#[test]
fn positions_of_follows_the_sort_and_the_filter() {
    let s = session(document());
    let p = s
        .positions_of(
            &quests(),
            "start_npc_type=8",
            &[("id", true)],
            None,
            &[0, 1, 2, 99],
        )
        .unwrap();
    assert_eq!(p, vec![Some(1), None, Some(0), None]);
}

#[test]
fn filter_starts_with_compares_the_start_only() {
    let s = session(document());
    let v = s
        .view_sorted(&quests(), 0, 10, "name^=\"se\"", &[], None)
        .unwrap();
    assert_eq!(matched(&v), vec![1]);
}
#[test]
fn filter_quoted_values_may_hold_commas_and_quotes() {
    let mut s = session(document());
    s.set(&path(&["quests", "0", "name"]), "Hello, \"World\"")
        .unwrap();
    let v = s
        .view_sorted(&quests(), 0, 10, "name=\"hello, \"\"world\"\"\"", &[], None)
        .unwrap();
    assert_eq!(matched(&v), vec![0]);
}
#[test]
fn filter_empty_and_not_empty_text() {
    let s = session(document());
    let npcs = path(&["npcs"]);
    assert_eq!(
        matched(&s.view_sorted(&npcs, 0, 10, "name=\"\"", &[], None).unwrap()),
        vec![1]
    );
    assert_eq!(
        matched(
            &s.view_sorted(&npcs, 0, 10, "name!=\"\"", &[], None)
                .unwrap()
        ),
        vec![0]
    );
}
#[test]
fn filter_quoted_plain_words_are_one_search_word() {
    let s = session(document());
    let v = s
        .view_sorted(&quests(), 0, 10, "\"d mission\"", &[], None)
        .unwrap();
    assert_eq!(matched(&v), vec![1, 2]);
    assert_eq!(v.search, vec!["d mission".to_owned()]);
}
/// The quests are (id, npc type, previous): (1, 8, 0), (2, 7, 9999), (3, 8, 65535).
#[test]
fn filter_expressions_join_conditions_with_and_or_not_and_brackets() {
    let s = session(document());
    let rows = |filter: &str| {
        let v = s.view_sorted(&quests(), 0, 10, filter, &[], None).unwrap();
        assert_eq!(v.filter_problems, vec![], "{filter}");
        matched(&v)
    };
    assert_eq!(rows("id>=2 && start_npc_type=8"), vec![2]);
    assert_eq!(rows("start_npc_type=8 && (id=1 || id=3)"), vec![0, 2]);
    assert_eq!(
        rows("id>=2 && (start_npc_type=7 || previous_quest_id=65535)"),
        vec![1, 2]
    );
    // && binds before ||, as in the languages it is taken from.
    assert_eq!(rows("id=1 || id=2 && start_npc_type=8"), vec![0]);
    assert_eq!(rows("(id=1 || id=2) && start_npc_type=8"), vec![0]);
    assert_eq!(rows("!(start_npc_type=8)"), vec![1]);
    assert_eq!(rows("!(id=1 || id=3) || id=3"), vec![1, 2]);
    assert_eq!(rows("((id=2))"), vec![1]);
    // Text values, quoted or not, and the other parts of the filter beside it.
    assert_eq!(rows("name~\"d mission\" && id<3"), vec![1]);
    assert_eq!(rows("name^=third && id>0, mission"), vec![2]);
    assert_eq!(rows("id>1 && id<4, start_npc_type=8"), vec![2]);
    // A list inside the row, as a condition reads it.
    assert_eq!(rows("id<3 && start_items[0].type=1"), vec![0]);
}

/// What was a filter before `&&` and brackets still finds what it found.
#[test]
fn filters_written_before_expressions_read_as_they_did() {
    let mut s = session(document());
    s.set(&path(&["quests", "0", "name"]), "Rock && Roll (live)")
        .unwrap();
    let rows = |s: &Session, filter: &str| {
        let v = s.view_sorted(&quests(), 0, 10, filter, &[], None).unwrap();
        (matched(&v), v.filter_problems.len(), v.search)
    };
    assert_eq!(
        rows(&s, "rock && roll"),
        (vec![0], 0, vec!["rock && roll".to_owned()])
    );
    assert_eq!(rows(&s, "(live)"), (vec![0], 0, vec!["(live)".to_owned()]));
    assert_eq!(rows(&s, "name~\"rock && roll\""), (vec![0], 0, vec![]));
    assert_eq!(rows(&s, "name~(live)"), (vec![0], 0, vec![]));
    assert_eq!(rows(&s, "id=1 || id=3"), (vec![0, 2], 0, vec![]));
    assert_eq!(
        rows(&s, "*~\"third\" || id=1"),
        (vec![0, 2], 0, vec!["third".to_owned()])
    );
    // A value with && in it and no quotes: the rows it found, and a word about how it reads now.
    assert_eq!(rows(&s, "name~rock && roll"), (vec![0], 1, vec![]));
}

/// `:edited` leaves the rows that hold a change since the last save, beside the filter's other parts. A save empties
/// it though the document is the same, and so does taking the change back.
#[test]
fn filter_edited_leaves_the_rows_changed_since_the_last_save() {
    let mut s = session(document());
    let rows = |s: &Session, filter: &str| {
        let v = s.view_sorted(&quests(), 0, 10, filter, &[], None).unwrap();
        assert_eq!(v.filter_problems, vec![], "{filter}");
        (matched(&v), v.matched)
    };
    let none = (Vec::<usize>::new(), 0);
    assert_eq!(rows(&s, ":edited"), none, "a table as it was opened");
    assert_eq!(rows(&s, "").0, vec![0, 1, 2]);

    s.set(&path(&["quests", "1", "previous_quest_id"]), "7")
        .unwrap();
    assert_eq!(rows(&s, ":edited"), (vec![1], 1));
    assert_eq!(rows(&s, ":EDITED"), (vec![1], 1), "any case");
    assert_eq!(rows(&s, " :edited "), (vec![1], 1), "as a part, trimmed");
    // A value inside a row's own list is a change of that row.
    s.set(&path(&["quests", "0", "start_items", "0", "type_id"]), "9")
        .unwrap();
    assert_eq!(rows(&s, ":edited"), (vec![0, 1], 2));
    // Beside the other parts every part must hold, in any order; sorted like any other view.
    assert_eq!(rows(&s, ":edited, id>=2"), (vec![1], 1));
    assert_eq!(rows(&s, "start_npc_type=8, :edited"), (vec![0], 1));
    assert_eq!(rows(&s, "second, :edited"), (vec![1], 1));
    assert_eq!(rows(&s, ":edited, third"), none);
    let sorted = s
        .view_sorted(&quests(), 0, 10, ":edited", &[("id", true)], None)
        .unwrap();
    assert_eq!(matched(&sorted), vec![1, 0]);
    // Inside a row, the part asks for the rows of that list.
    let inside = path(&["quests", "0", "start_items"]);
    let items =
        |s: &Session| matched(&s.view_sorted(&inside, 0, 10, ":edited", &[], None).unwrap());
    assert_eq!(items(&s), vec![0]);

    // An added row is one, and gone again when it is removed.
    let added = s.insert_row(&quests(), None, None).unwrap();
    assert_eq!(added, 3);
    assert_eq!(rows(&s, ":edited"), (vec![0, 1, 3], 3));
    s.remove_rows(&quests(), &[3]).unwrap();
    assert_eq!(rows(&s, ":edited"), (vec![0, 1], 2));
    // A removed row is in no list, and the rows after it are found at the places they have now.
    let npcs = path(&["npcs"]);
    let of_npcs =
        |s: &Session| matched(&s.view_sorted(&npcs, 0, 10, ":edited", &[], None).unwrap());
    s.set(&path(&["npcs", "1", "name"]), "Second").unwrap();
    assert_eq!(of_npcs(&s), vec![1]);
    s.remove_rows(&npcs, &[0]).unwrap();
    assert_eq!(of_npcs(&s), vec![0]);
    assert_eq!(s.changed_rows(&npcs).unwrap(), HashSet::from([0]));
    assert_eq!(s.changed_rows(&quests()).unwrap(), HashSet::from([0, 1]));

    // Saved: no row holds a change, though the document is the one it was (the order kept for the view is not used).
    let revision = s.revision();
    s.mark_saved();
    assert_eq!(s.revision(), revision);
    assert_eq!(rows(&s, ":edited"), none);
    assert_eq!(of_npcs(&s), Vec::<usize>::new());
    assert_eq!(rows(&s, "").1, 3);
    // A change after the save, and taken back again.
    s.set(&path(&["quests", "1", "previous_quest_id"]), "8")
        .unwrap();
    assert_eq!(rows(&s, ":edited"), (vec![1], 1));
    assert!(s.undo().unwrap());
    assert_eq!(rows(&s, ":edited"), none);
    // Undone past the save, the open rows differ from the saved ones again: the removed row is back, unsaved.
    assert!(s.undo().unwrap());
    assert_eq!(of_npcs(&s), vec![0]);
    assert_eq!(rows(&s, ":edited"), none);
}

/// A row removed from a list inside a row is a change of that row; `:edited` is a part of its own, never a word, a
/// value or a side of `||`.
#[test]
fn filter_edited_counts_a_row_removed_inside_and_reads_as_a_part_only() {
    let mut s = session(document());
    let rows = |s: &Session, filter: &str| {
        matched(&s.view_sorted(&quests(), 0, 10, filter, &[], None).unwrap())
    };
    let goods = path(&["npcs", "0", "shop_items"]);
    s.remove_rows(&goods, &[1]).unwrap();
    assert_eq!(
        s.changed_rows(&path(&["npcs"])).unwrap(),
        HashSet::from([0])
    );
    assert_eq!(
        s.changed_rows(&goods).unwrap(),
        HashSet::new(),
        "in its own list the removed row is no row, and the rows after it did not change"
    );
    assert_eq!(rows(&s, ":edited"), Vec::<usize>::new());
    // Quoted, it is the plain word it always was; so is a longer word and a side of `||`.
    s.set(&path(&["quests", "2", "name"]), "an :edited name")
        .unwrap();
    assert_eq!(rows(&s, "\":edited\""), vec![2]);
    assert_eq!(rows(&s, ":edited name"), vec![2]);
    assert_eq!(rows(&s, "name~:edited"), vec![2]);
    assert_eq!(rows(&s, ":edited"), vec![2], "and the part itself");
    let seen = |s: &Session, list: &[Step], filter: &str| {
        let v = s.view_sorted(list, 0, 10, filter, &[], None).unwrap();
        let said: Vec<String> = (v.filter_problems.iter())
            .map(|p| format!("{}..{} {}", p.from, p.to, p.message))
            .collect();
        (matched(&v), said)
    };
    assert_eq!(seen(&s, &path(&["npcs"]), ":edited").0, vec![0]);
    // As a side of `||` or `&&`, or in brackets, it is plain text and finds no row: the list says it was not the part.
    for text in [
        ":edited || id=1",
        "(:edited)",
        "id=1 && :Edited",
        "!( :edited )",
    ] {
        let (_, said) = seen(&s, &quests(), text);
        assert!(
            said.iter().any(|p| p.contains("a part of its own")),
            "{text}: {said:?}"
        );
    }
    for text in [
        ":edited",
        ":edited name",
        "\":edited\" || id=1",
        "name~:edited",
    ] {
        assert_eq!(seen(&s, &quests(), text).1, Vec::<String>::new(), "{text}");
    }

    // A list of single values has no rows to tell apart: none is found, and the place of the part is given with why.
    let ids = path(&["npcs", "0", "start_quests"]);
    s.set(&ids, "1 2").unwrap();
    let (found, said) = seen(&s, &ids, "1, :EDITED ");
    assert_eq!(found, Vec::<usize>::new());
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("3..10 :edited is for lists of rows"),
        "{said:?}"
    );

    // Saved, and that saved copy taken back: the changes since are none, and the list says what that leaves unknown.
    s.mark_saved();
    assert_eq!(seen(&s, &quests(), ":edited"), (vec![], vec![]));
    s.mark_unsaved();
    let (found, said) = seen(&s, &quests(), ":edited");
    assert_eq!(found, Vec::<usize>::new());
    assert!(
        said.len() == 1 && said[0].contains("that saved copy was taken back"),
        "{said:?}"
    );
    s.set(&path(&["quests", "0", "previous_quest_id"]), "5")
        .unwrap();
    assert_eq!(seen(&s, &quests(), ":edited").0, vec![0]);
}

/// The rows that hold a change are found once for a document and a list: a word typed beside `:edited` builds another
/// order and does not compare the whole document again; an edit and a save do.
#[test]
fn filter_edited_finds_the_changed_rows_once_for_each_state_of_the_table() {
    let mut s = session(document());
    let rows = |s: &Session, filter: &str| {
        matched(&s.view_sorted(&quests(), 0, 10, filter, &[], None).unwrap())
    };
    s.set(&path(&["quests", "1", "previous_quest_id"]), "7")
        .unwrap();
    let key = |s: &Session| ChangedKey {
        revision: s.revision(),
        saved: s.saved_key(),
        path: quests(),
    };
    assert_eq!(rows(&s, ":edited"), vec![1]);
    // Kept: asked again under the same key, nothing is found anew.
    let kept = (s.views).changed(key(&s), || -> Result<HashSet<usize>> {
        panic!("found a second time")
    });
    assert_eq!(*kept.unwrap(), HashSet::from([1]));
    assert_eq!(rows(&s, ":edited, second"), vec![1]);
    assert_eq!(rows(&s, ":edited, first"), Vec::<usize>::new());
    // Another state of the table is another key: an edit, and a save (which leaves the revision as it is).
    let before = key(&s);
    s.set(&path(&["quests", "0", "previous_quest_id"]), "3")
        .unwrap();
    assert_ne!(key(&s), before);
    assert_eq!(rows(&s, ":edited"), vec![0, 1]);
    let before = key(&s);
    s.mark_saved();
    assert_ne!(key(&s), before);
    assert_eq!(rows(&s, ":edited"), Vec::<usize>::new());
}

#[test]
fn a_filter_expression_that_does_not_read_says_where_and_why() {
    let s = session(document());
    let said = |filter: &str| {
        let v = s.view_sorted(&quests(), 0, 10, filter, &[], None).unwrap();
        let p = v
            .filter_problems
            .first()
            .unwrap_or_else(|| panic!("{filter}: no problem"));
        (
            filter
                .encode_utf16()
                .skip(p.from)
                .take(p.to - p.from)
                .collect::<Vec<u16>>(),
            p.message.clone(),
        )
    };
    let at = |filter: &str| String::from_utf16(&said(filter).0).unwrap();
    assert_eq!(at("id>=2 && (start_npc_typ=8 || id=1)"), "start_npc_typ");
    assert!(
        said("id>=2 && (start_npc_typ=8 || id=1)")
            .1
            .contains("is not a column of this list")
    );
    assert_eq!(at("id>=2 && (start_npc_type=8"), "(");
    assert!(said("id>=2 && (start_npc_type=8").1.contains("not closed"));
    assert_eq!(at("id>=2 && start_npc_type=8)"), ")");
    assert_eq!(at("id>=2 && "), "&&");
    assert_eq!(at("id>=2 && && id=1"), "&&");
    assert_eq!(at("(id>=2 || )"), ")");
    assert_eq!(at("id=1 && ()"), ")");
    assert_eq!(at("id>=2 && mission"), "mission");
    assert!(said("id>=2 && mission").1.contains("after a comma"));
    assert_eq!(at("(id=1) id=2"), "id=2");
    assert_eq!(at("id@x && id=1"), "x");
    // Counted as the page counts its text: a name outside the first plane before it is two units.
    assert_eq!(at("name~\"\u{1F600}\" && (idd=1)"), "idd");
    assert_eq!(at("mission, id=1 && (idd=1)"), "idd");
    // Too deep, and too many: said, never worked through.
    let deep = format!("{}id=1{}", "(".repeat(9), ")".repeat(9));
    assert!(said(&deep).1.contains("at most 8 deep"));
    let many = vec!["id=1"; 65].join(" || ");
    assert!(
        said(&format!("({many})"))
            .1
            .contains("at most 64 conditions")
    );
    assert_eq!(
        s.view_sorted(
            &quests(),
            0,
            10,
            &format!("({})", vec!["id=1"; 64].join(" || ")),
            &[],
            None
        )
        .unwrap()
        .filter_problems,
        vec![]
    );
}

#[test]
fn view_lists_its_search_words() {
    let s = session(document());
    let v = s
        .view_sorted(&quests(), 0, 10, "Mission, id>1", &[], None)
        .unwrap();
    assert_eq!(v.search, vec!["mission".to_owned()]);
}

#[test]
fn row_maps_follow_an_edit_that_changes_the_sort_and_its_undo() {
    let mut s = session(document());
    let by_id = [("id", true)];
    let maps = |s: &Session| {
        (
            s.rows_at(&quests(), "", &by_id, None, &[Span { top: 0, rows: 3 }])
                .unwrap(),
            s.positions_of(&quests(), "", &by_id, None, &[0, 1, 2])
                .unwrap(),
        )
    };
    assert_eq!(maps(&s), (vec![2, 1, 0], vec![Some(2), Some(1), Some(0)]));
    s.set(&path(&["quests", "0", "id"]), "10").unwrap();
    assert_eq!(maps(&s), (vec![0, 2, 1], vec![Some(0), Some(2), Some(1)]));
    assert!(s.undo().unwrap());
    assert_eq!(maps(&s), (vec![2, 1, 0], vec![Some(2), Some(1), Some(0)]));
}
#[test]
fn row_maps_refuse_a_view_that_is_not_a_list() {
    let s = session(document());
    let record = path(&["quests", "0"]);
    let rows = s.rows_at(&record, "", &[], None, &[Span { top: 0, rows: 1 }]);
    assert!(
        rows.unwrap_err()
            .to_string()
            .contains("only lists have rows to map")
    );
    let at = s.positions_of(&record, "", &[], None, &[0]);
    assert!(
        at.unwrap_err()
            .to_string()
            .contains("only lists have rows to map")
    );
}

/// Names that say which labels they hold, so a view over them may keep its row order.
struct Keyed(Names, u64);

impl LabelSource for Keyed {
    fn label(&self, target: Target, key: u64) -> Option<Label> {
        self.0.label(target, key)
    }

    fn cache_key(&self) -> Option<u64> {
        Some(self.1)
    }
}

fn page(s: &Session, offset: usize, filter: &str, sort: &[(&str, bool)]) -> GridView {
    s.view_sorted(&quests(), offset, 2, filter, sort, None)
        .unwrap()
}

#[test]
fn a_second_page_of_the_same_view_reuses_the_order() {
    let s = session(document());
    let sort = [("name", true)];
    let first = page(&s, 0, "", &sort);
    assert_eq!(s.order_builds(), 1);
    let second = page(&s, 1, "", &sort);
    assert_eq!(s.order_builds(), 1, "the order was built again");
    // The same rows the uncached path gives (a fresh session builds its own order).
    let fresh = session(document());
    assert_eq!(second.matched, page(&fresh, 1, "", &sort).matched);
    assert_eq!(
        texts_of(&second, "name"),
        texts_of(&page(&fresh, 1, "", &sort), "name")
    );
    assert_eq!(
        texts_of(&first, "name"),
        texts_of(&page(&fresh, 0, "", &sort), "name")
    );
}

fn texts_of(v: &GridView, col: &str) -> Vec<String> {
    (0..v.rows.len())
        .map(|r| cell(v, r, col).text.clone())
        .collect()
}

#[test]
fn an_edit_undo_or_redo_drops_the_kept_order() {
    let mut s = session(document());
    let sort = [("name", false)];
    page(&s, 0, "", &sort);
    s.set(&path(&["quests", "1", "name"]), "Zed").unwrap();
    let v = page(&s, 0, "", &sort);
    assert_eq!(s.order_builds(), 2);
    assert_eq!(texts_of(&v, "name"), ["First Mission", "Third Mission"]);
    assert_eq!(
        texts_of(&page(&s, 1, "", &sort), "name"),
        ["Third Mission", "Zed"]
    );
    assert!(s.undo().unwrap());
    page(&s, 0, "", &sort);
    assert_eq!(s.order_builds(), 3);
    assert!(s.redo().unwrap());
    page(&s, 0, "", &sort);
    assert_eq!(s.order_builds(), 4);
    page(&s, 1, "", &sort);
    assert_eq!(s.order_builds(), 4);
}

#[test]
fn a_changed_filter_sort_path_or_code_page_builds_a_new_order() {
    let mut s = session(document());
    page(&s, 0, "", &[("name", false)]);
    page(&s, 0, "", &[("name", true)]);
    assert_eq!(s.order_builds(), 2);
    page(&s, 0, "", &[("id", true)]);
    assert_eq!(s.order_builds(), 3);
    page(&s, 0, "first", &[("id", true)]);
    assert_eq!(s.order_builds(), 4);
    s.code_page = CodePage::from_label("euc-kr").unwrap();
    page(&s, 0, "first", &[("id", true)]);
    assert_eq!(s.order_builds(), 5);
    // No filter and no sort needs no order at all.
    page(&s, 0, "", &[]);
    assert_eq!(s.order_builds(), 5);
}

#[test]
fn the_label_key_keeps_or_drops_the_order() {
    let s = session(document());
    let sort = [("name", false)];
    let at = |key: Option<u64>, offset: usize| {
        let source = Keyed(names(), key.unwrap_or(0));
        let labels: Option<&dyn LabelSource> = match key {
            Some(_) => Some(&source),
            None => Some(&names()),
        };
        s.view_sorted(&quests(), offset, 2, "", &sort, labels)
            .unwrap()
    };
    at(Some(1), 0);
    at(Some(1), 1);
    assert_eq!(s.order_builds(), 1);
    at(Some(2), 0);
    assert_eq!(s.order_builds(), 2);
    // Labels without a key, and no labels at all, are never kept (nor taken for each other).
    at(None, 0);
    at(None, 0);
    assert_eq!(s.order_builds(), 4);
    page(&s, 0, "", &sort);
    page(&s, 1, "", &sort);
    assert_eq!(s.order_builds(), 5);
}

#[test]
fn a_refused_paste_names_the_column_once() {
    let mut s = session(document());
    let b = blk(0, 4, 1, 1);
    let msg = s
        .paste_block(&quests(), "", &[], None, b, "70000", &[])
        .unwrap_err()
        .to_string();
    assert_eq!(msg.matches("previous_quest_id").count(), 1, "{msg}");
    assert!(msg.contains("row 0, previous_quest_id: "), "{msg}");
}

#[test]
fn unsaved_counts_the_steps_since_the_save() {
    let mut s = session(document());
    assert_eq!(s.unsaved(), 0);
    s.set(&path(&["quests", "0", "name"]), "A").unwrap();
    s.set(&path(&["quests", "1", "name"]), "B").unwrap();
    assert_eq!(s.unsaved(), 2);
    assert!(s.mark_saved_at(s.revision()));
    assert_eq!(s.unsaved(), 0);
    s.undo().unwrap();
    assert_eq!((s.unsaved(), s.dirty()), (1, true));
}

#[test]
fn mark_saved_at_skips_a_newer_revision() {
    let mut s = session(document());
    s.set(&path(&["quests", "0", "name"]), "A").unwrap();
    let encoded = s.revision();
    s.set(&path(&["quests", "1", "name"]), "B").unwrap(); // lands while the save runs
    assert!(!s.mark_saved_at(encoded));
    assert!(s.dirty());
}

#[test]
fn saving_keeps_the_undo_history() {
    let mut s = session(document());
    s.set(&path(&["quests", "0", "name"]), "A").unwrap();
    assert!(s.mark_saved_at(s.revision()));
    assert!(s.can_undo());
    s.undo().unwrap();
    assert_eq!(
        (texts(&s, "name")[0].as_str(), s.dirty()),
        ("First Mission", true)
    );
}

#[test]
fn find_cell_moves_row_major_over_the_displayed_columns_and_wraps() {
    let s = session(document());
    let f = |from, back| {
        s.find_cell(&quests(), "mission", &[], None, &[1, 0], from, back)
            .unwrap()
    };
    assert_eq!(f(None, false), Some((0, 0)));
    assert_eq!(f(Some((0, 0)), false), Some((1, 0)));
    assert_eq!(f(Some((2, 0)), false), Some((0, 0)));
    assert_eq!(f(Some((0, 0)), true), Some((2, 0)));
}

#[test]
fn find_cell_matches_labels() {
    let s = session(document());
    assert_eq!(
        s.find_cell(
            &quests(),
            "beika",
            &[],
            Some(&names()),
            &[0, 3],
            None,
            false
        )
        .unwrap(),
        Some((0, 1))
    );
}

#[test]
fn find_cell_crosses_pages_and_wraps_at_the_end() {
    let mut root = document();
    set_quest_count(&mut root, 700);
    let s = session(root);
    let f = |from| {
        s.find_cell(&quests(), "mission", &[], None, &[1], Some(from), false)
            .unwrap()
    };
    assert_eq!(f((299, 0)), Some((300, 0)));
    assert_eq!(f((699, 0)), Some((0, 0)));
}

#[test]
fn find_cell_needs_a_word() {
    assert!(
        session(document())
            .find_cell(&quests(), "id>1", &[], None, &[], None, false)
            .is_err()
    );
}

// ---- records: copy and paste whole rows ---------------------------------------------------------------------------

const RECORD: &str = "id\tname\tstart_npc_type\tstart_npc_template_id\tprevious_quest_id\r\n1\tFirst Mission\t8\t83\t0";

fn over(top: usize, rows: usize) -> RecordTarget {
    RecordTarget::Over {
        spans: vec![Span { top, rows }],
    }
}

#[test]
fn copy_records_writes_every_typed_column_under_a_header() {
    let s = session(document());
    assert_eq!(
        s.copy_records(&quests(), "", &[], None, &[Span { top: 0, rows: 1 }])
            .unwrap(),
        RECORD
    );
}

#[test]
fn records_copied_as_json_paste_back_as_the_same_records() {
    let mut s = session(document());
    let span = [Span { top: 0, rows: 2 }];
    let json = s
        .copy_records_json(&quests(), "", &[], None, &span)
        .unwrap();
    assert!(
        json.starts_with("[\r\n  {\"id\": 1, \"name\": \"First Mission\", \"start_npc_type\": 8, "),
        "{json}"
    );
    let before = s.copy_records(&quests(), "", &[], None, &span).unwrap();
    // Over the rows they came from: nothing changes, and no undo step is made.
    assert_eq!(
        s.paste_records(&quests(), "", &[], None, &json, &over(0, 2))
            .unwrap(),
        0
    );
    assert!(!s.can_undo());
    // As new rows: the same values under new identities, and the tab-separated copy of the two agrees but for those.
    let added = s
        .paste_records(
            &quests(),
            "",
            &[],
            None,
            &json,
            &RecordTarget::New { at: None },
        )
        .unwrap();
    assert_eq!(added, 2);
    let count = texts(&s, "name").len();
    assert_eq!(texts(&s, "name")[count - 2..], texts(&s, "name")[..2]);
    s.undo().unwrap();
    assert_eq!(
        s.copy_records(&quests(), "", &[], None, &span).unwrap(),
        before
    );
}

#[test]
fn json_records_go_through_the_same_checks_as_tab_separated_ones() {
    let mut s = session(document());
    let refused = |s: &mut Session, text: &str| {
        s.paste_records(&quests(), "", &[], None, text, &over(0, 1))
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        refused(&mut s, "[{\"nope\": 1}]"),
        "the JSON records name none of this list's columns"
    );
    assert!(
        refused(&mut s, "[{\"name\": \"A\", \"nope\": 1}]")
            .contains("columns this list does not have: nope")
    );
    assert!(
        refused(&mut s, "[{\"name\": \"A\"}, {\"name\": \"B\"}]")
            .contains("2 records for 1 selected rows")
    );
    // A number its column cannot hold: refused, and the row is as it was.
    assert!(
        s.paste_records(
            &quests(),
            "",
            &[],
            None,
            "[{\"start_npc_type\": 1.5}]",
            &over(0, 1)
        )
        .is_err()
    );
    assert!(!s.can_undo());
    // The identity stays the row's own, as with tab-separated records.
    assert_eq!(
        s.paste_records(
            &quests(),
            "",
            &[],
            None,
            "{\"id\": 99, \"name\": \"Renamed\"}",
            &over(2, 1)
        )
        .unwrap(),
        1
    );
    assert_eq!(texts(&s, "id"), vec!["1", "2", "3"]);
    assert_eq!(texts(&s, "name")[2], "Renamed");
}

#[test]
fn paste_records_over_keeps_the_identity_field() {
    let mut s = session(document());
    assert_eq!(
        s.paste_records(&quests(), "", &[], None, RECORD, &over(2, 1))
            .unwrap(),
        1
    );
    assert_eq!(texts(&s, "id"), vec!["1", "2", "3"]);
    assert_eq!(
        (
            texts(&s, "name")[2].as_str(),
            texts(&s, "previous_quest_id")[2].as_str()
        ),
        ("First Mission", "0")
    );
}

#[test]
fn paste_records_over_lands_on_the_sorted_rows() {
    let mut s = session(document());
    s.paste_records(
        &quests(),
        "",
        &[("id", true)],
        None,
        "name\r\nZ",
        &over(0, 1),
    )
    .unwrap();
    assert_eq!(
        texts(&s, "name"),
        vec!["First Mission", "Second Mission", "Z"]
    );
}

#[test]
fn paste_records_one_record_fills_every_selected_row() {
    let mut s = session(document());
    assert_eq!(
        s.paste_records(&quests(), "", &[], None, "name\r\nZ", &over(0, 3))
            .unwrap(),
        3
    );
    assert_eq!(texts(&s, "name"), vec!["Z", "Z", "Z"]);
}

#[test]
fn paste_records_refuses_counts_headers_and_columns_it_cannot_place() {
    let mut s = session(document());
    assert!(
        s.paste_records(&quests(), "", &[], None, "name\r\nA\r\nB", &over(0, 3))
            .is_err()
    );
    assert!(
        s.paste_records(&quests(), "", &[], None, "Z\tY", &over(0, 1))
            .unwrap_err()
            .to_string()
            .contains("first line")
    );
    assert!(
        s.paste_records(&quests(), "", &[], None, "name\tnope\r\nA\t1", &over(0, 1))
            .unwrap_err()
            .to_string()
            .contains("nope")
    );
}

#[test]
fn paste_records_over_is_all_or_nothing() {
    let mut s = session(document());
    let text = "name\tprevious_quest_id\r\nA\t5\r\nB\t70000";
    assert!(
        s.paste_records(&quests(), "", &[], None, text, &over(0, 2))
            .is_err()
    );
    assert_eq!(
        texts(&s, "name"),
        vec!["First Mission", "Second Mission", "Third Mission"]
    );
    assert!(!s.can_undo());
}

#[test]
fn paste_records_as_new_rows_is_one_undo_step() {
    let mut s = session(document());
    let text = "name\tprevious_quest_id\r\nNew A\t1\r\nNew B\t2";
    assert_eq!(
        s.paste_records(
            &quests(),
            "",
            &[],
            None,
            text,
            &RecordTarget::New { at: None }
        )
        .unwrap(),
        2
    );
    assert_eq!(texts(&s, "id"), vec!["1", "2", "3", "4", "5"]);
    assert_eq!(texts(&s, "name")[4], "New B");
    s.undo().unwrap();
    assert_eq!(texts(&s, "id").len(), 3);
}

#[test]
fn paste_records_bumps_the_revision_so_a_cached_view_refreshes() {
    let mut s = session(document());
    s.view_sorted(&quests(), 0, 10, "", &[("name", false)], None)
        .unwrap(); // caches the order for this revision
    let before = s.revision();
    s.paste_records(
        &quests(),
        "",
        &[("name", false)],
        None,
        "name\r\nZ",
        &over(0, 1),
    )
    .unwrap();
    assert!(s.revision() > before);
    assert_eq!(
        texts(&s, "name"),
        vec!["Z", "Second Mission", "Third Mission"]
    );
    s.paste_records(
        &quests(),
        "",
        &[],
        None,
        "name\r\nN",
        &RecordTarget::New { at: None },
    )
    .unwrap();
    assert!(s.revision() > before + 1);
}

#[test]
fn is_header_row_needs_one_known_key() {
    assert!(is_header_row(
        &["".into(), " Name ".into()],
        &["id", "name"]
    ));
    assert!(!is_header_row(&["1".into(), "A".into()], &["id", "name"]));
}

#[test]
fn paste_records_as_new_refuses_whole() {
    let mut s = session(document());
    let text = "name\tprevious_quest_id\r\nNew A\t1\r\nNew B\t70000";
    assert!(
        s.paste_records(
            &quests(),
            "",
            &[],
            None,
            text,
            &RecordTarget::New { at: None }
        )
        .is_err()
    );
    assert_eq!(texts(&s, "id").len(), 3);
    assert!(!s.can_undo());
}

/// A refused paste (over rows or as new rows) leaves the whole document, the undo steps and the redo steps as they
/// were, and names the record and column it refused.
#[test]
fn paste_records_refusal_leaves_the_document_and_history_unchanged() {
    let mut s = session(document());
    s.set(&path(&["quests", "0", "name"]), "Kept").unwrap();
    s.set(&path(&["quests", "1", "name"]), "Undone").unwrap();
    s.undo().unwrap();
    let root = format!("{:?}", s.doc.root);
    let text = "name\tprevious_quest_id\r\nA\t5\r\nB\t70000";
    for target in [over(0, 2), RecordTarget::New { at: None }] {
        let e = s
            .paste_records(&quests(), "", &[], None, text, &target)
            .unwrap_err()
            .to_string();
        assert!(e.starts_with("record 2, previous_quest_id: "), "{e}");
        assert_eq!(format!("{:?}", s.doc.root), root);
        assert_eq!((s.undo.len(), s.redo.len()), (1, 1));
    }
    assert!(s.redo().unwrap());
    assert_eq!(texts(&s, "name")[1], "Undone");
}

/// A header that names a column twice is refused: which value is kept would depend on the row. Nothing changes.
#[test]
fn paste_records_refuses_a_column_named_twice() {
    let mut s = session(document());
    let text = "name\tName\r\nA\tFirst Mission";
    for target in [over(0, 1), RecordTarget::New { at: None }] {
        let e = s
            .paste_records(&quests(), "", &[], None, text, &target)
            .unwrap_err()
            .to_string();
        assert_eq!(e, "column name appears twice in the header");
    }
    assert_eq!(
        texts(&s, "name"),
        vec!["First Mission", "Second Mission", "Third Mission"]
    );
    assert!(!s.can_undo());
}

/// Every record line holds one value per header cell and no value under a blank header cell; a blank line is no
/// record. Otherwise the paste is refused by line (the header is line 1) and nothing changes, over rows or as new.
#[test]
fn paste_records_refuses_uneven_and_blank_lines() {
    let mut s = session(document());
    let root = format!("{:?}", s.doc.root);
    for (text, rows, why) in [
        (
            "name\tprevious_quest_id\r\nA\t1\t9",
            1,
            "line 2 has 3 values, the header has 2",
        ),
        (
            "name\tprevious_quest_id\r\nA\t1\r\nB",
            2,
            "line 3 has 1 value, the header has 2",
        ),
        ("name\r\nA\r\n\r\nB", 3, "line 3 is blank"),
        (
            "name\t\r\nA\tlost",
            1,
            "line 2: value 2 has no column (its header cell is blank)",
        ),
    ] {
        for target in [over(0, rows), RecordTarget::New { at: None }] {
            let e = s
                .paste_records(&quests(), "", &[], None, text, &target)
                .unwrap_err()
                .to_string();
            assert_eq!(e, why);
            assert_eq!(format!("{:?}", s.doc.root), root);
            assert!(!s.can_undo());
        }
    }
    // A blank header cell over empty values, and a final line break, are fine.
    let text = "name\t\r\nZ\t\r\n";
    assert_eq!(
        s.paste_records(&quests(), "", &[], None, text, &over(0, 1))
            .unwrap(),
        1
    );
    assert_eq!(texts(&s, "name")[0], "Z");
}

// ---- record paste over a nested list: a skill level's id and level ------------------------------------------------

/// SkillTable 0, SkillGroup 1, Skill 2 (one level): the real SKIL objects' names, so the real rules apply (a group's
/// levels repeat its id and their own level).
fn skill_schema() -> Schema {
    let ubyte = ty(BaseType::UByte, BaseType::None, -1);
    let ushort = ty(BaseType::UShort, BaseType::None, -1);
    let string = ty(BaseType::String, BaseType::None, -1);
    let list = |object| ty(BaseType::Vector, BaseType::Obj, object);
    Schema {
        objects: vec![
            table_object(
                "SkillTable",
                &[("skills", list(1)), ("npc_skills", list(1))],
            ),
            table_object("SkillGroup", &[("id", ushort), ("levels", list(2))]),
            table_object(
                "Skill",
                &[
                    ("id", ushort),
                    ("level", ubyte),
                    ("name", string),
                    ("power", ushort),
                    ("icon", ushort),
                ],
            ),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    }
}

/// Skills 1 and 2, each with 15 levels named `S{id} Lv{level}` whose power is `10 * id + level`.
fn skill_session() -> Session {
    let s = skill_schema();
    let group = |id: u64| {
        let levels = (1..=15)
            .map(|level| {
                row(
                    &s,
                    2,
                    vec![
                        ("id", number(BaseType::UShort, id)),
                        ("level", number(BaseType::UByte, level)),
                        ("name", text(&format!("S{id} Lv{level}"))),
                        ("power", number(BaseType::UShort, 10 * id + level)),
                        ("icon", number(BaseType::UShort, 10 + level / 3)),
                    ],
                )
            })
            .collect();
        row(
            &s,
            1,
            vec![
                ("id", number(BaseType::UShort, id)),
                ("levels", rows(levels)),
            ],
        )
    };
    let root = row(
        &s,
        0,
        vec![
            ("skills", rows(vec![group(1), group(2)])),
            ("npc_skills", rows(Vec::new())),
        ],
    );
    session_of(*b"SKIL", 0x0BAD_F010, s, root)
}

/// Icon choices on a skill's levels name the other levels that use a cell, by their own names.
#[test]
fn icon_choices_of_a_skill_level_name_the_other_levels_that_share_a_cell() {
    let s = skill_session();
    let c = s
        .icon_choices(&path(&["skills", "0", "levels"]), 0, None)
        .unwrap();
    let ten = c.choices.iter().find(|x| x.value == 10).unwrap();
    assert_eq!(ten.users, vec!["S1 Lv2".to_owned()]);
}

/// A record paste over a skill's levels never writes the fields that key them (the skill's id and the level's own
/// number): skill 1's levels over skill 2's, or level 1 over levels 2..15, write only the other values.
#[test]
fn paste_records_over_skill_levels_keeps_their_id_and_level() {
    let mut s = skill_session();
    let levels = |g: &str| path(&["skills", g, "levels"]);
    let numbers = (1..=15).map(|l| l.to_string()).collect::<Vec<_>>();
    let all = s
        .copy_records(&levels("0"), "", &[], None, &[Span { top: 0, rows: 15 }])
        .unwrap();
    assert_eq!(
        s.paste_records(&levels("1"), "", &[], None, &all, &over(0, 15))
            .unwrap(),
        15
    );
    let b = view(&s, &["skills", "1", "levels"], "", None);
    assert_eq!(texts_of(&b, "id"), vec!["2"; 15]);
    assert_eq!(texts_of(&b, "level"), numbers);
    assert_eq!(
        (
            texts_of(&b, "name")[1].as_str(),
            texts_of(&b, "power")[1].as_str()
        ),
        ("S1 Lv2", "12")
    );
    let first = s
        .copy_records(&levels("0"), "", &[], None, &[Span { top: 0, rows: 1 }])
        .unwrap();
    assert_eq!(
        s.paste_records(&levels("0"), "", &[], None, &first, &over(1, 14))
            .unwrap(),
        14
    );
    let a = view(&s, &["skills", "0", "levels"], "", None);
    assert_eq!(texts_of(&a, "id"), vec!["1"; 15]);
    assert_eq!(texts_of(&a, "level"), numbers);
    assert_eq!(texts_of(&a, "name"), vec!["S1 Lv1"; 15]);
    let issues = s.validate();
    assert!(
        issues
            .iter()
            .all(|i| !i.message.contains("buffs and effects")),
        "{issues:?}"
    );
}

/// A view names the fields that identify its rows, which a record paste never writes and an erase keeps: a root list's
/// identity field, a skill level's id and level, and none for a list with neither.
#[test]
fn views_name_the_fields_that_identify_their_rows() {
    let skills = skill_session();
    assert_eq!(
        view(&skills, &["skills"], "", None).protected_fields,
        vec!["id"]
    );
    let levels = view(&skills, &["skills", "1", "levels"], "", None);
    assert_eq!(levels.protected_fields, vec!["id", "level"]);
    let quests = session(document());
    assert_eq!(
        view(&quests, &["quests"], "", None).protected_fields,
        vec!["id"]
    );
    let items = view(&quests, &["quests", "0", "start_items"], "", None);
    assert!(items.protected_fields.is_empty());
}

// ---- import and export: CSV and TSV files ---------------------------------------------------------------------------

fn plan(
    s: &Session,
    text: &str,
    header: Option<bool>,
    mapping: Option<&[Option<String>]>,
) -> ImportPlan {
    s.import_plan(&quests(), text, TableFormat::Csv, header, mapping)
        .unwrap()
}

#[test]
fn import_plan_changes_nothing_and_counts_the_cells() {
    let s = session(document());
    let before = s.revision();
    let p = plan(
        &s,
        "#,id,name\n0,1,Renamed\n1,2,Second Mission\n",
        None,
        None,
    );
    assert!(p.header);
    assert_eq!((p.rows, p.changes, p.key.as_deref()), (2, 1, Some("#")));
    assert!(p.problems.is_empty());
    assert_eq!(s.revision(), before);
}

#[test]
fn import_plan_without_a_header_maps_nothing_until_told() {
    let s = session(document());
    let p = plan(&s, "0,1,Renamed\n", None, None);
    assert!(!p.header && p.columns.iter().all(|c| c.target.is_none()));
    assert!(p.problems[0].message.contains("#"));
    let m = [
        Some("#".to_owned()),
        Some("id".to_owned()),
        Some("name".to_owned()),
    ];
    assert_eq!(plan(&s, "0,1,Renamed\n", Some(false), Some(&m)).changes, 1);
}

#[test]
fn import_matches_rows_by_the_identity_field() {
    let mut s = session(document());
    assert_eq!(
        s.import_apply(
            &quests(),
            "id,name\n3,Third Renamed\n",
            TableFormat::Csv,
            None,
            None
        )
        .unwrap(),
        1
    );
    assert_eq!(texts(&s, "name")[2], "Third Renamed");
}

#[test]
fn import_plan_lists_every_refused_line() {
    let s = session(document());
    let p = plan(
        &s,
        "#,id,previous_quest_id\n0,1,70000\n1,2,5\n2,3,abc\n9,9,1\n1,2,6\n",
        None,
        None,
    );
    let lines: Vec<usize> = p.problems.iter().map(|x| x.line).collect();
    assert_eq!(lines, vec![2, 4, 5, 6]);
    assert!(p.problems[2].message.contains("no row 9"));
    assert!(p.problems[3].message.contains("already set by line 3"));
}

#[test]
fn import_problems_cite_file_lines_across_a_multi_line_record() {
    let s = session(document());
    // line 1 header, lines 2-3 one quoted record, line 4 the bad row
    let p = plan(
        &s,
        "#,id,name,previous_quest_id\n0,1,\"two\nlines\",1\n1,2,B,70000\n",
        None,
        None,
    );
    assert_eq!(
        p.problems.iter().map(|x| x.line).collect::<Vec<_>>(),
        vec![4]
    );
}

#[test]
fn import_apply_is_all_or_nothing_and_one_undo_step() {
    let mut s = session(document());
    assert!(
        s.import_apply(
            &quests(),
            "#,id,name\n0,1,A\n1,2,\"B\"\n9,9,C\n",
            TableFormat::Csv,
            None,
            None
        )
        .is_err()
    );
    assert!(!s.can_undo());
    assert_eq!(
        s.import_apply(
            &quests(),
            "#,id,name\n0,1,\"A, the first\"\n1,2,B\n",
            TableFormat::Csv,
            None,
            None
        )
        .unwrap(),
        2
    );
    assert_eq!(texts(&s, "name")[0], "A, the first");
    s.undo().unwrap();
    assert_eq!(texts(&s, "name")[..2], ["First Mission", "Second Mission"]);
}

#[test]
fn import_skips_unknown_and_list_columns_and_says_why() {
    let s = session(document());
    let p = plan(&s, "#,name,nope,start_items\n0,A,1,[2]\n", None, None);
    let notes: Vec<Option<&str>> = p.columns.iter().map(|c| c.note.as_deref()).collect();
    assert_eq!(
        notes,
        vec![
            None,
            None,
            Some("not in this list"),
            Some("a list: not imported")
        ]
    );
}

#[test]
fn import_tsv_keeps_the_studio_escapes() {
    let mut s = session(document());
    s.import_apply(
        &quests(),
        "#\tid\tname\n0\t1\ta\\tb\n",
        TableFormat::Tsv,
        None,
        None,
    )
    .unwrap();
    assert_eq!(texts(&s, "name")[0], "a\tb");
}

#[test]
fn export_rows_writes_the_displayed_columns_of_the_chosen_rows() {
    let mut s = session(document());
    s.set(&path(&["quests", "0", "name"]), "Hello, \"World\"")
        .unwrap();
    let (text, n) = s
        .export_rows(
            &quests(),
            "",
            &[],
            None,
            &[1, 0],
            Some(&[Span { top: 0, rows: 1 }]),
            TableFormat::Csv,
        )
        .unwrap();
    assert_eq!(
        (text.as_str(), n),
        ("#,name,id\r\n0,\"Hello, \"\"World\"\"\",1\r\n", 1)
    );
}

/// A `#` that no longer points at the row the file was exported from (rows inserted since) is caught by the identity
/// field beside it, which an import never writes.
#[test]
fn import_checks_the_identity_field_against_the_row_and_never_writes_it() {
    let mut s = session(document());
    let p = plan(&s, "#,id,name\n0,1,A\n1,5,B\n", None, None);
    assert_eq!(
        p.columns[1].note.as_deref(),
        Some("identifies the row: never written")
    );
    assert_eq!(p.problems.len(), 1);
    assert_eq!(p.problems[0].message, "line 3: row 1 has id 2, not 5");
    assert!(
        s.import_apply(
            &quests(),
            "#,id,name\n0,1,A\n1,5,B\n",
            TableFormat::Csv,
            None,
            None
        )
        .is_err()
    );
    assert_eq!(texts(&s, "id"), vec!["1", "2", "3"]);
    assert!(!s.can_undo());
}

/// Lines that do not fit the header are named, never dropped; a column chosen twice and a mapping of the wrong size are
/// refused; only 200 problems are listed.
#[test]
fn import_refuses_uneven_lines_twice_named_columns_and_bad_mappings() {
    let s = session(document());
    let p = plan(&s, "#,id,name\n0,1\n\n1,2,B,x\n", None, None);
    let messages: Vec<&str> = p.problems.iter().map(|x| x.message.as_str()).collect();
    assert_eq!(
        messages,
        vec![
            "line 2 has 2 values, the header has 3",
            "line 3 is blank",
            "line 4 has 4 values, the header has 3"
        ]
    );
    let p = plan(&s, "#,name,Name\n0,A,B\n", None, None);
    assert_eq!(p.problems[0].message, "line 1: two columns go to name");
    let one = [Some("#".to_owned())];
    assert!(
        s.import_plan(
            &quests(),
            "0,A\n",
            TableFormat::Csv,
            Some(false),
            Some(&one)
        )
        .is_err()
    );
    let many = "#,id,name\n".to_owned() + "9,9,A\n".repeat(250).as_str();
    let p = plan(&s, &many, None, None);
    assert_eq!((p.problems.len(), p.more_problems), (200, 50));
    assert_eq!(p.sample.len(), 20);
}

/// A quote that is never closed would fold the rest of the file into one cell: the plan names the line it opened on,
/// and nothing is imported.
#[test]
fn import_refuses_a_quote_never_closed() {
    let mut s = session(document());
    let text = "#,id,name\n0,1,\"Sword\n1,2,Axe\n2,3,Helm\n";
    let p = plan(&s, text, None, None);
    assert_eq!(
        p.problems.first().map(|x| x.message.as_str()),
        Some("line 2: a quote opened here is never closed")
    );
    assert!(
        s.import_apply(&quests(), text, TableFormat::Csv, None, None)
            .is_err()
    );
    assert_eq!(texts(&s, "name")[0], "First Mission");
    assert!(!s.can_undo());
}

/// CRLF, LF and a lone CR (old Mac files) all end a line outside quotes; none is left in a cell.
#[test]
fn import_reads_crlf_lf_and_lone_cr_line_breaks() {
    let mut s = session(document());
    for text in [
        "#,id,name\r0,1,A\r1,2,B\r",
        "#,id,name\r\n0,1,A\r\n1,2,B\r\n",
        "#,id,name\n0,1,A\n1,2,B\r",
    ] {
        let p = plan(&s, text, None, None);
        assert_eq!((p.rows, p.changes, p.problems.len()), (2, 2, 0), "{text:?}");
        assert_eq!(p.sample[1][2], "B", "{text:?}");
    }
    let tsv = s
        .import_plan(
            &quests(),
            "#\tid\tname\r0\t1\tA\r",
            TableFormat::Tsv,
            None,
            None,
        )
        .unwrap();
    assert_eq!((tsv.rows, tsv.changes), (1, 1));
    s.import_apply(
        &quests(),
        "#,id,name\n0,1,A\n1,2,B\r",
        TableFormat::Csv,
        None,
        None,
    )
    .unwrap();
    assert_eq!(texts(&s, "name")[..2], ["A", "B"]);
}

/// In a list found by its identity field, a `#` alone may point at a row that moved since the export (rows inserted or
/// removed): the key column must come with it. A list found by position keeps `#` alone.
#[test]
fn import_by_row_number_needs_the_key_column_where_rows_have_one() {
    let mut s = session(document());
    let refused = ["line 1: add the id column: rows may have moved since the export"];
    let p = plan(&s, "#,name\n0,A\n", None, None);
    let messages: Vec<&str> = p.problems.iter().map(|x| x.message.as_str()).collect();
    assert_eq!(messages, refused);
    assert_eq!((p.key.as_deref(), p.changes), (None, 0));
    // The key column present but skipped is no guard either.
    let m = [Some("#".to_owned()), None, Some("name".to_owned())];
    let p = plan(&s, "#,id,name\n0,1,A\n", Some(true), Some(&m));
    let messages: Vec<&str> = p.problems.iter().map(|x| x.message.as_str()).collect();
    assert_eq!(messages, refused);
    assert!(
        s.import_apply(&quests(), "#,name\n0,A\n", TableFormat::Csv, None, None)
            .is_err()
    );
    assert!(!s.can_undo());
    let items = path(&["quests", "0", "start_items"]);
    let p = s
        .import_plan(&items, "#,count\n0,5\n", TableFormat::Csv, None, None)
        .unwrap();
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    assert_eq!((p.key.as_deref(), p.changes), (Some("#"), 1));
}

const PREVIEWED: &str = "#,id,name\n0,1,A\n";

fn import_previewed(s: &mut Session, text: &str, token: &str) -> Result<usize> {
    s.import_previewed(&quests(), text, TableFormat::Csv, None, None, token)
}

/// Apply carries the token of the plan the user saw; with the same file and table it applies.
#[test]
fn import_previewed_applies_with_the_plans_token() {
    let mut s = session(document());
    let token = plan(&s, PREVIEWED, None, None).token;
    assert_eq!(import_previewed(&mut s, PREVIEWED, &token).unwrap(), 1);
    assert_eq!(texts(&s, "name")[0], "A");
}

/// A file saved again after the preview (same length, other bytes) is refused and changes nothing.
#[test]
fn import_previewed_refuses_a_file_changed_since_the_preview() {
    let mut s = session(document());
    let token = plan(&s, PREVIEWED, None, None).token;
    let e = import_previewed(&mut s, "#,id,name\n0,1,B\n", &token).unwrap_err();
    assert_eq!(
        e.to_string(),
        "The file, the table or the import choices changed since the preview; preview again"
    );
    assert_eq!(texts(&s, "name")[0], "First Mission");
    assert!(!s.can_undo());
}

/// A table edited after the preview is refused and changes nothing.
#[test]
fn import_previewed_refuses_a_table_changed_since_the_preview() {
    let mut s = session(document());
    let token = plan(&s, PREVIEWED, None, None).token;
    s.set(&path(&["quests", "1", "name"]), "Other").unwrap();
    let before = s.revision();
    let e = import_previewed(&mut s, PREVIEWED, &token).unwrap_err();
    assert!(e.to_string().contains("changed since the preview"), "{e}");
    assert_eq!(s.revision(), before);
    assert_eq!(texts(&s, "name")[0], "First Mission");
}

/// The token covers the user's choices, not only the file and the table: any other mapping, header flag, format, list
/// or code page is refused, changing nothing.
#[test]
fn import_previewed_refuses_choices_other_than_the_previewed_ones() {
    let m = |t: &[Option<&str>]| -> Vec<Option<String>> {
        t.iter().map(|x| x.map(str::to_owned)).collect()
    };
    let seen = m(&[Some("#"), Some("id"), Some("name")]);
    let mut s = session(document());
    let token = s
        .import_plan(
            &quests(),
            PREVIEWED,
            TableFormat::Csv,
            Some(true),
            Some(&seen),
        )
        .unwrap()
        .token;
    let go = |s: &mut Session, f: TableFormat, h: Option<bool>, mp: Option<&[Option<String>]>| {
        s.import_previewed(&quests(), PREVIEWED, f, h, mp, &token)
    };
    let swapped = m(&[Some("#"), Some("name"), Some("id")]);
    let skipped = m(&[Some("#"), Some("id"), None]);
    for e in [
        go(&mut s, TableFormat::Csv, Some(true), Some(&swapped)),
        go(&mut s, TableFormat::Csv, Some(true), Some(&skipped)),
        go(&mut s, TableFormat::Csv, Some(true), None),
        go(&mut s, TableFormat::Csv, Some(false), Some(&seen)),
        go(&mut s, TableFormat::Tsv, Some(true), Some(&seen)),
    ] {
        let e = e.unwrap_err().to_string();
        assert!(e.contains("import choices changed"), "{e}");
    }
    let other = path(&["quests", "0", "start_items"]);
    assert!(
        s.import_previewed(
            &other,
            PREVIEWED,
            TableFormat::Csv,
            Some(true),
            Some(&seen),
            &token
        )
        .unwrap_err()
        .to_string()
        .contains("import choices changed")
    );
    s.code_page = CodePage::from_label("euc-kr").unwrap();
    assert!(go(&mut s, TableFormat::Csv, Some(true), Some(&seen)).is_err());
    s.code_page = CodePage::default();
    assert_eq!(texts(&s, "name")[0], "First Mission");
    assert!(!s.can_undo());
    assert_eq!(
        go(&mut s, TableFormat::Csv, Some(true), Some(&seen)).unwrap(),
        1
    );
}

/// The export always carries the identity column beside `#`, so its own output imports.
#[test]
fn export_rows_always_includes_the_identity_column() {
    let mut s = session(document());
    let (text, _) = s
        .export_rows(&quests(), "", &[], None, &[1], None, TableFormat::Csv)
        .unwrap();
    assert!(text.starts_with("#,id,name\r\n0,1,"), "{text}");
    let (listed, _) = s
        .export_rows(&quests(), "", &[], None, &[0, 1], None, TableFormat::Csv)
        .unwrap();
    assert!(
        listed.starts_with("#,id,name\r\n"),
        "no duplicate: {listed}"
    );
    assert_eq!(
        s.import_apply(&quests(), &text, TableFormat::Csv, None, None)
            .unwrap(),
        0
    );
}

#[test]
fn reference_columns_name_what_they_refer_to() {
    let v = session(document())
        .view_sorted(&quests(), 0, 1, "", &[], None)
        .unwrap();
    let refers = |k: &str| v.columns.iter().find(|c| c.key == k).unwrap().refers;
    assert_eq!(refers("start_npc_template_id"), Some(Target::Npc));
    assert_eq!(refers("start_npc_type"), None);
    assert_eq!(refers("previous_quest_id"), Some(Target::Quest));
    assert_eq!(refers("name"), None);
}

#[test]
fn set_ref_writes_both_fields_of_a_pair_in_one_step() {
    let mut s = session(document());
    s.set_ref(
        &path(&["quests", "1"]),
        "start_npc_template_id",
        (8 << 16) | 83,
    )
    .unwrap();
    let pair = |s: &Session| {
        (
            texts(s, "start_npc_type")[1].clone(),
            texts(s, "start_npc_template_id")[1].clone(),
        )
    };
    assert_eq!(pair(&s), ("8".to_owned(), "83".to_owned()));
    s.undo().unwrap();
    assert_eq!(pair(&s), ("7".to_owned(), "0".to_owned()));
}

#[test]
fn set_ref_refuses_a_column_without_a_reference_and_a_value_out_of_range() {
    let mut s = session(document());
    assert!(s.set_ref(&path(&["quests", "0"]), "name", 1).is_err());
    assert!(
        s.set_ref(&path(&["quests", "0"]), "previous_quest_id", 70_000)
            .is_err()
    );
    assert!(!s.can_undo(), "a refused pick changes nothing");
}

/// What a reference names is read as the labels read it: a pair gives one key, a sentinel keeps its key, and a column
/// that holds no reference is refused.
#[test]
fn ref_target_gives_the_entity_and_key_a_reference_names() {
    let s = session(document());
    let at = |row: &str, column: &str| s.ref_target(&path(&["quests", row]), column);
    assert_eq!(
        at("0", "start_npc_template_id").unwrap(),
        Some((Target::Npc, (8 << 16) | 83))
    );
    assert_eq!(
        at("1", "start_npc_template_id").unwrap(),
        Some((Target::Npc, 7 << 16)),
        "a sentinel keeps its key: whether a row has it is row_named's answer"
    );
    assert_eq!(at("0", "previous_quest_id").unwrap(), None, "empty");
    assert_eq!(
        at("1", "previous_quest_id").unwrap(),
        Some((Target::Quest, 9999))
    );
    assert!(at("0", "name").is_err());
    assert!(
        at("0", "start_npc_type").is_err(),
        "the pair's second field"
    );
    assert!(at("9", "previous_quest_id").is_err(), "no such row");
}

/// The row a key names is the first that has it, in the list that names such rows; none when the table names no
/// such rows or no row has the key.
#[test]
fn row_named_finds_the_row_a_key_names() {
    let s = session(document());
    assert_eq!(
        s.row_named(Target::Npc, (8 << 16) | 83).unwrap(),
        Some(("npcs", 0))
    );
    assert_eq!(
        s.row_named(Target::Npc, (1 << 16) | 2).unwrap(),
        Some(("npcs", 1))
    );
    assert_eq!(s.row_named(Target::Quest, 2).unwrap(), Some(("quests", 1)));
    assert_eq!(s.row_named(Target::Quest, 9999).unwrap(), None);
    assert_eq!(s.row_named(Target::Npc, 7 << 16).unwrap(), None);
    assert_eq!(s.row_named(Target::Monster, 1).unwrap(), None);
}

fn typed(fields: &[(&[&str], &str)]) -> Vec<FieldEdit> {
    fields
        .iter()
        .map(|(at, text)| FieldEdit {
            path: path(at),
            text: (*text).to_owned(),
        })
        .collect()
}

#[test]
fn a_group_that_fails_part_way_changes_nothing() {
    let mut s = session(document());
    let before = texts(&s, "name");
    let good = s.edit_for(&path(&["quests", "1", "name"]), "New").unwrap();
    let bad = Edit::Remove {
        path: path(&["nothing"]),
        index: 0,
        element: Element::Bytes(Vec::new()),
    };
    assert!(s.commit(Edit::Group(vec![good, bad])).is_err());
    assert_eq!(texts(&s, "name"), before);
    assert!(!s.can_undo());
}

#[test]
fn set_fields_writes_a_record_in_one_step_or_not_at_all() {
    let mut s = session(document());
    let row = path(&["quests", "1"]);
    let before = (texts(&s, "name"), texts(&s, "previous_quest_id"));
    for (bad, why) in [
        (
            typed(&[(&["name"], "New"), (&["previous_quest_id"], "x")]),
            "previous_quest_id",
        ),
        (
            typed(&[(&["name"], "New"), (&["id"], "9")]),
            "identifies the row",
        ),
        (
            typed(&[(&["name"], "New"), (&["name"], "Newer")]),
            "given twice",
        ),
        (typed(&[(&[], "New")]), "the row itself"),
        (typed(&[(&["nothing"], "1")]), "nothing"),
    ] {
        let e = s.set_fields(&row, &bad).unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    }
    s.set_fields(&row, &[]).unwrap();
    assert!(!s.can_undo(), "a refused or empty draft changes nothing");
    s.set_fields(
        &row,
        &typed(&[(&["name"], "New"), (&["previous_quest_id"], "1")]),
    )
    .unwrap();
    assert_eq!(
        (&*texts(&s, "name")[1], &*texts(&s, "previous_quest_id")[1]),
        ("New", "1")
    );
    s.undo().unwrap();
    assert_eq!((texts(&s, "name"), texts(&s, "previous_quest_id")), before);
    assert!(!s.can_undo());
}

#[test]
fn set_fields_keeps_what_identifies_a_row_inside_the_row() {
    let mut s = skill_session();
    let row = path(&["skills", "0"]);
    for field in ["id", "level"] {
        let e = s.set_fields(&row, &typed(&[(&["levels", "0", field], "9")]));
        assert!(
            e.unwrap_err().to_string().contains("identifies the row"),
            "{field}"
        );
    }
    assert!(!s.can_undo());
    s.set_fields(&row, &typed(&[(&["levels", "0", "icon"], "9")]))
        .unwrap();
    assert!(s.can_undo());
}

#[test]
fn a_draft_is_read_without_being_written() {
    let mut s = session(document());
    let row = path(&["quests", "1"]);
    let before = texts(&s, "name");
    let revision = s.revision();
    let edits = typed(&[(&["previous_quest_id"], "x"), (&["name"], "New")]);
    let (name, problems) = s.with_draft(&row, &edits, |s| texts(s, "name")[1].clone());
    assert_eq!(name, "New");
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].0, 0);
    assert_eq!(texts(&s, "name"), before);
    assert_eq!(s.revision(), revision);
    assert!(!s.can_undo());
    // A read that panics leaves the document as it was too.
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        s.with_draft(&row, &edits, |_| panic!("read"))
    }));
    assert!(panicked.is_err());
    assert_eq!(texts(&s, "name"), before);
}

// ---- an item's 134-byte record: its own columns, the copies of the others, new ids ---------------------------------

/// An ITEM session of rows (key, level, class flags, record length), each record holding its level, flags, type and id.
fn record_session(rows_in: &[(u16, u16, [u8; 6], usize)]) -> Session {
    let ubyte = ty(BaseType::UByte, BaseType::None, -1);
    let ushort = ty(BaseType::UShort, BaseType::None, -1);
    let bytes = ty(BaseType::Vector, BaseType::UByte, -1);
    let schema = Schema {
        objects: vec![
            table_object(
                "ItemTable",
                &[("items", ty(BaseType::Vector, BaseType::Obj, 1))],
            ),
            table_object(
                "Item",
                &[
                    ("key", ushort),
                    ("required_level", ushort),
                    ("jobs", bytes),
                    ("record08", ubyte),
                    ("restore", ty(BaseType::Vector, BaseType::UShort, -1)),
                    ("record09", ubyte),
                    ("fixed_record", bytes),
                    ("record18", ushort),
                    ("stroke", ubyte),
                ],
            ),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    };
    let list = |base: BaseType, bytes: Vec<u8>| Value::Vector(Vector::Scalars { base, bytes });
    let items = rows_in.iter().map(|&(key, level, jobs, len)| {
        let [id, kind] = key.to_le_bytes();
        let mut record = vec![0; 134];
        (record[0], record[1], record[14], record[15]) = (kind, id, kind, kind);
        record[4..6].copy_from_slice(&level.to_le_bytes());
        record[7..13].copy_from_slice(&jobs);
        record.truncate(len);
        row(
            &schema,
            1,
            vec![
                ("key", number(BaseType::UShort, key.into())),
                ("required_level", number(BaseType::UShort, level.into())),
                ("jobs", list(BaseType::UByte, jobs.to_vec())),
                ("record08", number(BaseType::UByte, kind.into())),
                ("restore", list(BaseType::UShort, vec![0; 6])),
                ("record09", number(BaseType::UByte, id.into())),
                ("fixed_record", list(BaseType::UByte, record)),
            ],
        )
    });
    let items = rows(items.collect());
    let root = row(&schema, 0, vec![("items", items)]);
    session_of(*b"ITEM", 78, schema, root)
}

fn record_of(s: &Session, r: usize) -> Vec<u8> {
    let at = path(&["items", &r.to_string(), "fixed_record"]);
    match resolve_container(&s.doc.schema, &s.doc.root, &at).unwrap() {
        At::Vector(Vector::Scalars { bytes, .. }) => bytes.clone(),
        other => panic!("{other:?}"),
    }
}

fn item_texts(s: &Session, column: &str) -> Vec<String> {
    let v = s
        .view(&path(&["items"]), 0, 99, "", None, Some(&Names::default()))
        .unwrap();
    (0..v.rows.len())
        .map(|r| cell(&v, r, column).text.clone())
        .collect()
}

#[test]
fn values_only_an_items_record_holds_are_columns() {
    let mut s = record_session(&[
        (0x2D01, 10, [0; 6], 134),
        (0x2D02, 20, [0; 6], 134),
        (0x2D03, 30, [0; 6], 0),
    ]);
    let items = path(&["items"]);
    let v = s.view(&items, 0, 9, "", None, None).unwrap();
    let column = v.columns.iter().find(|c| c.key == "str").unwrap();
    assert_eq!(
        (column.kind, column.ty.as_str(), column.part_of),
        (CellKind::Integer, "ushort", Some("fixed_record"))
    );
    assert!(v.rows.iter().all(|r| r.cells.len() == v.columns.len()));
    // An item without a record has no such value, and nowhere to write one.
    let (there, not) = (cell(&v, 0, "str"), cell(&v, 2, "str"));
    assert_eq!((there.text.as_str(), there.editable), ("0", true));
    assert_eq!(
        (not.text.as_str(), not.absent, not.editable),
        ("", true, false)
    );
    assert!(s.set(&path(&["items", "2", "str"]), "5").is_err());

    s.set(&path(&["items", "1", "str"]), "300").unwrap();
    assert_eq!(record_of(&s, 1)[56..58], [44, 1]);
    assert!(s.set(&path(&["items", "1", "str"]), "65536").is_err());
    assert!(s.set(&path(&["items", "1", "element"]), "256").is_err());
    s.batch(&items, &[0, 1], "str", "+7").unwrap();
    assert_eq!(item_texts(&s, "str"), ["7", "307", ""]);
    assert!(s.batch(&items, &[0, 2], "str", "=1").is_err());
    assert_eq!(item_texts(&s, "str"), ["7", "307", ""], "all or none");
    let found = |filter: &str, sort: &[(&str, bool)]| {
        let v = s.view_sorted(&items, 0, 9, filter, sort, None).unwrap();
        v.rows.iter().map(|r| r.index).collect::<Vec<_>>()
    };
    assert_eq!(found("str>100", &[]), [1]);
    assert_eq!(found("str>0", &[("str", true)]), [1, 0]);
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(record_of(&s, 1)[56..58], [0, 0]);

    // The record itself shows them once: as its bytes.
    let one = s
        .view(&path(&["items", "0"]), 0, 99, "", None, None)
        .unwrap();
    assert!(one.rows.iter().all(|r| r.label != "str"));
}

#[test]
fn an_edit_of_an_item_column_writes_its_copy_in_the_record() {
    let mut s = record_session(&[(0x2D01, 10, [1; 6], 134), (0x2D02, 20, [0; 6], 0)]);
    let items = path(&["items"]);
    let at = |r: &str, c: &str| path(&["items", r, c]);
    let before = record_of(&s, 0);
    s.set(&at("0", "required_level"), "300").unwrap();
    assert_eq!(record_of(&s, 0)[4..6], [44, 1]);
    s.undo().unwrap();
    assert_eq!(record_of(&s, 0), before);
    s.redo().unwrap();
    s.set(&at("0", "jobs"), "0 1 0 0 0 9").unwrap();
    assert_eq!(record_of(&s, 0)[7..13], [0, 1, 0, 0, 0, 9]);
    s.set(&path(&["items", "0", "jobs", "2"]), "4").unwrap();
    assert_eq!(record_of(&s, 0)[7..13], [0, 1, 4, 0, 0, 9]);
    s.set(&at("0", "restore"), "1 2 259").unwrap();
    assert_eq!(record_of(&s, 0)[50..56], [1, 0, 2, 0, 3, 1]);
    // A value equal to the default leaves the column, not the record.
    s.set(&at("0", "required_level"), "0").unwrap();
    assert_eq!(record_of(&s, 0)[4..6], [0, 0]);
    // No record: the column alone.
    assert_eq!(
        s.batch(&items, &[0, 1], "required_level", "=70").unwrap(),
        2
    );
    assert_eq!(record_of(&s, 0)[4], 70);
    assert!(record_of(&s, 1).is_empty());
    // The record editor writes both copies itself.
    let level = typed(&[
        (&["required_level"], "258"),
        (&["fixed_record", "4"], "2"),
        (&["fixed_record", "5"], "1"),
    ]);
    s.set_fields(&path(&["items", "0"]), &level).unwrap();
    assert_eq!(record_of(&s, 0)[4..6], [2, 1]);
    s.undo().unwrap();
    assert_eq!(record_of(&s, 0)[4..6], [70, 0]);
}

#[test]
fn a_new_key_goes_to_the_records_type_and_id() {
    let mut s = record_session(&[(0x2D01, 10, [0; 6], 134)]);
    s.set(&path(&["items", "0", "key"]), "30727").unwrap(); // 120:7
    let kept = |s: &Session| {
        let r = record_of(s, 0);
        (r[0], r[1], r[14], r[15])
    };
    assert_eq!(kept(&s), (120, 7, 120, 120));
    assert_eq!(
        (item_texts(&s, "record08"), item_texts(&s, "record09")),
        (vec!["120".to_owned()], vec!["7".to_owned()])
    );
    s.undo().unwrap();
    assert_eq!(kept(&s), (45, 1, 45, 45));
    assert!(!s.can_undo());
}

#[test]
fn an_items_type_and_type_id_are_columns_that_change_its_key() {
    let mut s = record_session(&[(0x2D01, 10, [0; 6], 134), (0x2D02, 20, [0; 6], 134)]);
    let items = path(&["items"]);
    let v = s.view(&items, 0, 9, "", None, None).unwrap();
    let keys: Vec<&str> = v.columns.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys[..4], ["type", "type_id", "item_id", "key"]);
    assert_eq!(item_texts(&s, "type"), ["45", "45"]);
    assert_eq!(item_texts(&s, "type_id"), ["1", "2"]);
    assert_eq!(item_texts(&s, "item_id"), ["45001", "45002"]);
    let found = |filter: &str| s.view(&items, 0, 9, filter, None, None).unwrap().matched;
    assert_eq!((found("type=45"), found("type=45,type_id>=2")), (2, 1));
    s.set(&path(&["items", "0", "type"]), "120").unwrap();
    s.set(&path(&["items", "0", "type_id"]), "7").unwrap();
    assert_eq!(item_texts(&s, "key"), ["30727", "11522"]);
    let r = record_of(&s, 0);
    assert_eq!((r[0], r[1], r[14], r[15]), (120, 7, 120, 120));
    assert_eq!(item_texts(&s, "item_id"), ["120007", "45002"]);
    s.undo().unwrap();
    s.undo().unwrap();
    assert!(!s.can_undo());
    s.set(&path(&["items", "0", "item_id"]), "120255").unwrap();
    assert_eq!(item_texts(&s, "key"), ["30975", "11522"]);
    s.undo().unwrap();
    // Part of the key: one item at a time, never cleared, and not in the record editor.
    for (column, bad) in [
        ("type", "256"),
        ("type_id", "x"),
        ("item_id", "45300"),
        ("item_id", "256001"),
    ] {
        assert!(s.set(&path(&["items", "0", column]), bad).is_err());
        let at = keys.iter().position(|k| *k == column).unwrap();
        let two = blk(0, at, 2, 1);
        assert!(s.batch(&items, &[0, 1], column, "=7").is_err());
        assert!(s.paste_block(&items, "", &[], None, two, "7", &[]).is_err());
        assert!(s.clear_block(&items, "", &[], None, two, &[]).is_err());
        let row = path(&["items", "0"]);
        assert!(s.set_fields(&row, &typed(&[(&[column], "7")])).is_err());
    }
    assert!(!s.can_undo());
    assert_eq!(item_texts(&s, "key"), ["11521", "11522"]);
}

/// Items (key, name, enchant material), each with a 134-byte record that holds the material too, and the key's copies.
fn material_session(rows_in: &[(u16, &str, u32)]) -> Session {
    let ubyte = ty(BaseType::UByte, BaseType::None, -1);
    let bytes = ty(BaseType::Vector, BaseType::UByte, -1);
    let schema = Schema {
        objects: vec![
            table_object(
                "ItemTable",
                &[("items", ty(BaseType::Vector, BaseType::Obj, 1))],
            ),
            table_object(
                "Item",
                &[
                    ("key", ty(BaseType::UShort, BaseType::None, -1)),
                    ("record08", ubyte),
                    ("record09", ubyte),
                    ("record20", ty(BaseType::UInt, BaseType::None, -1)),
                    ("name_text", bytes),
                    ("fixed_record", bytes),
                ],
            ),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    };
    let list = |bytes: Vec<u8>| {
        Value::Vector(Vector::Scalars {
            base: BaseType::UByte,
            bytes,
        })
    };
    let items = rows_in.iter().map(|&(key, name, material)| {
        let [id, kind] = key.to_le_bytes();
        let mut record = vec![0; 134];
        (record[0], record[1], record[14], record[15]) = (kind, id, kind, kind);
        record[26..30].copy_from_slice(&material.to_le_bytes());
        row(
            &schema,
            1,
            vec![
                ("key", number(BaseType::UShort, key.into())),
                ("record08", number(BaseType::UByte, kind.into())),
                ("record09", number(BaseType::UByte, id.into())),
                ("record20", number(BaseType::UInt, material.into())),
                ("name_text", list(name.bytes().collect())),
                ("fixed_record", list(record)),
            ],
        )
    });
    let root = row(&schema, 0, vec![("items", rows(items.collect()))]);
    session_of(*b"ITEM", 78, schema, root)
}

const COPPER: u64 = (25 << 8) | 43;

/// Copper Pants itself (no material), and three items whose materials are Copper Pants, no item, and four digits.
fn materials() -> Session {
    material_session(&[
        (0x192B, "Copper Pants", 0),
        (0x2D02, "Leather Boots", 25_043),
        (0x2D03, "Cap", 99_999),
        (0x2D04, "Ring", 1_043),
    ])
}

#[test]
fn an_items_enchant_material_names_the_item_its_five_digits_hold() {
    let s = materials();
    let names = Names::default().with(Target::Item, COPPER, "Copper Pants");
    let v = view(&s, &["items"], "", Some(&names));
    let column = v.columns.iter().find(|c| c.key == "record20").unwrap();
    assert_eq!(
        column.refers,
        Some(Target::Item),
        "it has the search button"
    );
    let material = |r: usize| shown(cell(&v, r, "record20"));
    assert_eq!(
        material(1),
        (Some("25:43 Copper Pants"), Some(LabelState::Resolved))
    );
    assert_eq!(
        material(0),
        (None, None),
        "0 is no material; the form says none"
    );
    assert_eq!(material(2), (Some("no row"), Some(LabelState::Unresolved)));
    assert_eq!(
        material(3),
        (Some("none"), Some(LabelState::Sentinel)),
        "four characters: the game reads no material"
    );
    assert_eq!(
        cell(&v, 3, "record20").label_detail.as_deref(),
        Some("the game reads an enchant material only as five digits")
    );
}

#[test]
fn a_material_pick_writes_type_x_1000_plus_id_to_that_field_alone_as_one_step() {
    let mut s = materials();
    let state = |s: &Session| {
        let records: Vec<Vec<u8>> = (0..4).map(|r| record_of(s, r)).collect();
        (item_texts(s, "record20"), records)
    };
    let before = state(&s);
    let first = path(&["items", "0"]);
    assert_eq!(
        s.ref_values(&first, "record20", COPPER).unwrap(),
        [("record20", "25043".to_owned())]
    );
    s.set_ref(&first, "record20", COPPER).unwrap();
    let mut picked = before.clone();
    picked.0[0] = "25043".to_owned();
    picked.1[0][26..30].copy_from_slice(&25_043u32.to_le_bytes());
    assert_eq!(state(&s), picked, "no other row, no other byte");
    s.undo().unwrap();
    assert_eq!(state(&s), before);
    // Below type 10 the number has four characters, from type 100 six: the game would read no material.
    for key in [(5 << 8) | 3, (150 << 8) | 1, (255 << 8) | 234] {
        let why = s.set_ref(&first, "record20", key).unwrap_err().to_string();
        assert!(why.contains("types 10 to 99"), "{why}");
        assert!(why.contains("247 to 255"), "{why}");
    }
    assert!(!s.can_undo());
    assert_eq!(state(&s), before);
}

#[test]
fn a_word_that_names_a_material_finds_the_item_itself_not_the_items_it_enchants() {
    let s = materials();
    let names = Names::default().with(Target::Item, COPPER, "Copper Pants");
    assert_eq!(matched(&view(&s, &["items"], "copper", Some(&names))), [0]);
    // A number is text: Copper Pants by its own item ID, Leather Boots by its material's.
    assert_eq!(
        matched(&view(&s, &["items"], "25043", Some(&names))),
        [0, 1]
    );
    // The item list itself is not named by its rows' materials.
    let root = view(&s, &[], "", Some(&names));
    let items = root
        .rows
        .iter()
        .find(|r| r.step == Step::Field("items".to_owned()))
        .unwrap();
    assert_eq!(items.cells[0].label, None);
}

/// Every enchant material in the server's Items.csv is a consumable (item category 25); a weapon typed there keeps
/// its number and is named, with words that it is not one.
#[test]
fn a_material_that_is_no_consumable_keeps_its_number_and_says_so() {
    let mut s = materials();
    let (gladius, flame) = ((45 << 8) | 1, (78 << 8) | 43);
    let names = Names::default()
        .with(Target::Item, gladius, "Gladius")
        .with(Target::Item, flame, "Tiamat's Flame");
    let material = |s: &Session| {
        let v = view(s, &["items"], "", Some(&names));
        let c = cell(&v, 0, "record20");
        (c.text.clone(), c.label.clone(), c.label_detail.clone())
    };
    s.set(&path(&["items", "0", "record20"]), "45001").unwrap();
    let (text, label, detail) = material(&s);
    assert_eq!(text, "45001", "the number stays as typed");
    assert_eq!(
        label.as_deref(),
        Some("not a consumable: 45:1 Gladius"),
        "the words first: a narrow cell never cuts them off"
    );
    assert_eq!(
        detail.as_deref(),
        Some("every enchant material in Items.csv is a consumable; the game reads only the number")
    );
    s.set(&path(&["items", "0", "record20"]), "78043").unwrap();
    let (_, label, detail) = material(&s);
    assert_eq!(label.as_deref(), Some("78:43 Tiamat's Flame"));
    assert_eq!(detail, None);
}

#[test]
fn a_mall_products_item_is_named_and_picked_as_type_x_1000_plus_id() {
    let schema = Schema {
        objects: vec![
            table_object(
                "CashTable",
                &[("products", ty(BaseType::Vector, BaseType::Obj, 1))],
            ),
            table_object(
                "CashProduct",
                &[("items", ty(BaseType::Vector, BaseType::Obj, 2))],
            ),
            object(
                "CashItem",
                vec![
                    field("item_id", ty(BaseType::UInt, BaseType::None, -1), 0, 0),
                    field("count", ty(BaseType::UByte, BaseType::None, -1), 1, 4),
                ],
                true,
                8,
            ),
        ],
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    };
    let slots = Value::Vector(Vector::Structs {
        object: 2,
        bytes: [25_043u32, 0, 99_999]
            .iter()
            .flat_map(|id| [&id.to_le_bytes()[..], &[1, 0, 0, 0]].concat())
            .collect(),
    });
    let product = row(&schema, 1, vec![("items", slots)]);
    let root = row(&schema, 0, vec![("products", rows(vec![product]))]);
    let mut s = session_of(*b"CASH", 75, schema, root);
    let names = Names::default().with(Target::Item, (25 << 8) | 43, "Copper Pants");
    let items = ["products", "0", "items"];
    let v = view(&s, &items, "", Some(&names));
    assert_eq!(
        v.columns
            .iter()
            .find(|c| c.key == "item_id")
            .unwrap()
            .refers,
        Some(Target::Item)
    );
    let item = |r: usize| shown(cell(&v, r, "item_id"));
    assert_eq!(
        item(0),
        (Some("25:43 Copper Pants"), Some(LabelState::Resolved))
    );
    assert_eq!(item(1), (None, None), "0 is an empty place");
    assert_eq!(item(2), (Some("no row"), Some(LabelState::Unresolved)));

    let empty = path(&["products", "0", "items", "1"]);
    s.set_ref(&empty, "item_id", (25 << 8) | 43).unwrap();
    let id = |s: &Session| cell(&view(s, &items, "", None), 1, "item_id").text.clone();
    assert_eq!(id(&s), "25043");
    s.undo().unwrap();
    assert_eq!(id(&s), "0");
}

/// An item the server has keeps its row and its ID, whatever the edit; any other item can go.
#[test]
fn an_item_the_server_has_stays() {
    let mut s = record_session(&[(0x2D01, 10, [0; 6], 134), (0x2D02, 20, [0; 6], 134)]);
    let items = path(&["items"]);
    s.kept_keys.insert(0x2D01);
    let why = s.remove_rows(&items, &[0, 1]).unwrap_err().to_string();
    assert!(why.contains("the server has item 45001"), "{why}");
    assert!(s.set(&path(&["items", "0", "item_id"]), "45009").is_err());
    assert!(s.set(&path(&["items", "0", "type"]), "46").is_err());
    assert!(!s.can_undo());
    assert_eq!(item_texts(&s, "item_id"), ["45001", "45002"]);
    s.set(&path(&["items", "0", "required_level"]), "11")
        .unwrap();
    s.set(&path(&["items", "1", "item_id"]), "45009").unwrap();
    assert_eq!(s.remove_rows(&items, &[1]).unwrap(), 1);
    // The server got 45009 since: redo and undo do not take it away either.
    s.kept_keys.insert(0x2D09);
    assert!(s.undo().unwrap());
    assert!(s.redo().is_err());
    assert!(s.undo().is_err());
    assert_eq!(item_texts(&s, "item_id"), ["45001", "45009"]);
    s.kept_keys.clear();
    assert!(s.redo().unwrap() && s.undo().unwrap() && s.undo().unwrap());
    assert_eq!(item_texts(&s, "item_id"), ["45001", "45002"]);
}

#[test]
fn a_bulk_change_never_writes_the_copies_of_an_items_key() {
    let mut s = record_session(&[(0x2D01, 10, [0; 6], 134), (0x2D02, 20, [0; 6], 134)]);
    let items = path(&["items"]);
    let v = s.view(&items, 0, 9, "", None, None).unwrap();
    let at = |key: &str| v.columns.iter().position(|c| c.key == key).unwrap();
    for column in ["record08", "record09"] {
        let e = s.batch(&items, &[0, 1], column, "=7").unwrap_err();
        assert!(e.to_string().contains("change the key"), "{e}");
        let two = blk(0, at(column), 2, 1);
        assert!(s.paste_block(&items, "", &[], None, two, "7", &[]).is_err());
    }
    assert!(!s.can_undo());
    // Equal values are no change, and one cell is a typed value.
    let both = blk(0, at("record08"), 2, 1);
    s.paste_block(&items, "", &[], None, both, "45", &[])
        .unwrap();
    let one = blk(0, at("record09"), 1, 1);
    s.paste_block(&items, "", &[], None, one, "7", &[]).unwrap();
    assert_eq!(item_texts(&s, "record09"), ["7", "2"]);
}

#[test]
fn the_two_name_colors_of_an_item_stay_in_step() {
    let mut s = record_session(&[(0x2D01, 10, [0; 6], 134), (0x2D02, 20, [0; 6], 134)]);
    let items = path(&["items"]);
    let shown = |s: &Session| {
        let bytes = record_of(s, 0)[18..20].to_vec();
        (
            item_texts(s, "record18")[0].clone(),
            item_texts(s, "stroke")[0].clone(),
            bytes,
        )
    };
    let is = |a: &str, b: &str, bytes: [u8; 2]| (a.to_owned(), b.to_owned(), bytes.to_vec());
    s.set(&path(&["items", "0", "record18"]), "261").unwrap();
    assert_eq!(shown(&s), is("261", "5", [5, 1]));
    s.set(&path(&["items", "0", "stroke"]), "7").unwrap();
    assert_eq!(shown(&s), is("263", "7", [7, 1]));
    s.batch(&items, &[0, 1], "record18", "=2").unwrap();
    assert_eq!(shown(&s), is("2", "2", [2, 0]));
    assert_eq!(item_texts(&s, "stroke"), ["2", "2"]);
    for _ in 0..3 {
        s.undo().unwrap();
    }
    assert_eq!(shown(&s), is("0", "0", [0, 0]));
    assert!(!s.can_undo());
    // A paste of both writes both, in any order.
    let v = s.view(&items, 0, 9, "", None, None).unwrap();
    let at = |key: &str| v.columns.iter().position(|c| c.key == key).unwrap();
    let (color, stroke) = (at("record18"), at("stroke"));
    for (text, order) in [("259\t3", [color, stroke]), ("3\t259", [stroke, color])] {
        s.paste_block(&items, "", &[], None, blk(0, 0, 1, 1), text, &order)
            .unwrap();
        assert_eq!(shown(&s), is("259", "3", [3, 1]));
        s.undo().unwrap();
    }
}

#[test]
fn a_new_item_gets_the_next_free_id_of_its_type() {
    let rows = |ids: std::ops::RangeInclusive<u16>| ids.map(|id| (0x2D00 + id, 5, [0; 6], 134));
    let mut given = vec![(0x0101, 1, [0; 6], 134)];
    given.extend(rows(1..=3));
    given.push((0xFBFF, 1, [0; 6], 134));
    let mut s = record_session(&given);
    let items = path(&["items"]);
    // A copy of 45:2 is 45:4, right after it, in its record too.
    assert_eq!(s.insert_row(&items, None, Some(2)).unwrap(), 3);
    assert_eq!(item_texts(&s, "key")[3], "11524");
    assert_eq!(item_texts(&s, "record09")[3], "4");
    let r = record_of(&s, 3);
    assert_eq!((r[0], r[1], r[4], r[14], r[15]), (45, 4, 5, 45, 45));
    // An empty row is of the type of the row before it.
    assert_eq!(s.insert_row(&items, Some(1), None).unwrap(), 1);
    assert_eq!(item_texts(&s, "key")[1], "258");
    assert_eq!(record_of(&s, 1)[..5], [1, 2, 0, 0, 0]);
    // 251:255 is the last id, so a gap is used.
    let last = s.insert_row(&items, None, None).unwrap();
    assert_eq!(item_texts(&s, "key")[last], "64257");

    // Every id of the type taken: refused, nothing changes.
    let mut s = record_session(&rows(1..=255).collect::<Vec<_>>());
    let e = s.insert_row(&items, None, Some(0)).unwrap_err().to_string();
    assert!(e.contains("type 45"), "{e}");
    assert!(!s.can_undo());
}

#[test]
fn pasted_items_keep_their_type_and_the_rows_they_go_over_keep_theirs() {
    let mut s = record_session(&[(0x0101, 9, [0; 6], 134), (0x2D01, 10, [1; 6], 134)]);
    let items = path(&["items"]);
    s.set(&path(&["items", "0", "str"]), "12").unwrap();
    let one = |top| [Span { top, rows: 1 }];
    let text = s.copy_records(&items, "", &[], None, &one(0)).unwrap();
    let over = RecordTarget::Over {
        spans: one(1).to_vec(),
    };
    s.paste_records(&items, "", &[], None, &text, &over)
        .unwrap();
    assert_eq!(item_texts(&s, "str"), ["12", "12"]);
    assert_eq!(item_texts(&s, "required_level"), ["9", "9"]);
    assert_eq!(item_texts(&s, "record08"), ["1", "45"]);
    let r = record_of(&s, 1);
    assert_eq!((r[0], r[1], r[4], r[15]), (45, 1, 9, 45));
    // As a new row after the sword: still of the copied item's type.
    let new = RecordTarget::New { at: Some(2) };
    s.paste_records(&items, "", &[], None, &text, &new).unwrap();
    assert_eq!(item_texts(&s, "key"), ["257", "11521", "258"]);
    assert_eq!(item_texts(&s, "str"), ["12", "12", "12"]);
    let r = record_of(&s, 2);
    assert_eq!((r[0], r[1], r[4], r[15]), (1, 2, 9, 1));
    // A key no item can have says nothing about the type: the row before it does.
    let end = RecordTarget::New { at: None };
    let text = "key\trequired_level\n70000\t3";
    s.paste_records(&items, "", &[], None, text, &end).unwrap();
    assert_eq!(item_texts(&s, "key"), ["257", "11521", "258", "259"]);
}

#[test]
fn a_condition_reads_one_number_of_a_list_and_several_ranges() {
    let s = record_session(&[
        (0x0101, 5, [1, 0, 0, 0, 0, 0], 134),
        (0x0102, 15, [0, 0, 1, 0, 0, 0], 134),
        (0x2D01, 25, [0, 0, 7, 0, 0, 0], 134),
    ]);
    let found = |filter: &str| {
        let v = s.view(&path(&["items"]), 0, 9, filter, None, None).unwrap();
        v.rows.iter().map(|r| r.index).collect::<Vec<_>>()
    };
    assert_eq!(found("jobs[2]!=0"), [1, 2]);
    assert_eq!(found("JOBS[2]@1..255, required_level<20"), [1]);
    assert_eq!(found("required_level@5|20..30"), [0, 2]);
    assert_eq!(found("key@256..511"), [0, 1]);
    assert_eq!(found("jobs[6]@0"), [0usize; 0], "no such number");
    assert_eq!(found("required_level@x"), [0usize; 0], "no range: a word");
    // Not a condition: no such column, or no step into it.
    assert_eq!(found("nothing[2]=0"), [0usize; 0]);

    let s = skill_session();
    let found = |filter: &str| {
        let v = s.view(&path(&["skills"]), 0, 9, filter, None, None);
        v.unwrap().matched
    };
    let all = found("");
    assert_eq!(found("levels[0].level=1"), all);
    assert_eq!(found("levels[0].level=2"), 0);
}

/// The texts the quick filters' "Valid only" writes (`src/features/table/quick.ts`, `tests/ui/quick.test.ts`), on the
/// built-in layout's own lists.
#[test]
fn the_valid_only_filters_keep_the_rows_with_a_name_or_a_part() {
    use crate::tables::legacy_layout;
    let ansi = |s: &str| {
        Value::Vector(Vector::Scalars {
            base: BaseType::UByte,
            bytes: s.as_bytes().to_vec(),
        })
    };
    let found = |id: &[u8; 4], list: &str, filter: &str, items: &dyn Fn(&Schema) -> Vec<Table>| {
        let schema = legacy_layout::schema().unwrap();
        let items = items(&schema);
        let table = (schema.objects.iter())
            .position(|o| o.short_name().ends_with("Table") && o.field_index(list).is_some())
            .unwrap();
        let root = row(&schema, table, vec![(list, rows(items))]);
        let s = session_of(*id, legacy_layout::LAYOUT, schema, root);
        let v = s.view(&path(&[list]), 0, 9, filter, None, None).unwrap();
        v.rows.iter().map(|r| r.index).collect::<Vec<_>>()
    };
    let object = |s: &Schema, name: &str| {
        (s.objects.iter())
            .position(|o| o.short_name() == name)
            .unwrap()
    };
    let names = ["Wolf", "?? ???2372", "", "What?"];

    let monsters = |s: &Schema| {
        let monster = |n: &&str| row(s, object(s, "Monster"), vec![("display_name", text(n))]);
        names.iter().map(monster).collect()
    };
    let filter = "display_name!~\"??\", display_name!=\"\"";
    assert_eq!(found(b"MONS", "monsters", filter, &monsters), [0, 3]);

    let sets = |s: &Schema| {
        let set = |n: &&str| row(s, object(s, "SetItem"), vec![("name", ansi(n))]);
        names.iter().map(set).collect()
    };
    let filter = "name!~\"??\", name!=\"\"";
    assert_eq!(found(b"SETI", "sets", filter, &sets), [0, 3]);

    // An NPC skill's own text may be empty: only ??? is no text.
    let skills = |s: &Schema| {
        let skill = |(i, n): (usize, &&str)| {
            let level = vec![
                ("description", ansi(n)),
                ("type_detail", number(BaseType::UShort, i as u64)),
            ];
            let level = row(s, object(s, "Skill"), level);
            row(
                s,
                object(s, "SkillGroup"),
                vec![("levels", rows(vec![level]))],
            )
        };
        names.iter().enumerate().map(skill).collect()
    };
    let filter = "levels[0].description!~\"??\"";
    assert_eq!(found(b"SKIL", "npc_skills", filter, &skills), [0, 2, 3]);
    let filter = "levels[0].type_detail@1..4294967295";
    assert_eq!(found(b"SKIL", "npc_skills", filter, &skills), [1, 2, 3]);

    let costumes = |s: &Schema| {
        let costume = |parts: &[u16; 6]| {
            let parts = Value::Vector(Vector::Scalars {
                base: BaseType::UShort,
                bytes: parts.iter().flat_map(|p| p.to_le_bytes()).collect(),
            });
            row(s, object(s, "DualLayerClothes"), vec![("parts", parts)])
        };
        // The second's text holds "0 0 0 0 0 0" without being it.
        [[0; 6], [10, 0, 0, 0, 0, 0], [0, 0, 0, 0, 0, 33]]
            .iter()
            .map(costume)
            .collect()
    };
    let filter = "parts!=\"0 0 0 0 0 0\"";
    assert_eq!(found(b"DLCL", "records", filter, &costumes), [1, 2]);
}
