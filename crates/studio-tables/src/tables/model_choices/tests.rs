#![allow(clippy::unwrap_used)]

use super::*;
use crate::tables::TableDocument;
use crate::tables::looks::tests::{V, doc, names};
use crate::tables::models::NO_OWN_MODEL;

use V::{Bytes, Int, Tables};

fn list(name: &str) -> Vec<Step> {
    vec![Step::Field(name.to_owned())]
}

/// A 134-byte record of `item_type`; `set`: (byte, value) pairs.
fn fixed(item_type: u8, set: &[(usize, u8)]) -> Vec<u8> {
    let mut fixed = vec![0; 134];
    fixed[0] = item_type;
    for &(at, v) in set {
        fixed[at] = v;
    }
    fixed
}

/// An item row: its type and id in the key, its model, its fixed record, family and the jobs that may use it.
fn item<'a>(
    item_type: u8,
    model: i32,
    fixed: &'a [u8],
    family: i32,
    jobs: &'a [u8],
) -> Vec<(&'a str, V<'a>)> {
    vec![
        ("key", Int(i32::from(item_type) << 8 | 1)),
        ("model", Int(model)),
        ("fixed_record", Bytes(fixed)),
        ("family", Int(family)),
        ("jobs", Bytes(jobs)),
        ("special", Int(0)),
    ]
}

const FIGHTER: &[u8] = &[1, 0, 0, 0, 0, 0];
const ARCHER: &[u8] = &[0, 0, 0, 1, 0, 0];

#[test]
fn each_item_type_picks_the_catalog_its_route_draws() {
    let records = [
        fixed(1, &[]),
        fixed(19, &[]),
        fixed(17, &[]),
        fixed(150, &[]),
        fixed(24, &[]),
        fixed(120, &[]),
        fixed(42, &[(95, 1), (2, 4)]),
        fixed(42, &[(122, 4)]),
        fixed(121, &[(114, 9)]),
        fixed(22, &[]),
        fixed(214, &[(114, 1)]),
        fixed(140, &[]),
    ];
    let types = [1, 19, 17, 150, 24, 120, 42, 42, 121, 22, 214, 140];
    let rows = types
        .iter()
        .zip(&records)
        .map(|(&t, f)| item(t, 4, f, 0, FIGHTER))
        .collect();
    let (schema, root) = doc(vec![("items", Tables(rows))]);
    let pick = |row| row_pick("ITEM", &schema, &root, &list("items"), row, false).unwrap();
    let file = |p: Pick| match p.source {
        Source::File(path) => path,
        other => panic!("{other:?}"),
    };
    // A weapon or shield: the type's own Item\NN.ITM.
    let sword = pick(0).unwrap();
    assert_eq!(
        (sword.group.clone(), sword.records, sword.model),
        (Group::Held(r"Item\01.ITM".into()), Records::Mapping, 4)
    );
    assert_eq!(file(sword), r"Item\01.ITM");
    assert_eq!(file(pick(1).unwrap()), r"Item\19.ITM");
    // Armour: the row of the wearer's part list, each body its own; the first body that may wear it is named.
    let upper = pick(2).unwrap();
    assert_eq!(
        (upper.group.clone(), upper.records),
        (Group::Armour(0), Records::Mapping)
    );
    let note = upper.note.clone().unwrap();
    assert!(
        note.contains("Human man Fighter") && note.contains("Every body has its own"),
        "{note}"
    );
    assert_eq!(file(upper), r"Character\Human\humf_upper.MLT");
    let costume = pick(3).unwrap();
    assert_eq!(
        (costume.group, costume.source, costume.records),
        (Group::Costume, Source::Costumes, Records::Costumes)
    );
    let cloak = pick(4).unwrap();
    assert_eq!(
        (cloak.group.clone(), cloak.records),
        (Group::Cloak, Records::Cloaks)
    );
    assert_eq!(file(cloak), r"cloak\Character\Human\1_humf.pc");
    let pet = pick(5).unwrap();
    assert_eq!(
        (pet.group, pet.source, pet.records),
        (Group::Pet, Source::Monsters, Records::Pets)
    );
    // An Episode 8 mount reads the Model (record byte 2) in its rider's race's catalog; any other reads byte 122.
    let mount = pick(6).unwrap();
    assert_eq!(
        (mount.group.clone(), mount.records, mount.model),
        (Group::Mount, Records::Entities, 4)
    );
    assert!(mount.note.clone().unwrap().contains("Human"));
    assert_eq!(file(mount), r"Vehicle\Vehicle_Hu_01.MON");
    assert!(pick(7).unwrap_err().contains("byte 122"));
    // A wing picks the monster template its Wing model (record bytes 114-115) names; a ring draws nothing: no catalog,
    // in words.
    let wing = pick(8).unwrap();
    assert_eq!(
        (
            wing.group.clone(),
            wing.source.clone(),
            wing.records,
            wing.model
        ),
        (Group::WingItem, Source::Monsters, Records::Templates, 9)
    );
    assert!(wing.note.unwrap().contains("bytes 114-115"));
    assert_eq!(pick(9).unwrap_err(), NO_OWN_MODEL);
    // The newer client's weapon skin picks from its weapon type's catalog, its model kept in its DBWeaponSkinData row;
    // a sigil has no model.
    let skin = pick(10).unwrap();
    assert_eq!(
        (skin.group.clone(), skin.records),
        (Group::Skin(r"Item\14.ITM".into()), Records::Mapping)
    );
    assert!(
        skin.note
            .clone()
            .unwrap()
            .contains("DBWeaponSkinData (skin 1, type 14)")
    );
    assert_eq!(file(skin), r"Item\14.ITM");
    assert!(pick(11).unwrap_err().starts_with("A sigil has no model"));
    // A row past the list says so.
    assert!(pick(12).is_err());
}

