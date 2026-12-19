#![allow(clippy::unwrap_used)]

use super::*;
use crate::commands::legacy_stage::tests::{Opened, list};
use crate::commands::legacy_stage::{SkinLook, looked_at};
use crate::commands::tables::with_doc;
use crate::legacy::row_files::entry_now;

/// Each model's number, name and use count.
fn listed(c: &ModelChoices) -> Vec<(usize, &str, u32)> {
    c.models
        .iter()
        .map(|m| (m.model, m.name.as_str(), m.uses))
        .collect()
}

#[test]
fn an_old_clients_items_and_monsters_pick_from_the_clients_own_catalogs() {
    let o = Opened::new();
    let items = o.table(r"Item\Item.SData");
    let ask = |table, field, row| client_choices(&o.state, table, &list(field), row, &[]);

    // A sword: the client's Item\01.ITM, each entry by its mesh. The second sword's model 7 is past it.
    let sword = ask(items, "items", 0).unwrap();
    assert_eq!(
        (
            sword.catalog.as_str(),
            sword.archive_id,
            sword.list,
            sword.rows
        ),
        (r"Item\01.ITM", o.id, Some("entries"), "items")
    );
    assert_eq!(listed(&sword), [(0, "other.3DO", 0), (1, "sword.3DO", 1)]);
    let archive = o.state.archive(o.id).unwrap();
    assert_eq!(
        entry_now(&o.state, &archive, r"Item\01.ITM"),
        Some(sword.entry)
    );

    // Upper armour: the first body that may wear it, whose list it says it is.
    let upper = ask(items, "items", 2).unwrap();
    assert_eq!(upper.catalog, r"Character\Human\humf_upper.MLT");
    assert_eq!(listed(&upper), [(0, "up.3DC", 1)]);
    assert!(
        upper
            .note
            .as_deref()
            .unwrap()
            .contains("Every body has its own")
    );

    // A monster: the client's Monster.MON, every record named by its first part.
    let monsters = o.table(r"Monster\Monster.SData");
    let got = ask(monsters, "monsters", 1).unwrap();
    assert_eq!(
        (got.catalog.as_str(), got.rows),
        (r"Monster\Monster.MON", "monsters")
    );
    assert_eq!(
        listed(&got),
        [
            (0, "body.3DC", 1),
            (1, "body.3DC", 1),
            (2, "body.3DC", 0),
            (3, "body.3DC", 0)
        ]
    );
    // A row that is not there says so.
    assert!(ask(monsters, "monsters", 9).is_err());
}

