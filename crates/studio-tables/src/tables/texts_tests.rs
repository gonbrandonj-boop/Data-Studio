//! The texts of a table ([`super`]), in tables of the built-in layout.

use super::*;
use crate::fb::Scalar;
use crate::tables::legacy_layout::{LAYOUT, schema, store};
use crate::tables::rules_for;

enum V {
    N(u64),
    Text(&'static str),
    Bytes(&'static [u8]),
    Rows(Vec<Table>),
}

fn row(object: &str, values: Vec<(&str, V)>) -> Table {
    let s = schema().unwrap();
    let is = |o: &crate::fb::Object| o.short_name() == object;
    let at = s.objects.iter().position(is).unwrap();
    let mut out = Table::new(at, s.objects[at].fields.len());
    for (name, value) in values {
        let i = s.objects[at].field_index(name).unwrap();
        let base = s.objects[at].fields[i].ty.base;
        out.fields[i] = Some(match value {
            V::N(n) => Value::Scalar(Scalar::new(base, n)),
            V::Text(text) => Value::String(text.as_bytes().to_vec()),
            V::Bytes(bytes) => Value::Vector(Vector::Scalars {
                base: BaseType::UByte,
                bytes: bytes.to_vec(),
            }),
            V::Rows(rows) => Value::Vector(Vector::Tables(rows)),
        });
    }
    out
}

fn found(id: [u8; 4], root: Table, page: CodePage) -> Vec<(String, String)> {
    let doc = TableDocument::from_root(id, LAYOUT, &store().unwrap(), root).unwrap();
    let all = texts(&doc, rules_for(&id).unwrap(), page, &|| false).unwrap();
    let path = |path: &Path| {
        let step = |s: &Step| match s {
            Step::Field(f) => f.clone(),
            Step::Index(i) => i.to_string(),
        };
        path.iter().map(step).collect::<Vec<_>>().join("/")
    };
    (all.unwrap().iter())
        .map(|t| (path(&t.path), t.text.clone()))
        .collect()
}

#[test]
fn a_quest_table_gives_its_names_greetings_and_descriptions_where_they_are() {
    let npc = row(
        "Npc",
        vec![
            ("key", V::N((1 << 16) | 7)),
            ("name", V::Text("Gate keeper")),
            ("greeting", V::Text("Where to?")),
        ],
    );
    let quest = row(
        "Quest",
        vec![
            ("id", V::N(3)),
            ("name", V::Text("A lost ring")),
            (
                "description",
                V::Text("Bring the ring back.\nIt is in the cave."),
            ),
        ],
    );
    let unnamed = row("Quest", vec![("id", V::N(4)), ("name", V::Text("  "))]);
    let root = row(
        "NpcQuestTable",
        vec![
            ("npcs", V::Rows(vec![npc])),
            ("quests", V::Rows(vec![quest, unnamed])),
        ],
    );
    let all = found(*b"NPCQ", root, CodePage::default());
    // Row after row; a row's fields in the order the layout keeps them, which is by name.
    let want = [
        ("npcs/0/greeting", "Where to?"),
        ("npcs/0/name", "Gate keeper"),
        (
            "quests/0/description",
            "Bring the ring back.\nIt is in the cave.",
        ),
        ("quests/0/name", "A lost ring"),
    ];
    let want: Vec<_> = (want.iter())
        .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
        .collect();
    assert_eq!(all, want);
}

/// An item's description is bytes in the client's code page: read in that page, up to its first NUL. Bytes that are
/// no text of the page's (a control character among them) are left out, never shown as letters they are not.
#[test]
fn a_code_page_text_is_read_in_the_page_up_to_its_nul_and_odd_bytes_are_no_text() {
    let cyrillic = CodePage::from_label("windows-1251").unwrap();
    let item = |key: u64, description: &'static [u8]| {
        row(
            "Item",
            vec![
                ("key", V::N(key)),
                ("name", V::Text("Sword")),
                ("description", V::Bytes(description)),
            ],
        )
    };
    let root = row(
        "ItemTable",
        vec![(
            "items",
            V::Rows(vec![
                item(257, b"\xcc\xe5\xf7\0junk"),
                item(258, b"\x01\x02\x03"),
                item(259, b""),
            ]),
        )],
    );
    let all = found(*b"ITEM", root, cyrillic);
    let descriptions: Vec<_> = (all.iter())
        .filter(|(path, _)| path.ends_with("description"))
        .collect();
    assert_eq!(
        descriptions,
        [&("items/0/description".to_owned(), "Меч".to_owned())]
    );
    assert_eq!(all.iter().filter(|(_, t)| t == "Sword").count(), 3);
}

#[test]
fn a_stopped_reading_gives_nothing() {
    let root = row(
        "ItemTable",
        vec![("items", V::Rows(vec![row("Item", vec![("key", V::N(1))])]))],
    );
    let doc = TableDocument::from_root(*b"ITEM", LAYOUT, &store().unwrap(), root).unwrap();
    let rules = rules_for(b"ITEM").unwrap();
    let none = texts(&doc, rules, CodePage::default(), &|| true).unwrap();
    assert!(none.is_none());
}