#[test]
fn monsters_npcs_and_an_npcquest_sdata_pick_their_catalogs() {
    let creatures = |rows: &[(i32, i32)]| {
        Tables(
            rows.iter()
                .map(|&(m, level)| vec![("model", Int(m)), ("level", Int(level))])
                .collect(),
        )
    };
    let (schema, root) = doc(vec![
        ("monsters", creatures(&[(12, 1000), (55, 80)])),
        ("actors", creatures(&[(55, 0)])),
        ("npcs", creatures(&[(7, 0)])),
    ]);
    let pick = |id, field, row, sdata| row_pick(id, &schema, &root, &list(field), row, sdata);
    let file = |p: Pick| (p.group, p.source, p.records, p.model);
    let at = |path: &str| Source::File(path.to_owned());
    // A template of level 1000 is a wing's.
    assert_eq!(
        file(pick("MONS", "monsters", 0, false).unwrap().unwrap()),
        (
            Group::Wing,
            at(r"Character\Wing\Wing.MON"),
            Records::Entities,
            12
        )
    );
    assert_eq!(
        file(pick("MONS", "monsters", 1, false).unwrap().unwrap()),
        (
            Group::Monster,
            at(r"Monster\Monster.MON"),
            Records::Entities,
            55
        )
    );
    // The note is an old client's too, whose wings read only Character\Wing: Episode 8's
    // WingEp8 is said by the command only.
    let note = pick("MONS", "monsters", 0, false)
        .unwrap()
        .unwrap()
        .note
        .unwrap();
    assert!(note.contains(r"Character\Wing\Wing.MON"), "{note}");
    assert!(!note.contains("WingEp8") && !note.contains("121"), "{note}");
    // 55, which draws no body, is still a number of the catalog the field names.
    assert_eq!(
        file(pick("NACT", "actors", 0, false).unwrap().unwrap()),
        (Group::Npc, at(r"Npc\Npc.MON"), Records::Entities, 55)
    );
    // An NpcQuest.SData's Portrait model is the body; an NPC quest table's is a picture, which the picker does not
    // serve.
    assert_eq!(
        file(pick("NPCQ", "npcs", 0, true).unwrap().unwrap()),
        (Group::Npc, at(r"Npc\Npc.MON"), Records::Entities, 7)
    );
    assert_eq!(pick("NPCQ", "npcs", 0, false), None);
    assert_eq!(pick("SKIL", "skills", 0, false), None);
    assert!(pick("MONS", "monsters", 2, false).unwrap().is_err());
}

