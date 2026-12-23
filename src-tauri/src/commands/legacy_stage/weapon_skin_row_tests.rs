//! A weapon skin table's own row on the stage: the model each faction sees on a weapon of the row's type, by the rules
//! a skin item's row is read with (`looks::skinned`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::legacy::looks::WEAPON_SKINS;
use studio_formats::tables::Step;
use studio_formats::tables::session::FieldEdit;

use super::tests::{Opened, list};
use super::{SkinLook, looked_at, target};

/// The small client's own weapon skin table: skin 263 on weapon type 1 draws record 1 of `Item\01.ITM` (the sword) for
/// the Alliance of Light and keeps the weapon's own for the Union of Fury.
fn client() -> (Opened, u64) {
    let o = Opened::new();
    let table = o.table(WEAPON_SKINS);
    (o, table)
}

/// A weapon skin table as Episode 8 keeps it: whole numbers under the game's own column names.
fn skins(records: &[[i64; 4]]) -> Vec<u8> {
    let columns = ["skin", "type", "weapon", "weapon1"];
    let mut out = vec![0; 0x80];
    out.extend((columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend((records.len() as u32).to_le_bytes());
    out.extend(records.iter().flatten().flat_map(|v| v.to_le_bytes()));
    out
}

fn typed(field: &str, text: &str) -> FieldEdit {
    FieldEdit {
        path: vec![Step::Field(field.to_owned())],
        text: text.to_owned(),
    }
}

/// Every mesh drawn, by its file name.
fn meshes(t: &super::ClientTarget) -> Vec<&str> {
    (t.parts.iter())
        .map(|p| p.mesh.rsplit('\\').next().unwrap_or_default())
        .collect()
}

const FURY: SkinLook = SkinLook {
    model: None,
    fury: Some(true),
};

#[test]
fn a_row_draws_its_model_for_the_faction_asked_and_says_when_a_faction_keeps_the_weapons_own() {
    let (o, table) = client();
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!((t.kind, t.worn), ("held", false));
    assert_eq!(meshes(&t), ["sword.3DO"]);
    let e = looked_at(&o.state, table, &list("records"), 0, &[], None, FURY).unwrap_err();
    assert!(
        e.message.contains("model for the Union of Fury is 0")
            && e.message.contains("the equipped weapon's own model"),
        "{}",
        e.message
    );
}

#[test]
fn a_faction_whose_model_is_0_does_not_take_the_other_factions_model_away() {
    // The other way round: the weapon's own for the Alliance of Light, the sword for the Union of Fury.
    let copy = r"Kept\DBWeaponSkinData.SData";
    let o = Opened::with(None, vec![(copy, skins(&[[264, 1, 0, 1]]))]);
    let table = o.table(copy);
    let e = target(&o.state, table, &list("records"), 0, &[], None).unwrap_err();
    assert!(
        e.message.contains("model for the Alliance of Light is 0"),
        "{}",
        e.message
    );
    let t = looked_at(&o.state, table, &list("records"), 0, &[], None, FURY).unwrap();
    assert_eq!(meshes(&t), ["sword.3DO"]);
}

#[test]
fn a_row_the_game_drops_is_drawn_for_neither_faction() {
    // A model of one faction past 65535 or below 0, or a skin of 0: the loader drops the row whole.
    let rows = [[265, 1, 1, 70000], [266, 1, -1, 1], [0, 1, 1, 1]];
    let copy = r"Kept\DBWeaponSkinData.SData";
    let o = Opened::with(None, vec![(copy, skins(&rows))]);
    let table = o.table(copy);
    for (row, said) in [(0, "model 70000"), (1, "model -1"), (2, "skin 0")] {
        for side in [SkinLook::default(), FURY] {
            let e = looked_at(&o.state, table, &list("records"), row, &[], None, side).unwrap_err();
            assert!(
                e.message.contains(said) && e.message.contains("the game drops the row"),
                "{row}: {}",
                e.message
            );
        }
    }
}

#[test]
fn a_model_typed_and_not_applied_is_drawn_as_typed() {
    let (o, table) = client();
    let fury = [typed("weapon1", "1")];
    let t = looked_at(&o.state, table, &list("records"), 0, &fury, None, FURY).unwrap();
    assert_eq!(meshes(&t), ["sword.3DO"]);
    // Nothing was written: the Union of Fury keeps the weapon's own again.
    assert!(looked_at(&o.state, table, &list("records"), 0, &[], None, FURY).is_err());
}

#[test]
fn a_model_past_the_list_and_a_type_no_skin_reaches_are_refused_in_words() {
    let (o, table) = client();
    let past = [typed("weapon", "7")];
    let e = target(&o.state, table, &list("records"), 0, &past, None).unwrap_err();
    assert!(e.message.contains(r"Item\01.ITM"), "{}", e.message);
    // A type the table's own rule refuses cannot be typed, so a file that holds one is read: a copy of the table in
    // another folder, with a row for a helmet's type.
    let copy = r"Kept\DBWeaponSkinData.SData";
    let o = Opened::with(None, vec![(copy, skins(&[[264, 16, 1, 1]]))]);
    let table = o.table(copy);
    let e = target(&o.state, table, &list("records"), 0, &[], None).unwrap_err();
    assert!(
        e.message
            .contains("no skin item reaches the row of type 16"),
        "{}",
        e.message
    );
    let e = target(&o.state, table, &list("records"), 9, &[], None).unwrap_err();
    assert!(
        e.message.contains("the weapon skin table has no row 9"),
        "{}",
        e.message
    );
}