/// A weapon skin item picks from its weapon type's catalog, its model read from and written to the client's
/// DBWeaponSkinData as an edit of that table: the row it has, else a new one; each write one undo step there.
#[test]
fn a_weapon_skins_model_is_kept_in_its_skin_row() {
    use crate::commands::tables::open_table;
    use studio_formats::tables::Path as ListPath;
    use tauri::async_runtime::block_on;

    let o = Opened::new();
    let items = o.table(r"Item\Item.SData");
    // The first sword becomes a skin of type 201 (drawn on weapon type 1), its skin 263 (bytes 114-115) in the draft.
    let key = [
        Step::Field("items".into()),
        Step::Index(0),
        Step::Field("key".into()),
    ];
    with_doc(&o.state, items, |doc| {
        Ok(doc.session.set(&key, &(201 << 8 | 1).to_string())?)
    })
    .unwrap();
    let byte = |at: usize, text: &str| FieldEdit {
        path: vec![Step::Field("fixed_record".into()), Step::Index(at)],
        text: text.into(),
    };
    let draft = vec![byte(114, "7"), byte(115, "1")];
    let got = client_choices(&o.state, items, &list("items"), 0, &draft).unwrap();
    assert_eq!(got.catalog, r"Item\01.ITM");
    assert!(got.note.as_deref().unwrap().contains("skin 263, type 1"));
    // Counted by the weapons that name each model: the second sword's model 7 is past the list.
    assert_eq!(listed(&got), [(0, "other.3DO", 0), (1, "sword.3DO", 0)]);
    let skin = got.skin.unwrap();
    let sides = |s: &SkinChoice| {
        s.sides
            .iter()
            .map(|x| (x.column, x.model))
            .collect::<Vec<_>>()
    };
    assert_eq!((skin.skin, skin.weapon, skin.row), (263, 1, Some(0)));
    assert_eq!(sides(&skin), [("weapon", 1)]);
    // The stage draws the row's model, or the one the picker looks at; 0 is the weapon's own.
    let drawn = |model| {
        let skin = SkinLook { model, fury: None };
        looked_at(&o.state, items, &list("items"), 0, &draft, None, skin)
    };
    assert_eq!(drawn(None).unwrap().parts[0].mesh, r"Item\3DO\sword.3DO");
    assert!(drawn(Some(0)).unwrap_err().message.contains("weapon's own"));
    // Without its skin number the item has nothing to keep a model in.
    let none = client_choices(&o.state, items, &list("items"), 0, &[]).unwrap_err();
    assert!(none.message.contains("no skin number"), "{}", none.message);

    let archive = o.state.archive(o.id).unwrap();
    let entry = entry_now(&o.state, &archive, WEAPON_SKINS).unwrap();
    assert_eq!(skin.entry, Some(entry));
    let skins = block_on(open_table(&o.state, o.id, entry))
        .unwrap()
        .table_id;
    let item = |draft: &[FieldEdit]| SkinItem {
        table_id: items,
        list: ListPath::from(list("items")),
        row: 0,
        draft: draft.to_vec(),
    };
    let state = set_skin(&o.state, &item(&draft), skins, "weapon", 0).unwrap();
    assert!(state.dirty && state.can_undo);
    let now = client_choices(&o.state, items, &list("items"), 0, &draft).unwrap();
    assert_eq!(sides(&now.skin.unwrap()), [("weapon", 0)]);
    // Drawn as written before any save; the record looked at still draws.
    assert!(drawn(None).unwrap_err().message.contains("is 0"));
    assert_eq!(drawn(Some(1)).unwrap().parts[0].mesh, r"Item\3DO\sword.3DO");
    // The Union of Fury does not use it; a skin of another number gets a row of its own.
    assert!(set_skin(&o.state, &item(&draft), skins, "weapon1", 1).is_err());
    let other = vec![byte(114, "9")];
    set_skin(&o.state, &item(&other), skins, "weapon", 1).unwrap();
    let added = client_choices(&o.state, items, &list("items"), 0, &other)
        .unwrap()
        .skin
        .unwrap();
    assert_eq!(
        (added.skin, added.row, sides(&added)),
        (9, Some(1), vec![("weapon", 1)])
    );
    // Not this client's DBWeaponSkinData: refused.
    assert!(set_skin(&o.state, &item(&other), items, "weapon", 1).is_err());
    // A skin both factions use (faction 6) is drawn as the Alliance of Light sees it, or as the Union of Fury does when
    // asked: here Light's model is 0 (the weapon's own) and Fury's the sword.
    let both = vec![
        byte(114, "9"),
        FieldEdit {
            path: vec![Step::Field("family".into())],
            text: "6".into(),
        },
    ];
    set_skin(&o.state, &item(&both), skins, "weapon", 0).unwrap();
    set_skin(&o.state, &item(&both), skins, "weapon1", 1).unwrap();
    let side = |fury| {
        let skin = SkinLook { model: None, fury };
        looked_at(&o.state, items, &list("items"), 0, &both, None, skin)
    };
    assert!(side(None).unwrap_err().message.contains("is 0"));
    assert!(side(Some(false)).unwrap_err().message.contains("is 0"));
    let fury = side(Some(true)).unwrap();
    assert_eq!(fury.parts[0].mesh, r"Item\3DO\sword.3DO");
    assert!(
        fury.notes
            .iter()
            .any(|n| n.contains("as the Union of Fury sees it"))
    );
}