#[test]
fn uses_count_the_rows_of_one_catalog_whichever_body_wears_them() {
    let (sword, shield, upper) = (fixed(1, &[]), fixed(19, &[]), fixed(17, &[]));
    let rows = vec![
        item(1, 3, &sword, 0, FIGHTER),
        item(1, 3, &sword, 0, FIGHTER),
        item(45, 4, &sword, 0, FIGHTER), // type 45 is a one-handed sword too
        item(19, 3, &shield, 0, FIGHTER),
        item(17, 5, &upper, 0, FIGHTER),
        item(17, 5, &upper, 1, ARCHER), // an Elf's upper armour: another list, the same row
        item(22, 3, &shield, 0, FIGHTER), // a ring has no model: counted nowhere
    ];
    let creatures = |rows: &[(i32, i32)]| {
        Tables(
            rows.iter()
                .map(|&(m, level)| vec![("model", Int(m)), ("level", Int(level))])
                .collect(),
        )
    };
    let (schema, root) = doc(vec![
        ("items", Tables(rows)),
        ("monsters", creatures(&[(2, 1), (2, 5), (7, 1), (2, 1000)])),
    ]);
    let count = |id, field, group: Group| uses(id, &schema, &root, &list(field), false, &group);
    assert_eq!(
        count("ITEM", "items", Group::Held(r"Item\01.ITM".into())),
        BTreeMap::from([(3, 2), (4, 1)])
    );
    assert_eq!(
        count("ITEM", "items", Group::Held(r"Item\19.ITM".into())),
        BTreeMap::from([(3, 1)])
    );
    assert_eq!(
        count("ITEM", "items", Group::Armour(0)),
        BTreeMap::from([(5, 2)])
    );
    assert_eq!(count("ITEM", "items", Group::Pet), BTreeMap::new());
    assert_eq!(
        count("MONS", "monsters", Group::Monster),
        BTreeMap::from([(2, 2), (7, 1)])
    );
    assert_eq!(
        count("MONS", "monsters", Group::Wing),
        BTreeMap::from([(2, 1)])
    );
}

