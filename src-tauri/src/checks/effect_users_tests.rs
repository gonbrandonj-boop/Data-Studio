//! What plays an effect, in tables made here; `legacy/effect_edit_tests.rs` looks through the four clients.
#![allow(clippy::unwrap_used)]

use studio_formats::fb::{Value, Vector};

use super::super::files::tests::{V, doc, row};
use super::*;

fn found(doc: &TableDocument, file: &str) -> EffectUsers {
    let mut found = EffectUsers::default();
    found.look("list", doc, CodePage::default(), &effect_key(file));
    found
}

#[test]
fn a_monsters_and_a_weapons_effects_are_found_by_their_files() {
    let name = |n: &'static str| row("Name", vec![("bytes", V::Text(n))]);
    let model = |fourth, fifth| {
        let sounds = ["a.wav", "", "", "", "", "bite.EFT", "", fourth].map(name);
        let values = vec![
            ("sounds", V::Rows(sounds.into())),
            ("extended_reference", V::Text(fifth)),
        ];
        row("ModelRecord", values)
    };
    let mut bone = model("", "");
    let schema = studio_formats::tables::legacy_layout::schema().unwrap();
    let at = schema.objects[bone.object].field_index("events").unwrap();
    let object = schema
        .objects
        .iter()
        .position(|o| o.short_name() == "ModelEvent")
        .unwrap();
    bone.fields[at] = Some(Value::Vector(Vector::Structs {
        object,
        bytes: vec![0; 8],
    }));
    let records = vec![model("spark.EFT", "SPARK.eft"), model("", ""), bone];
    let list = doc(
        *b"MON_",
        row("ModelCatalog", vec![("records", V::Rows(records))]),
    );
    let of = |file| found(&list, file).tables;
    // A pack's name and the client's are one file; its two places are one line.
    let spark = &of(r"Effect\spark.ef2")[0];
    assert_eq!(spark.rows, ["row 0: effect file 4, effect file 5"]);
    assert_eq!(of(r"data\Effect\Bite.EFT")[0].found, 3);
    assert_eq!(of("monster.EFT")[0].rows, ["row 2: stays on a bone"]);
    // A sound is no effect.
    assert!(of("a.wav").is_empty() && of("gone.EFT").is_empty());

    let entry = |effect: i32| {
        row(
            "MappingEntry",
            vec![("effect", V::N(u64::from(effect as u32)))],
        )
    };
    let entries = [-1, 1, 0, 1, 4].map(entry);
    let weapons = doc(
        *b"ITM_",
        row("Mapping", vec![("entries", V::Rows(entries.into()))]),
    );
    let fire = found(&weapons, "item_F.EFT").tables;
    assert_eq!(
        fire[0].rows,
        ["row 1: weapon effect", "row 3: weapon effect"]
    );
}
