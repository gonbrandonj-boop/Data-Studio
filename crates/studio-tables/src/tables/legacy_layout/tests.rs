//! The built-in layout: every legacy table and list, each the client's own declaration.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::fb::Table;
use crate::table_kind::root_object_name;
use crate::tables::TableDocument;

/// Every table the studio reads from a legacy file (`sdata.rs`, `sdata/ep8_file.rs`, `tables/raw_file.rs`,
/// `tables/legacy_lists.rs`).
const LEGACY_TABLES: [&[u8; 4]; 23] = [
    b"SIGL", b"SIGE", b"WSKN", b"ITEM", b"MONS", b"SKIL", b"NPCQ", b"CASH", b"SETI", b"KILL",
    b"DLCL", b"GILD", b"TRMD", b"TRWP", b"MON_", b"ITM_", b"MLT_", b"ALT_", b"PRST", b"CPRO",
    b"CTEX", b"EMBL", b"MONX",
];

/// The fields of `Monster` after the client's own: Episode 8's colour, with the defaults a monster without one
/// draws with.
const MONSTER_COLOUR: [(&str, &str); 4] = [
    ("colortype", "ubyte = 1"),
    ("colorhue", "ushort"),
    ("colorsaturation", "ubyte = 50"),
    ("colorlight", "ubyte"),
];

#[test]
fn every_legacy_table_and_list_is_built_in_and_cooks_an_empty_table() {
    let store = store().unwrap();
    let schema = store.get(LAYOUT).unwrap();
    for id in LEGACY_TABLES {
        let root = root_object_name(id).unwrap();
        let object = schema.object_index(root);
        assert!(object.is_some(), "{root}");
        let object = object.unwrap();
        let empty = Table::new(object, schema.objects[object].fields.len());
        TableDocument::from_root(*id, LAYOUT, &store, empty)
            .unwrap()
            .encode_verified(&store)
            .unwrap();
    }
}

#[test]
fn ids_follow_the_declarations_and_structs_are_laid_out_as_flatc_does() {
    let schema = schema().unwrap();
    let object = |name: &str| {
        let at = schema.object_index(name).unwrap();
        &schema.objects[at]
    };
    let field = |table: &str, name: &str| {
        let o = object(table);
        o.fields[o.field_index(name).unwrap()].clone()
    };
    assert_eq!(
        (field("Item", "key").id, field("Item", "cast_time").id),
        (0, 36)
    );
    assert_eq!(field("Item", "cast_time").offset, 4 + 2 * 36);
    // The server's numbers live here at the client's own ids, where the client's table has them deprecated.
    let game = game_schema().unwrap();
    let skill = &game.objects[game.object_index("Skill").unwrap()];
    let deprecated: Vec<_> = skill.fields.iter().filter(|f| f.deprecated).collect();
    assert_eq!(deprecated.len(), 20);
    for f in deprecated {
        let here = field("Skill", &f.name);
        assert!(!here.deprecated && here.id == f.id, "{}", f.name);
    }
    assert_eq!(field("Skill", "tactic_zone_bound").id, 65);
    // As a `.bfbs` holds them: fields sorted by name, `declared` in id order.
    let item = object("Item");
    assert!(item.fields.windows(2).all(|w| w[0].name < w[1].name));
    assert_eq!(item.fields[item.declared[0]].name, "key");
    for (name, size, align) in [
        ("Pair16", 4, 2),
        ("ShopItem", 2, 1),
        ("QuestItem", 3, 1),
        ("CashItem", 8, 4),
        ("ModelEvent", 8, 4),
    ] {
        let o = object(name);
        assert!(o.is_struct, "{name}");
        assert_eq!((o.bytesize, o.minalign), (size, align), "{name}");
    }
    assert_eq!(field("CashItem", "count").offset, 4);
    let defaults = MONSTER_COLOUR.map(|(name, _)| field("Monster", name).default_integer);
    assert_eq!(defaults, [1, 0, 50, 0]);
    assert_eq!(field("Monster", "colorhue").ty.base, BaseType::UShort);
    let vector = field("Mapping", "entries").ty;
    assert_eq!(
        schema.objects[usize::try_from(vector.index).unwrap()].name,
        "MappingEntry"
    );
}

#[test]
fn text_it_cannot_read_is_refused() {
    for bad in [
        "table Item { key ushort; }",
        "enum Kind { A }",
        "table Item { key: ushort; next: Missing; }",
        "table Item { key: ushort = one; }",
    ] {
        assert!(declarations(bad).and_then(|d| build(&d)).is_err(), "{bad}");
    }
    let nested = declarations("struct A { x: ubyte; } struct B { a: A; }").unwrap();
    assert!(build(&nested).is_err());
}