#[test]
fn each_catalog_names_its_records_by_number() {
    let record = |r: &Record| (r.model, r.row, r.name.clone());
    let read = |records: Records, (schema, root): (Schema, Table)| {
        super::records(records, &schema, &root)
            .unwrap()
            .iter()
            .map(record)
            .collect::<Vec<_>>()
    };
    // A .MON catalog: each record by its first part's mesh; one without a part by nothing.
    let part = |mesh: &'static str| vec![("parts", names("mesh", &[mesh]))];
    let mon = doc(vec![(
        "records",
        Tables(vec![
            part("Wolf.3DC"),
            vec![("parts", Tables(Vec::new()))],
            part("Bear.3DC"),
        ]),
    )]);
    assert_eq!(
        read(Records::Entities, mon),
        [
            (0, Some(0), "Wolf.3DC".into()),
            (1, Some(1), String::new()),
            (2, Some(2), "Bear.3DC".into())
        ]
    );
    // An .ITM or .MLT: each entry by its mesh; one whose mesh is past the names by nothing.
    let entry = |mesh| vec![("mesh", Int(mesh))];
    let itm = doc(vec![
        ("meshes", names("bytes", &["a.3DO", "b.3DO"])),
        ("entries", Tables(vec![entry(1), entry(0), entry(9)])),
    ]);
    assert_eq!(
        read(Records::Mapping, itm),
        [
            (0, Some(0), "b.3DO".into()),
            (1, Some(1), "a.3DO".into()),
            (2, Some(2), String::new())
        ]
    );
    // Pets: template 4000 + n is model n.
    let mut templates: Vec<Vec<(&str, V)>> = (0..4000)
        .map(|_| vec![("display_name", Bytes(b"x"))])
        .collect();
    templates.push(vec![("display_name", Bytes(b"Cat"))]);
    templates.push(vec![("display_name", Bytes(b"Owl"))]);
    let pets = doc(vec![("monsters", Tables(templates))]);
    assert_eq!(
        read(Records::Pets, pets),
        [(0, Some(4000), "Cat".into()), (1, Some(4001), "Owl".into())]
    );
    // A wing's templates: only the wings (level 1000), each by its own number; monsters are left out.
    let all = vec![
        vec![("display_name", Bytes(b"Bat")), ("level", Int(12))],
        vec![
            ("display_name", Bytes(b"Wings of Angels")),
            ("level", Int(1000)),
        ],
    ];
    let templates = doc(vec![("monsters", Tables(all))]);
    assert_eq!(
        read(Records::Templates, templates),
        [(1, Some(1), "Wings of Angels".into())]
    );
    // A costume is found by its index, not its place. DLCL rows have no names of their own: the command names them by
    // the item that wears each (`labels::costume_names`), as the costume table does; one no item names, by its part rows.
    let parts = [12, 0, 12, 0, 13, 0, 14, 0, 0, 0, 1, 1];
    let costumes = doc(vec![(
        "records",
        Tables(vec![
            vec![("index", Int(7)), ("parts", Bytes(&parts))],
            vec![("index", Int(2)), ("parts", Bytes(&parts[..4]))],
        ]),
    )]);
    assert_eq!(
        read(Records::Costumes, costumes),
        [
            (7, Some(0), "Part rows 12, 12, 13, 14, 0, 257".into()),
            (2, Some(1), String::new())
        ]
    );
    // A cloak profile: each control record by its cloth mesh; one naming none by nothing. Its controls are no rows.
    let mut controls = vec![0; 2 * crate::tables::looks::CONTROL];
    controls[crate::tables::looks::CONTROL] = 7;
    let cloaks = doc(vec![
        ("controls", Bytes(&controls)),
        ("base_meshes", names("asset_name", &["c0.3DC"])),
        ("cloth_meshes", names("asset_name", &[])),
    ]);
    assert_eq!(
        read(Records::Cloaks, cloaks),
        [(0, None, "c0.3DC".into()), (1, None, String::new())]
    );
    // An old client's profile keeps its records as capes, each by its mesh, and no control bytes: listed as drawn.
    let capes = doc(vec![
        ("controls", Bytes(&[])),
        (
            "capes",
            Tables(vec![
                vec![("mesh", Int(1))],
                vec![("mesh", Int(0))],
                vec![("mesh", Int(-1))],
            ]),
        ),
        ("base_meshes", names("asset_name", &["c0.3DC", "c1.3DC"])),
    ]);
    assert_eq!(
        read(Records::Cloaks, capes),
        [
            (0, None, "c1.3DC".into()),
            (1, None, "c0.3DC".into()),
            (2, None, String::new())
        ]
    );
    assert_eq!(
        [
            Records::Entities,
            Records::Mapping,
            Records::Pets,
            Records::Costumes,
            Records::Cloaks,
            Records::Templates
        ]
        .map(Records::list),
        [
            Some("records"),
            Some("entries"),
            Some("monsters"),
            Some("records"),
            None,
            Some("monsters")
        ]
    );
}

