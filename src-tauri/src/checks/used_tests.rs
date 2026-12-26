//! Where an item is named ([`super`]), in tables made here and in the old clients.

use std::path::PathBuf;

use studio_formats::fb::{Table, Value, Vector};
use studio_formats::tables::Step;
use studio_formats::tables::legacy_layout::schema;
use studio_formats::tables::text::CodePage;

use super::super::files::tests::{V, doc, row};
use super::*;

/// An NPC of type 1 that sells `goods` (type, id).
fn seller(template: u64, name: &'static str, goods: &[(u8, u8)]) -> Table {
    let s = schema().unwrap();
    let object = s.objects.iter().position(|o| o.short_name() == "ShopItem");
    let mut npc = row(
        "Npc",
        vec![("key", V::N((1 << 16) | template)), ("name", V::Text(name))],
    );
    let at = s.objects[npc.object].field_index("shop_items").unwrap();
    npc.fields[at] = Some(Value::Vector(Vector::Structs {
        object: object.unwrap(),
        bytes: goods.iter().flat_map(|&(t, id)| [t, id]).collect(),
    }));
    npc
}

fn npcs(rows: Vec<Table>) -> TableDocument {
    doc(
        *b"NPCQ",
        row("NpcQuestTable", vec![("npcs", V::Rows(rows))]),
    )
}

fn place(title: &str) -> Place {
    Place {
        title: title.to_owned(),
        ..Place::default()
    }
}

fn told(used: &Used) -> Vec<String> {
    let step = |s: &Step| match s {
        Step::Index(i) => i.to_string(),
        Step::Field(f) => f.clone(),
    };
    let one = |p: &BrokenLink| {
        let path: Vec<String> = p.path.iter().map(step).collect();
        format!(
            "{}: {} ({}, {})",
            used.tables[p.table].title,
            path.join("/"),
            p.key.as_deref().unwrap_or("-"),
            p.name.as_deref().unwrap_or("-")
        )
    };
    used.places.iter().map(one).collect()
}

#[test]
fn the_merchants_that_sell_an_item_are_named_with_their_slots() {
    let sword = (1 << 8) | 5;
    let first = npcs(vec![
        seller(1, "Smith", &[(1, 5), (1, 6)]),
        seller(2, "Guard", &[]),
        seller(3, "Trader", &[(0, 0), (1, 5)]),
    ]);
    let other = npcs(vec![seller(9, "Cook", &[(2, 5)])]);
    let read = vec![
        (place("NpcQuest.SData"), Ok(first)),
        (place("Broken.SData"), Err("it is cut short".to_owned())),
        (place("Other.SData"), Ok(other)),
    ];
    let used = used_in(read, CodePage::default(), sword).unwrap();
    assert_eq!(
        told(&used),
        [
            "NpcQuest.SData: npcs/0/shop_items/0/type_id (65537, Smith)",
            "NpcQuest.SData: npcs/2/shop_items/1/type_id (65539, Trader)",
        ]
    );
    assert_eq!(
        (used.found, used.tables.len(), used.tables[0].found),
        (2, 1, 2)
    );
    assert_eq!(used.unread.len(), 1);
    assert_eq!(used.unread[0].title, "Broken.SData");
}

#[test]
fn an_item_nothing_names_and_the_empty_slot_find_nothing() {
    let table = || {
        vec![(
            place("NpcQuest.SData"),
            Ok(npcs(vec![seller(1, "Smith", &[(0, 0), (1, 5)])])),
        )]
    };
    for key in [(1 << 8) | 6, 0] {
        let used = used_in(table(), CodePage::default(), key).unwrap();
        assert_eq!(
            (used.found, used.tables.len(), used.places.len()),
            (0, 0, 0)
        );
    }
}

#[test]
fn more_places_than_are_sent_are_still_counted() {
    let goods = vec![(1, 5); 200];
    let rows = (1..=3).map(|n| seller(n, "Smith", &goods)).collect();
    let used = used_in(
        vec![(place("NpcQuest.SData"), Ok(npcs(rows)))],
        CodePage::default(),
        (1 << 8) | 5,
    )
    .unwrap();
    assert_eq!((used.found, used.places.len()), (600, SHOWN));
}

/// What the rules find in the old clients' own tables, printed with the time it takes. Needs `STUDIO_LEGACY_SAMPLES`.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn old_clients_say_where_their_items_are_named() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from) else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let work = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(work.path().to_owned());
        let sah = samples.join(client).join("data.sah");
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        let mut most = 0;
        for key in [(100 << 8) | 1, (25 << 8) | 1, (1 << 8) | 1, (44 << 8) | 1] {
            let start = std::time::Instant::now();
            let used = item_used(&state, id, key).unwrap();
            most = most.max(used.found);
            eprintln!(
                "{client} item {}:{}: {} places in {:?}, {:?}; unread {:?}; first {:?}",
                key >> 8,
                key & 255,
                used.found,
                used.tables
                    .iter()
                    .map(|t| (&t.title, t.found))
                    .collect::<Vec<_>>(),
                start.elapsed(),
                used.unread.len(),
                told(&used).into_iter().take(4).collect::<Vec<_>>()
            );
        }
        assert!(
            most > 0,
            "{client}: none of the items asked for is named anywhere"
        );
    }
}