/// A weapon skin's row: its skin number, its weapon type, and the columns of the factions that may use it; one without
/// a skin number has nothing to pick, and its Model field is counted for no catalog.
#[test]
fn a_weapon_skin_picks_by_its_skin_row() {
    let records = [
        fixed(201, &[(114, 7), (115, 1)]),
        fixed(219, &[(114, 2)]),
        fixed(234, &[(114, 2)]),
        fixed(205, &[]),
    ];
    let rows = vec![
        item(201, 5, &records[0], 0, FIGHTER),
        item(219, 5, &records[1], 4, FIGHTER),
        item(234, 5, &records[2], 6, FIGHTER),
        item(205, 5, &records[3], 0, FIGHTER),
        item(1, 5, &records[0], 0, FIGHTER),
    ];
    let (schema, root) = doc(vec![("items", Tables(rows))]);
    let of = |row, t| skin_of(&schema, &root, row, t).unwrap().unwrap();
    assert_eq!(
        of(0, 201),
        SkinOf {
            skin: 263,
            weapon: 1,
            columns: &["weapon"]
        }
    );
    assert_eq!(
        (of(1, 219).weapon, of(1, 219).columns),
        (19, &["weapon1"][..])
    );
    assert_eq!(of(2, 234).columns, &["weapon", "weapon1"][..]);
    assert_eq!(skin_of(&schema, &root, 4, 1).unwrap(), None);
    let pick = |row| row_pick("ITEM", &schema, &root, &list("items"), row, false).unwrap();
    assert!(pick(3).unwrap_err().contains("no skin number"));
    // The skins' Model fields count for no weapon's catalog.
    let count = |group| uses("ITEM", &schema, &root, &list("items"), false, &group);
    assert_eq!(
        count(Group::Held(r"Item\01.ITM".into())),
        BTreeMap::from([(5, 1)])
    );

    let skins = |rows: &[(i32, i32)]| {
        Tables(
            rows.iter()
                .map(|&(skin, ty)| vec![("skin", Int(skin)), ("type", Int(ty))])
                .collect(),
        )
    };
    let (schema, root) = doc(vec![("records", skins(&[(263, 2), (263, 1), (263, 1)]))]);
    assert_eq!(skin_row(&schema, &root, 263, 1).unwrap(), Some(1));
    assert_eq!(skin_row(&schema, &root, 263, 19).unwrap(), None);
}

/// A skin's model goes into its row's column as one undo step; a skin with no row gets one, the other faction's model 0.
#[test]
fn a_skin_model_is_written_to_its_row_or_a_new_one() {
    use crate::sdata::ep8_file::Ep8Format;
    use crate::tables::legacy_layout::{LAYOUT, store};
    use crate::tables::text::CodePage;

    let mut bytes = vec![0u8; 128];
    let columns = ["skin", "type", "weapon", "weapon1"];
    bytes.extend((columns.len() as u32).to_le_bytes());
    for c in columns {
        bytes.push(c.len() as u8);
        bytes.extend(c.encode_utf16().flat_map(u16::to_le_bytes));
    }
    let rows: [[i64; 4]; 2] = [[2, 1, 10, 11], [3, 1, 12, 13]];
    bytes.extend((rows.len() as u32).to_le_bytes());
    bytes.extend(rows.iter().flatten().flat_map(|v| v.to_le_bytes()));
    let store = store().unwrap();
    let (format, _) = Ep8Format::of_name("DBWeaponSkinData.SData", CodePage::default()).unwrap();
    let opened = format.open(&bytes, None, LAYOUT, &store).unwrap();
    let doc = TableDocument::decode(&opened, &store).unwrap();
    let mut session = Session::of(doc, CodePage::default());
    let cells = |s: &Session, row: usize| {
        let at = &tables(&s.doc.schema, &s.doc.root, "records").unwrap()[row];
        columns.map(|c| int(&s.doc.schema, at, c).unwrap())
    };

    assert_eq!(
        set_skin_model(&mut session, 3, 1, "weapon1", 40).unwrap(),
        1
    );
    assert_eq!(cells(&session, 1), [3, 1, 12, 40]);
    assert_eq!(set_skin_model(&mut session, 3, 19, "weapon", 7).unwrap(), 2);
    assert_eq!(cells(&session, 2), [3, 19, 7, 0]);
    assert!(set_skin_model(&mut session, 3, 1, "type", 7).is_err());
    assert!(
        session.validate().iter().all(|i| i.severity != "error"),
        "{:?}",
        session.validate()
    );
    // Each write is one undo step.
    session.undo().unwrap();
    assert_eq!(
        tables(&session.doc.schema, &session.doc.root, "records")
            .unwrap()
            .len(),
        2
    );
    session.undo().unwrap();
    assert_eq!(cells(&session, 1), [3, 1, 12, 13]);
}
