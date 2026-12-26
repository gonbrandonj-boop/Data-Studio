//! Crafted rows of an old client's tables, and the files the client draws for each.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::Arc;

use super::*;
use crate::fb::{Value, Vector};
use crate::sdata::fields::{new_row, object_of, put_text, set, set_bytes, set_int};
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::{LayoutStore, raw_file};

fn store() -> LayoutStore {
    legacy_layout::store().unwrap()
}

/// A table of the built-in layout: `root` holding the list `list` of `object` rows, each its integer and byte fields.
fn table(
    schema_id: [u8; 4],
    root: &str,
    list: &str,
    object: &str,
    rows: &[Vec<(&str, u64)>],
    bytes: &[Vec<(&str, Vec<u8>)>],
) -> TableDocument {
    let store = store();
    let schema = store.get(LAYOUT).unwrap();
    let object = object_of(&schema, object).unwrap();
    let mut made = Vec::new();
    for (i, fields) in rows.iter().enumerate() {
        let mut row = new_row(&schema, object).unwrap();
        for (name, value) in fields {
            set_int(&schema, &mut row, name, *value).unwrap();
        }
        for (name, value) in bytes.get(i).into_iter().flatten() {
            set_bytes(&schema, &mut row, name, value).unwrap();
        }
        made.push(row);
    }
    let mut top = new_row(&schema, object_of(&schema, root).unwrap()).unwrap();
    set(&schema, &mut top, list, Value::Vector(Vector::Tables(made))).unwrap();
    TableDocument::from_root(schema_id, LAYOUT, &store, top).unwrap()
}

/// Item.SData's rows: (type, id, model, family, first job), each with its 134-byte fixed record from `fixed`.
fn items(rows: &[(u8, u8, u8, u8, usize)], fixed: impl Fn(usize) -> Vec<u8>) -> TableDocument {
    let fields: Vec<_> = rows
        .iter()
        .map(|&(t, id, model, family, _)| {
            vec![
                ("key", (u64::from(t) << 8) | u64::from(id)),
                ("model", model.into()),
                ("family", family.into()),
            ]
        })
        .collect();
    let bytes: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, &(.., job))| {
            let mut jobs = vec![0u8; 6];
            jobs[job] = 1;
            vec![("jobs", jobs), ("fixed_record", fixed(i))]
        })
        .collect();
    table(*b"ITEM", "ItemTable", "items", "Item", &fields, &bytes)
}

/// Monster.SData's rows: (model, level).
fn monsters(rows: &[(u16, u16)]) -> TableDocument {
    let fields: Vec<_> = rows
        .iter()
        .map(|&(model, level)| vec![("model", model.into()), ("level", level.into())])
        .collect();
    table(
        *b"MONS",
        "MonsterTable",
        "monsters",
        "Monster",
        &fields,
        &[],
    )
}

fn names(out: &mut Vec<u8>, list: &[&str]) {
    out.extend((list.len() as u32).to_le_bytes());
    for name in list {
        put_text(out, name.as_bytes());
    }
}

/// An `.ITM` weapon list: its meshes, its textures and its entries (mesh, texture, alpha).
fn itm(meshes: &[&str], textures: &[&str], entries: &[(i32, i32, u32)]) -> Vec<u8> {
    let mut out = b"ITM".to_vec();
    names(&mut out, meshes);
    names(&mut out, textures);
    out.extend((entries.len() as u32).to_le_bytes());
    for &(mesh, texture, alpha) in entries {
        for v in [mesh as u32, texture as u32, 0, 0, 0, alpha] {
            out.extend(v.to_le_bytes());
        }
    }
    out
}

/// An `.MLT` body part list, as [`itm`].
fn mlt(meshes: &[&str], textures: &[&str], entries: &[(i32, i32, u32)]) -> Vec<u8> {
    let mut out = b"ML2".to_vec();
    names(&mut out, meshes);
    names(&mut out, textures);
    out.extend((entries.len() as u32).to_le_bytes());
    for &(mesh, texture, alpha) in entries {
        for v in [mesh as u32, texture as u32, alpha] {
            out.extend(v.to_le_bytes());
        }
    }
    out
}

/// A `.MON` record: its nine clips and its parts (mesh, texture).
type MonRecord<'a> = ([&'a str; 9], &'a [(&'a str, &'a str)]);

/// A `.MON` model list (MO2): each record's nine clips and its parts (mesh, texture), render byte 255.
fn mon(records: &[MonRecord<'_>]) -> Vec<u8> {
    let mut out = b"MO2".to_vec();
    out.extend((records.len() as u32).to_le_bytes());
    for (clips, parts) in records {
        put_text(&mut out, b"label");
        out.push(255);
        for clip in clips {
            put_text(&mut out, clip.as_bytes());
        }
        for _ in 0..8 {
            put_text(&mut out, b"");
        }
        out.extend((parts.len() as u32).to_le_bytes());
        for (mesh, texture) in *parts {
            put_text(&mut out, mesh.as_bytes());
            put_text(&mut out, texture.as_bytes());
        }
        out.extend([0u8; 8]);
    }
    out
}

/// A character file read as the client reads it, through the built-in layout.
fn raw(extension: &str, bytes: &[u8]) -> TableDocument {
    let store = store();
    let schema = raw_file::schema_of(extension).unwrap();
    let opened = raw_file::open(schema, bytes, LAYOUT, &store).unwrap();
    TableDocument::decode(&opened, &store).unwrap()
}

/// A client holding `files`; each read is counted by its path.
struct Client {
    files: HashMap<String, Arc<TableDocument>>,
    read: Vec<String>,
}

impl Client {
    fn new(files: Vec<(impl Into<String>, TableDocument)>) -> Self {
        Self {
            files: files
                .into_iter()
                .map(|(p, d)| (p.into(), Arc::new(d)))
                .collect(),
            read: Vec::new(),
        }
    }

    fn drawn(&mut self, wanted: &Wanted) -> std::result::Result<Drawn, String> {
        let (files, read) = (&self.files, &mut self.read);
        drawn(wanted, &mut |path: &str| {
            read.push(path.to_owned());
            Ok(files.get(path).cloned())
        })
    }
}

const WALK: [&str; 9] = ["w.ANI", "r.ANI", "", "", "", "", "i.ANI", "", ""];

fn items_list() -> Vec<Step> {
    vec![Step::Field("items".to_owned())]
}

fn wanted_of(
    doc: &TableDocument,
    list: &[Step],
    row: usize,
) -> std::result::Result<Wanted, String> {
    own_of(doc, "", list, row)
}

/// What row `row` of `list` of `doc`, the client's file at `path`, asks for.
fn own_of(
    doc: &TableDocument,
    path: &str,
    list: &[Step],
    row: usize,
) -> std::result::Result<Wanted, String> {
    let id = std::str::from_utf8(&doc.schema_id).unwrap();
    wanted(id, path, &doc.schema, &doc.root, list, row)
}

#[test]
fn a_weapon_row_draws_its_item_table_records_3do_with_that_records_texture() {
    // Langschwert's shape: type 1, model 1 (the second record of Item\01.ITM).
    let doc = items(&[(1, 1, 1, 2, 0)], |_| vec![0; 134]);
    let wanted = wanted_of(&doc, &items_list(), 0).unwrap();
    assert_eq!(
        wanted,
        Wanted::Weapon {
            table: r"Item\01.ITM".to_owned(),
            record: 1
        }
    );
    let table = itm(
        &["a.3DO", "sword.3DO"],
        &["sword.dds"],
        &[(0, -1, 0), (1, 0, 1)],
    );
    let mut client = Client::new(vec![(r"Item\01.ITM", raw("itm", &table))]);
    let drawn = client.drawn(&wanted).unwrap();
    assert_eq!(
        drawn.parts,
        [Part {
            mesh: r"Item\3DO\sword.3DO".to_owned(),
            reader: Reader::Item,
            texture: Some(r"Item\DDS\sword.dds".to_owned()),
            alpha: 1,
            hold: None,
        }]
    );
    assert!(!drawn.textures_needed && drawn.needed.is_empty());
    assert_eq!(client.read, [r"Item\01.ITM"]);
}

#[test]
fn a_shield_and_a_weapon_type_past_37_take_the_category_table() {
    // 45 is a one-handed sword's category 1 (NormalizeCharacterItemType), 69 a shield's 19.
    let doc = items(&[(45, 1, 0, 2, 0), (69, 1, 0, 2, 0)], |_| vec![0; 134]);
    let tables: Vec<_> = (0..2)
        .map(|row| match wanted_of(&doc, &items_list(), row).unwrap() {
            Wanted::Weapon { table, .. } => table,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(tables, [r"Item\01.ITM", r"Item\19.ITM"]);
}

#[test]
fn an_armour_row_draws_its_body_part_list_row_for_the_first_class_that_may_wear_it() {
    // Type 17, upper armour; family 0 (Human), the Fighter's job: humf_upper.MLT under Character\Human.
    let doc = items(&[(17, 4, 2, 0, 0)], |_| vec![0; 134]);
    let wanted = wanted_of(&doc, &items_list(), 0).unwrap();
    let list = mlt(
        &["up0.3DC", "up2.3DC"],
        &["up2.dds"],
        &[(0, -1, 0), (0, -1, 0), (1, 0, 2)],
    );
    let mut client = Client::new(vec![(r"Character\Human\humf_upper.MLT", raw("mlt", &list))]);
    let drawn = client.drawn(&wanted).unwrap();
    assert_eq!(
        drawn.parts,
        [Part {
            mesh: r"Character\Human\3DC\up2.3DC".to_owned(),
            reader: Reader::Character,
            texture: Some(r"Character\Human\DDS\up2.dds".to_owned()),
            alpha: 2,
            hold: None,
        }]
    );
    // On a whole body, whose other lists this client lacks (each left out), moved by its action list, which it
    // lacks too: said so.
    assert!(drawn.worn && drawn.optional.is_empty());
    assert!(
        drawn
            .notes
            .iter()
            .any(|n| n.contains(r"Character\Human\humf_action.alt")),
        "{:?}",
        drawn.notes
    );
}

#[test]
fn a_monster_row_draws_every_part_of_its_monster_mon_record_and_needs_its_clips() {
    let doc = monsters(&[(0, 1), (1, 30)]);
    let list = [Step::Field("monsters".to_owned())];
    let wanted = wanted_of(&doc, &list, 1).unwrap();
    let catalog = mon(&[
        (WALK, &[("x.3DC", "x.dds")]),
        (
            WALK,
            &[("body.3DC", "mob.dds"), ("", ""), ("head.3DC", "mob.dds")],
        ),
    ]);
    let mut client = Client::new(vec![(r"Monster\Monster.MON", raw("mon", &catalog))]);
    let drawn = client.drawn(&wanted).unwrap();
    let meshes: Vec<_> = drawn
        .parts
        .iter()
        .map(|p| (p.mesh.as_str(), p.texture.as_deref(), p.reader))
        .collect();
    assert_eq!(
        meshes,
        [
            (
                r"Monster\3DC\body.3DC",
                Some(r"Monster\DDS\mob.dds"),
                Reader::Character
            ),
            (
                r"Monster\3DC\head.3DC",
                Some(r"Monster\DDS\mob.dds"),
                Reader::Character
            ),
        ]
    );
    assert_eq!(
        drawn.needed,
        [
            r"Monster\ANI\w.ANI",
            r"Monster\ANI\r.ANI",
            r"Monster\ANI\i.ANI"
        ]
    );
    assert!(drawn.textures_needed);
}

#[test]
fn an_npcquest_npc_draws_its_portrait_models_record_of_npc_mon_and_55_draws_none() {
    // `ReadNpc` and `DecodeNpcActorDefinitions` read one number.
    let doc = table(
        *b"NPCQ",
        "NpcQuestTable",
        "npcs",
        "Npc",
        &[vec![("model", 1)], vec![("model", 55)]],
        &[],
    );
    let list = [Step::Field("npcs".to_owned())];
    let wanted = wanted_of(&doc, &list, 0).unwrap();
    let catalog = mon(&[
        (WALK, &[("x.3DC", "x.dds")]),
        (WALK, &[("npc.3DC", "npc.dds")]),
    ]);
    let mut client = Client::new(vec![(NPC_MODELS, raw("mon", &catalog))]);
    let drawn = client.drawn(&wanted).unwrap();
    let meshes: Vec<_> = drawn.parts.iter().map(|p| p.mesh.as_str()).collect();
    assert_eq!(meshes, [r"Npc\3DC\npc.3DC"]);
    let none = wanted_of(&doc, &list, 1).unwrap_err();
    assert!(none.contains("55"), "{none}");
}

#[test]
fn a_wing_item_draws_its_monster_templates_record_from_the_clients_own_wing_folder() {
    // Type 121, its fixed record naming monster 1, whose level 1000 makes it a wing: Character\Wing\Wing.MON, also for
    // Episode 8's type (Character\WingEp8 is the folder of Episode 8's wings).
    let doc = items(&[(121, 1, 0, 6, 0)], |_| {
        let mut fixed = vec![0u8; 134];
        fixed[0] = 121;
        fixed[114..118].copy_from_slice(&1u32.to_le_bytes());
        fixed
    });
    let wanted = wanted_of(&doc, &items_list(), 0).unwrap();
    let catalog = mon(&[
        (WALK, &[]),
        ([""; 9], &[]),
        (
            ["", "", "", "", "", "", "fly.ANI", "", ""],
            &[("wing.3DC", "wing.dds")],
        ),
    ]);
    let mut client = Client::new(vec![
        (MONSTERS, monsters(&[(0, 1), (2, 1000)])),
        (r"Character\Wing\Wing.MON", raw("mon", &catalog)),
    ]);
    let drawn = client.drawn(&wanted).unwrap();
    assert_eq!(drawn.parts[0].mesh, r"Character\Wing\3DC\wing.3DC");
    assert_eq!(drawn.needed, [r"Character\Wing\ANI\fly.ANI"]);
    assert_eq!(
        client.read,
        [EP8_MONSTERS, MONSTERS, r"Character\Wing\Wing.MON"]
    );
}

#[test]
fn a_pet_item_draws_monster_template_4000_and_its_model() {
    // Type 120, model 1: template 4001.
    let doc = items(&[(120, 1, 1, 6, 0)], |_| vec![0; 134]);
    let wanted = wanted_of(&doc, &items_list(), 0).unwrap();
    let mut templates = vec![(0u16, 1u16); 4002];
    templates[4001] = (1, 1);
    let catalog = mon(&[
        (WALK, &[]),
        (
            ["", "", "", "", "", "", "i.ANI", "", ""],
            &[("pet.3DC", "pet.dds")],
        ),
    ]);
    // A client without Episode 8's table reads Monster.SData.
    let mut client = Client::new(vec![
        (MONSTERS, monsters(&templates)),
        (MONSTER_MODELS, raw("mon", &catalog)),
    ]);
    let drawn = client.drawn(&wanted).unwrap();
    assert_eq!(drawn.parts[0].mesh, r"Monster\3DC\pet.3DC");
    assert_eq!(client.read, [EP8_MONSTERS, MONSTERS, MONSTER_MODELS]);
    // An Episode 8 client reads BinarySData\DBMonsterData.SData, though an older Monster.SData lies beside it:
    // here the old one's template 4001 is record 0, which has no geometry.
    let mut old = templates.clone();
    old[4001] = (0, 1);
    let mut ep8 = Client::new(vec![
        (MONSTERS, monsters(&old)),
        (EP8_MONSTERS, monsters(&templates)),
        (MONSTER_MODELS, raw("mon", &catalog)),
    ]);
    assert_eq!(ep8.drawn(&wanted).unwrap().parts, drawn.parts);
    assert_eq!(ep8.read, [EP8_MONSTERS, MONSTER_MODELS]);
}

#[test]
fn a_row_the_client_draws_nothing_for_says_why() {
    let doc = items(
        &[
            (22, 1, 0, 6, 0),
            (1, 1, 7, 6, 0),
            (150, 1, 0, 6, 0),
            (17, 1, 1, 0, 0),
        ],
        |_| vec![0; 134],
    );
    // A ring has no model of its own.
    let ring = wanted_of(&doc, &items_list(), 0).unwrap_err();
    assert!(ring.contains("no model of its own"), "{ring}");
    // A weapon table the client does not hold, then a record past it.
    let weapon = wanted_of(&doc, &items_list(), 1).unwrap();
    let mut empty = Client::new(Vec::<(String, TableDocument)>::new());
    let missing = empty.drawn(&weapon).unwrap_err();
    assert!(
        missing.contains(r"Item\01.ITM") && missing.contains("not in this client"),
        "{missing}"
    );
    let table = itm(&["sword.3DO"], &[], &[(0, -1, 0)]);
    let mut client = Client::new(vec![(r"Item\01.ITM", raw("itm", &table))]);
    let past = client.drawn(&weapon).unwrap_err();
    assert!(past.contains("model 7"), "{past}");
    // A costume is worn on a whole body: not drawn here, in words.
    let costume = wanted_of(&doc, &items_list(), 2).unwrap();
    let words = client.drawn(&costume).unwrap_err();
    assert!(words.contains("costume"), "{words}");
    // An armour row whose body part list has no such row.
    let upper = wanted_of(&doc, &items_list(), 3).unwrap();
    let list = mlt(&["up0.3DC"], &[], &[(0, -1, 0)]);
    let mut body = Client::new(vec![(r"Character\Human\humf_upper.MLT", raw("mlt", &list))]);
    let none = body.drawn(&upper).unwrap_err();
    assert!(
        none.contains("humf_upper.MLT") && none.contains("model 1"),
        "{none}"
    );
}

#[test]
fn only_an_item_or_monster_row_is_drawn() {
    let doc = items(&[(1, 1, 0, 6, 0)], |_| vec![0; 134]);
    let other = wanted_of(&doc, &[Step::Field("other".to_owned())], 0).unwrap_err();
    assert!(
        other.contains("item, monster, NPC, costume, weapon skin and transformation"),
        "{other}"
    );
    let past = wanted_of(&doc, &items_list(), 5).unwrap_err();
    assert!(past.contains("row 5"), "{past}");
}

#[test]
fn an_item_rows_icon_is_a_cell_of_the_clients_own_interface_atlas() {
    use crate::tables::icons::{IconRule, atlas_path, row_icon};
    // Langschwert's shape: type 1, icon byte 6, the sixth cell of 01.dds, four to a row.
    let store = store();
    let schema = store.get(LAYOUT).unwrap();
    let object = object_of(&schema, "Item").unwrap();
    let mut row = new_row(&schema, object).unwrap();
    set_int(&schema, &mut row, "key", (1 << 8) | 1).unwrap();
    set_int(&schema, &mut row, "icon", 6).unwrap();
    let cell = row_icon(IconRule::Item, &schema, &row).unwrap();
    assert_eq!(
        (
            cell.file.as_str(),
            cell.columns,
            cell.rows,
            cell.column,
            cell.row
        ),
        ("01.dds", 4, 16, 1, 1)
    );
    assert_eq!(atlas_path(&cell.file), r"interface\icon\01.dds");
}

// ---- A row of the client's own .MON, .ITM, .MLT or .ALT, and the clips that move it --------------

/// An `.ALT` action list (AL3): each action's clip; a named one has its six numbers (zero).
fn alt(clips: &[&str]) -> Vec<u8> {
    let mut out = b"AL3".to_vec();
    out.extend((clips.len() as u32).to_le_bytes());
    for clip in clips {
        put_text(&mut out, clip.as_bytes());
        if !clip.is_empty() {
            out.extend([0u8; 24]);
        }
    }
    out
}

fn list_of(name: &str) -> Vec<Step> {
    vec![Step::Field(name.to_owned())]
}

/// The drawn files and kind of an own row; panics for any other.
fn own(wanted: &Wanted) -> (&Drawn, &'static str) {
    match wanted {
        Wanted::Own { drawn, kind, .. } => (drawn, *kind),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_mon_row_draws_its_own_parts_moved_by_its_clips_idle_first() {
    let catalog = raw(
        "mon",
        &mon(&[
            (WALK, &[("x.3DC", "x.dds")]),
            (WALK, &[("body.3DC", "mob.dds"), ("head.3DC", "mob.dds")]),
        ]),
    );
    // Episode 8's paths start with data\: the client's lookup takes both.
    for path in [r"Monster\Monster.MON", r"data\Monster\Monster.MON"] {
        let wanted = own_of(&catalog, path, &list_of("records"), 1).unwrap();
        let (files, kind) = own(&wanted);
        assert_eq!(kind, "monster");
        let meshes: Vec<_> = files.parts.iter().map(|p| p.mesh.as_str()).collect();
        assert_eq!(meshes, [r"Monster\3DC\body.3DC", r"Monster\3DC\head.3DC"]);
        assert_eq!(
            files.clips,
            [
                r"Monster\ANI\i.ANI",
                r"Monster\ANI\w.ANI",
                r"Monster\ANI\r.ANI"
            ]
        );
        assert_eq!(files.needed.len(), 3);
        assert!(files.textures_needed && !files.worn);
        // Nothing else is read: the row names its files itself.
        let mut client = Client::new(Vec::<(String, TableDocument)>::new());
        assert_eq!(client.drawn(&wanted).unwrap(), *files);
        assert!(client.read.is_empty());
    }
}

#[test]
fn an_itm_row_draws_its_own_3do_held_and_unmoved() {
    let table = raw(
        "itm",
        &itm(
            &["a.3DO", "sword.3DO"],
            &["sword.dds"],
            &[(0, -1, 0), (1, 0, 1)],
        ),
    );
    let wanted = own_of(&table, r"Item\01.ITM", &list_of("entries"), 1).unwrap();
    let (files, kind) = own(&wanted);
    assert_eq!(kind, "held");
    assert_eq!(
        files.parts,
        [Part {
            mesh: r"Item\3DO\sword.3DO".to_owned(),
            reader: Reader::Item,
            texture: Some(r"Item\DDS\sword.dds".to_owned()),
            alpha: 1,
            hold: None,
        }]
    );
    assert!(files.clips.is_empty() && !files.textures_needed);
}

#[test]
fn an_mlt_row_is_moved_by_the_clips_of_its_bodys_action_list() {
    let list = raw(
        "mlt",
        &mlt(
            &["up0.3DC", "up2.3DC"],
            &["up2.dds"],
            &[(0, -1, 0), (0, -1, 0), (1, 0, 2)],
        ),
    );
    let path = r"Character\Human\humf_upper.MLT";
    let wanted = own_of(&list, path, &list_of("entries"), 2).unwrap();
    // The studio's own look of such a row, on the body the list is of, which is not picked.
    let Wanted::Look {
        look: ItemLook::Armour { part: 0, model: 2 },
        body,
        bodies: None,
    } = wanted
    else {
        panic!("{wanted:?}")
    };
    assert_eq!(body.profile().unwrap(), ("Human", "humf"));
    // The body's actions: `<stem>_action.alt` beside it, each named clip once, in order.
    let actions = raw("alt", &alt(&["idle.ANI", "", "walk.ANI", "IDLE.ani"]));
    let mut client = Client::new(vec![
        (path, list.clone()),
        (r"Character\Human\humf_action.alt", actions),
    ]);
    let drawn = client.drawn(&wanted).unwrap();
    assert!(drawn.worn);
    assert_eq!(drawn.parts[0].mesh, r"Character\Human\3DC\up2.3DC");
    assert_eq!(
        drawn.parts[0].texture.as_deref(),
        Some(r"Character\Human\DDS\up2.dds")
    );
    assert_eq!(
        drawn.clips,
        [
            r"Character\Human\ANI\idle.ANI",
            r"Character\Human\ANI\walk.ANI"
        ]
    );
    assert!(drawn.needed.is_empty());
    assert_eq!(
        client.read.last().unwrap(),
        r"Character\Human\humf_action.alt"
    );
    // Without its action list the part is drawn as stored, and the note names the list.
    let mut bare = Client::new(vec![(path, list.clone())]);
    let drawn = bare.drawn(&wanted).unwrap();
    assert!(drawn.clips.is_empty());
    // The game draws no body without it: said so.
    assert!(
        drawn
            .notes
            .iter()
            .any(|n| n.contains(r"Character\Human\humf_action.alt")
                && n.contains("the game draws no body without it")),
        "{:?}",
        drawn.notes
    );
    // A list no body names says so.
    let e = own_of(&list, r"Character\Human\other.MLT", &list_of("entries"), 2).unwrap_err();
    assert!(e.contains("other.MLT"), "{e}");
    // A row without a mesh draws nothing, in words.
    let past = own_of(&list, path, &list_of("entries"), 5).unwrap();
    let e = bare.drawn(&past).unwrap_err();
    assert!(e.contains("humf_upper.MLT has no mesh for model 5"), "{e}");
}

#[test]
fn an_alt_row_is_its_clip_and_an_empty_action_says_why() {
    let actions = raw("alt", &alt(&["idle.ANI", ""]));
    let path = r"Character\Human\humf_action.alt";
    let wanted = own_of(&actions, path, &list_of("actions"), 0).unwrap();
    let (files, kind) = own(&wanted);
    assert_eq!(kind, "clip");
    assert!(files.parts.is_empty());
    assert_eq!(files.clips, [r"Character\Human\ANI\idle.ANI"]);
    let e = own_of(&actions, path, &list_of("actions"), 1).unwrap_err();
    assert!(e.contains("does not have this action"), "{e}");
}

#[test]
fn an_item_tables_armour_and_monster_rows_move_too() {
    // Armour: the first body's upper part, moved by humf_action.alt.
    let doc = items(&[(17, 4, 2, 0, 0)], |_| vec![0; 134]);
    let wanted = wanted_of(&doc, &items_list(), 0).unwrap();
    let list = mlt(
        &["up0.3DC", "up2.3DC"],
        &["up2.dds"],
        &[(0, -1, 0), (0, -1, 0), (1, 0, 2)],
    );
    let mut client = Client::new(vec![
        (r"Character\Human\humf_upper.MLT", raw("mlt", &list)),
        (
            r"Character\Human\humf_action.alt",
            raw("alt", &alt(&["idle.ANI"])),
        ),
    ]);
    let drawn = client.drawn(&wanted).unwrap();
    assert!(drawn.worn);
    assert_eq!(drawn.clips, [r"Character\Human\ANI\idle.ANI"]);
    // A monster: its record's clips, the idle one first.
    let doc = monsters(&[(0, 1)]);
    let wanted = wanted_of(&doc, &[Step::Field("monsters".to_owned())], 0).unwrap();
    let catalog = mon(&[(WALK, &[("x.3DC", "x.dds")])]);
    let mut client = Client::new(vec![(MONSTER_MODELS, raw("mon", &catalog))]);
    let drawn = client.drawn(&wanted).unwrap();
    assert!(!drawn.worn);
    assert_eq!(
        drawn.clips,
        [
            r"Monster\ANI\i.ANI",
            r"Monster\ANI\w.ANI",
            r"Monster\ANI\r.ANI"
        ]
    );
}

#[test]
fn an_npc_record_plays_only_the_clips_its_loader_keeps_and_a_hair_row_is_hair() {
    // An NPC loads its attack 2, idle 6 and fidget 8; every named clip must be there.
    let clips = ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8"].map(|c| format!("{c}.ANI"));
    let named: [&str; 9] = std::array::from_fn(|i| clips[i].as_str());
    let catalog = raw("mon", &mon(&[(named, &[("npc.3DC", "npc.dds")])]));
    let wanted = own_of(&catalog, r"Npc\Npc.MON", &list_of("records"), 0).unwrap();
    let (files, _) = own(&wanted);
    assert_eq!(
        files.clips,
        [r"Npc\ANI\a6.ANI", r"Npc\ANI\a2.ANI", r"Npc\ANI\a8.ANI"]
    );
    assert_eq!(files.needed.len(), 9);
    // A hair row is hair, as the studio's own hair look is.
    let list = raw("mlt", &mlt(&["hair0.3DC"], &[], &[(0, -1, 0)]));
    let wanted = own_of(
        &list,
        r"Character\Human\humf_hair.MLT",
        &list_of("entries"),
        0,
    )
    .unwrap();
    assert!(
        matches!(
            wanted,
            Wanted::Look {
                look: ItemLook::Hair { model: 0 },
                ..
            }
        ),
        "{wanted:?}"
    );
}

// ---- Armour, costumes and cloaks on a whole character ----------------

/// A body's part lists under `Character\<folder>`, each row `n` naming `<part><n>.3DC` with `<part><n>.dds` and alpha
/// `n`, and its action list; all but the lists in `without`.
fn body_lists(folder: &str, stem: &str, without: &[&str]) -> Vec<(String, TableDocument)> {
    let mut out = Vec::new();
    for part in ["upper", "hand", "lower", "foot", "face", "helmet", "hair"] {
        if without.contains(&part) {
            continue;
        }
        let names = |end: &str| {
            (0..3)
                .map(|n| format!("{part}{n}.{end}"))
                .collect::<Vec<_>>()
        };
        let (meshes, textures) = (names("3DC"), names("dds"));
        let list = mlt(
            &meshes.iter().map(String::as_str).collect::<Vec<_>>(),
            &textures.iter().map(String::as_str).collect::<Vec<_>>(),
            &[(0, 0, 0), (1, 1, 1), (2, 2, 2)],
        );
        let path = format!(r"Character\{folder}\{stem}_{part}.MLT");
        out.push((path, raw("mlt", &list)));
    }
    let actions = raw("alt", &alt(&["idle.ANI", "walk.ANI"]));
    out.push((format!(r"Character\{folder}\{stem}_action.alt"), actions));
    out
}

/// The meshes `drawn` draws, without their folder.
fn meshes(drawn: &Drawn) -> Vec<&str> {
    let parts = drawn.parts.iter();
    parts
        .map(|p| p.mesh.rsplit('\\').next().unwrap_or_default())
        .collect()
}

#[test]
fn an_armour_row_is_drawn_on_a_whole_character_and_may_be_worn_by_its_classes() {
    // Type 17, upper armour, model 2; family 0 (Human), the Fighter's job: humf's body.
    let doc = items(&[(17, 4, 2, 0, 0), (16, 5, 1, 0, 0)], |_| vec![0; 134]);
    let wanted = wanted_of(&doc, &items_list(), 0).unwrap();
    // The bodies that may wear it (`Body::may_wear`): a Human Fighter, man or woman.
    let Wanted::Look {
        bodies: Some(bodies),
        ..
    } = &wanted
    else {
        panic!("{wanted:?}")
    };
    let fighter = |sex| Body {
        race: 0,
        job: 0,
        sex,
    };
    assert_eq!(*bodies, [fighter(0), fighter(1)]);
    let mut client = Client::new(body_lists("Human", "humf", &[]));
    let drawn = client.drawn(&wanted).unwrap();
    // Row 0 of every other part and face 0, with the hair, as the game loads them.
    assert_eq!(
        meshes(&drawn),
        [
            "upper2.3DC",
            "hand0.3DC",
            "lower0.3DC",
            "foot0.3DC",
            "face0.3DC",
            "hair0.3DC"
        ]
    );
    assert_eq!(drawn.parts[0].mesh, r"Character\Human\3DC\upper2.3DC");
    assert_eq!(
        drawn.parts[0].texture.as_deref(),
        Some(r"Character\Human\DDS\upper2.dds")
    );
    assert_eq!(drawn.parts[0].alpha, 2);
    // Only the item's own part refuses the row when it is missing.
    assert_eq!(drawn.optional, [1, 2, 3, 4, 5]);
    assert!(drawn.worn && !drawn.textures_needed);
    assert_eq!(
        drawn.clips,
        [
            r"Character\Human\ANI\idle.ANI",
            r"Character\Human\ANI\walk.ANI"
        ]
    );
    // Headgear hides the hair.
    let helmet = wanted_of(&doc, &items_list(), 1).unwrap();
    let drawn = client.drawn(&helmet).unwrap();
    assert_eq!(
        meshes(&drawn),
        [
            "upper0.3DC",
            "hand0.3DC",
            "lower0.3DC",
            "foot0.3DC",
            "face0.3DC",
            "helmet1.3DC"
        ]
    );
    assert_eq!(drawn.optional, [0, 1, 2, 3, 4]);
}

#[test]
fn a_part_list_the_client_lacks_is_left_out_and_the_items_own_refuses_it() {
    // Upper armour, then boots (type 21), on humf's body without its boots list.
    let doc = items(&[(17, 4, 2, 0, 0), (21, 5, 1, 0, 0)], |_| vec![0; 134]);
    let mut client = Client::new(body_lists("Human", "humf", &["foot"]));
    let upper = wanted_of(&doc, &items_list(), 0).unwrap();
    let drawn = client.drawn(&upper).unwrap();
    assert_eq!(
        meshes(&drawn),
        [
            "upper2.3DC",
            "hand0.3DC",
            "lower0.3DC",
            "face0.3DC",
            "hair0.3DC"
        ]
    );
    let boots = wanted_of(&doc, &items_list(), 1).unwrap();
    let e = client.drawn(&boots).unwrap_err();
    assert!(e.contains("humf_foot.MLT has no mesh for model 1"), "{e}");
}

#[test]
fn a_costume_row_draws_its_six_parts_from_the_table_its_client_reads() {
    // Type 150, model 7: its DualLayerClothes record names the six rows, the helmet's for the head, and no hair.
    let doc = items(&[(150, 1, 7, 0, 0), (150, 2, 9, 0, 0)], |_| vec![0; 134]);
    let clothes = |index: u64, rows: [u16; 6]| {
        let parts: Vec<u8> = rows.iter().flat_map(|r| r.to_le_bytes()).collect();
        let fields = [vec![("index", index)]];
        let bytes = [vec![("parts", parts)]];
        table(
            *b"DLCL",
            "DualLayerClothesTable",
            "records",
            "DualLayerClothes",
            &fields,
            &bytes,
        )
    };
    let mut files = body_lists("Human", "humf", &[]);
    files.push((COSTUMES.to_owned(), clothes(7, [1, 2, 0, 1, 2, 1])));
    let costume = wanted_of(&doc, &items_list(), 0).unwrap();
    let mut client = Client::new(files.clone());
    let drawn = client.drawn(&costume).unwrap();
    assert_eq!(
        meshes(&drawn),
        [
            "upper1.3DC",
            "hand2.3DC",
            "lower0.3DC",
            "foot1.3DC",
            "face2.3DC",
            "helmet1.3DC"
        ]
    );
    assert_eq!(drawn.optional, [0, 1, 2, 3, 4, 5]);
    assert_eq!(drawn.clips[0], r"Character\Human\ANI\idle.ANI");
    assert_eq!(client.read[..2], [EP8_COSTUMES, COSTUMES]);
    // Episode 8's client reads BinarySData\DBDualLayerClothesData.SData.
    files.push((EP8_COSTUMES.to_owned(), clothes(7, [0; 6])));
    let mut ep8 = Client::new(files);
    assert_eq!(meshes(&ep8.drawn(&costume).unwrap())[0], "upper0.3DC");
    assert!(!ep8.read.iter().any(|p| p == COSTUMES));
    // A costume without its record draws no body; a client without the table neither.
    let lost = wanted_of(&doc, &items_list(), 1).unwrap();
    let e = client.drawn(&lost).unwrap_err();
    assert!(e.contains("no record 9"), "{e}");
    let mut old = Client::new(body_lists("Human", "humf", &[]));
    let e = old.drawn(&costume).unwrap_err();
    assert!(e.contains(COSTUMES) && e.contains("costume"), "{e}");
}

/// A cloak profile (`.pc`): its cloth meshes, its control records (cloth mesh, texture, skinned mesh) and its skinned
/// meshes.
fn profile(base: &[&str], capes: &[[i32; 3]], fixed: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    let meshes = |out: &mut Vec<u8>, list: &[&str]| {
        out.extend((list.len() as u32).to_le_bytes());
        for (i, name) in list.iter().enumerate() {
            out.extend((i as u32).to_le_bytes());
            let mut record = name.as_bytes().to_vec();
            record.resize(0x80, 0);
            out.extend(record);
        }
    };
    meshes(&mut out, base);
    out.extend((capes.len() as u32).to_le_bytes());
    for [mesh, texture, skinned] in capes {
        let mut record = vec![0u8; 0x20C];
        record[..4].copy_from_slice(&mesh.to_le_bytes());
        record[4..8].copy_from_slice(&texture.to_le_bytes());
        record[12..16].copy_from_slice(&skinned.to_le_bytes());
        out.extend(record);
    }
    meshes(&mut out, fixed);
    out
}

#[test]
fn a_cloak_row_draws_on_the_bare_body_with_its_cloth_and_texture() {
    // Type 24, model 1: control record 1 of the body's first profile, 1_humf.pc.
    let doc = items(&[(24, 1, 1, 0, 0), (24, 2, 0, 0, 0)], |_| vec![0; 134]);
    let pc = profile(&["c0.3DC", "c1.3DC"], &[[0, 0, -1], [1, 2, 0]], &["s0.3DC"]);
    let mut textures = 3u32.to_le_bytes().to_vec();
    for name in ["a.dds", "b.dds", "red.dds"] {
        let mut record = name.as_bytes().to_vec();
        record.resize(0x100, 0);
        textures.extend(record);
    }
    let mut files = body_lists("Human", "humf", &[]);
    files.push((
        r"cloak\Character\Human\1_humf.pc".to_owned(),
        raw("pc", &pc),
    ));
    let list = (
        r"cloak\clothTexture\CLOTH_TEXTHRE_HU.CTL".to_owned(),
        raw("ctl", &textures),
    );
    files.push(list);
    let mut client = Client::new(files);
    let cloak = wanted_of(&doc, &items_list(), 0).unwrap();
    let drawn = client.drawn(&cloak).unwrap();
    assert_eq!(
        meshes(&drawn),
        [
            "upper0.3DC",
            "hand0.3DC",
            "lower0.3DC",
            "foot0.3DC",
            "face0.3DC",
            "hair0.3DC",
            "c1.3DC",
            "s0.3DC"
        ]
    );
    let (cloth, fixed) = (&drawn.parts[6], &drawn.parts[7]);
    assert_eq!(cloth.mesh, r"cloak\Character\Human\3DC\c1.3DC");
    assert_eq!(fixed.mesh, r"cloak\Character\Human\3DC\Static\s0.3DC");
    for part in [cloth, fixed] {
        assert_eq!(
            part.texture.as_deref(),
            Some(r"cloak\clothtexture\hu\red.dds")
        );
    }
    // The cloth by the client's cloth reader, the skinned mesh as a character's (`reader_of`).
    assert_eq!(
        (cloth.reader, fixed.reader),
        (Reader::Cloth, Reader::Character)
    );
    // The cloth is the item's own; the skinned mesh is left out when missing.
    assert_eq!(drawn.optional, [0, 1, 2, 3, 4, 5, 7]);
    // The game moves the cloth: shown as stored.
    assert!(drawn.clips.is_empty());
    assert!(
        drawn.notes.iter().any(|n| n.contains("moves the cloth")),
        "{:?}",
        drawn.notes
    );
    // Control record 0 has no skinned mesh.
    let plain = wanted_of(&doc, &items_list(), 1).unwrap();
    assert_eq!(meshes(&client.drawn(&plain).unwrap())[6..], ["c0.3DC"]);
}

#[test]
fn a_picked_body_draws_its_own_lists() {
    // Family 2 (Human and Elf): shown first on humf, and drawn on the Elf Archer's elmr when the page picks it.
    let doc = items(&[(17, 4, 1, 2, 0)], |_| vec![0; 134]);
    let mut wanted = wanted_of(&doc, &items_list(), 0).unwrap();
    let mut files = body_lists("Human", "humf", &[]);
    files.extend(body_lists("Elf", "elmr", &[]));
    let mut client = Client::new(files);
    assert_eq!(
        client.drawn(&wanted).unwrap().parts[0].mesh,
        r"Character\Human\3DC\upper1.3DC"
    );
    let Wanted::Look { body, .. } = &mut wanted else {
        panic!()
    };
    *body = Body {
        race: 1,
        job: 3,
        sex: 0,
    };
    assert_eq!(
        client.drawn(&wanted).unwrap().parts[0].mesh,
        r"Character\Elf\3DC\upper1.3DC"
    );
}

/// A weapon skin draws the model its DBWeaponSkinData row gives its faction on the weapon type it is made for; without
/// a row, or with model 0, the game draws the weapon's own and the skin nothing.
#[test]
fn a_weapon_skin_draws_its_rows_model_for_its_faction() {
    let skins = Arc::new(table(
        *b"WSKN",
        "WeaponSkinTable",
        "records",
        "WeaponSkin",
        &[
            vec![("skin", 7), ("type", 14), ("weapon", 152), ("weapon1", 165)],
            vec![("skin", 8), ("type", 14), ("weapon", 0), ("weapon1", 0)],
        ],
        &[],
    ));
    let record = |skin: u32| {
        let mut fixed = vec![0u8; 134];
        fixed[114..118].copy_from_slice(&skin.to_le_bytes());
        fixed
    };
    let list = [Step::Field("items".to_owned())];
    let rows = [
        (214, 1, 0, 5, 3),
        (214, 2, 0, 2, 3),
        (214, 3, 0, 6, 3),
        (214, 4, 0, 2, 3),
        (214, 5, 0, 2, 3),
    ];
    let doc = items(&rows, |i| record([7, 7, 7, 8, 9][i]));
    let mut asked = Vec::new();
    let mut tables = |path: &str| -> std::result::Result<Option<Arc<TableDocument>>, String> {
        asked.push(path.to_owned());
        Ok((path == WEAPON_SKINS).then(|| skins.clone()))
    };
    let mut draw = |row| {
        let want = wanted("ITEM", "Item.SData", &doc.schema, &doc.root, &list, row).unwrap();
        drawn(&want, &mut tables).unwrap_err()
    };
    // The record it finds is read from the weapon table, which this client lacks: the error names it.
    assert!(draw(0).contains(r"Item\14.ITM"), "Fury: 165");
    assert_eq!(
        wanted("ITEM", "Item.SData", &doc.schema, &doc.root, &list, 2).unwrap(),
        Wanted::Skin {
            table: r"Item\14.ITM".to_owned(),
            skin: Skin {
                skin: 7,
                weapon: 14,
                fury: false,
                both: true
            }
        }
    );
    assert!(draw(3).contains("model for weapon type 14 is 0"));
    assert!(draw(4).contains("no row of skin 9 for weapon type 14"));
    let sigil = items(&[(140, 2, 0, 0, 0)], |_| vec![0; 134]);
    assert_eq!(
        wanted("ITEM", "Item.SData", &sigil.schema, &sigil.root, &list, 0),
        Err(SIGIL_DRAWS_NONE.to_owned())
    );
    assert_eq!(skin_weapon(219), Some(19));
    assert_eq!(skin_weapon(221), None, "wings");
}

/// A body's lists, its action list one of `actions` rows, each named `a<row>.ANI` but those of `empty`.
fn armed(folder: &str, stem: &str, actions: usize, empty: &[usize]) -> Client {
    let names: Vec<String> = (0..actions)
        .map(|row| match empty.contains(&row) {
            true => String::new(),
            false => format!("a{row}.ANI"),
        })
        .collect();
    let mut files = body_lists(folder, stem, &[]);
    files.retain(|(path, _)| !path.ends_with("_action.alt"));
    let list = alt(&names.iter().map(String::as_str).collect::<Vec<_>>());
    files.push((
        format!(r"Character\{folder}\{stem}_action.alt"),
        raw("alt", &list),
    ));
    for table in ["01", "05", "09", "19"] {
        let models = itm(
            &["a.3DO", "held.3DO"],
            &["held.dds"],
            &[(0, -1, 0), (1, 0, 1)],
        );
        files.push((format!(r"Item\{table}.ITM"), raw("itm", &models)));
    }
    Client::new(files)
}

impl Client {
    fn held(&mut self, wanted: &Wanted, body: Body) -> std::result::Result<Drawn, String> {
        let files = &self.files;
        held_on(wanted, &body, &mut |path: &str| {
            Ok(files.get(path).cloned())
        })
    }
}

#[test]
fn a_weapon_of_a_type_the_game_draws_its_own_way_is_held_that_way() {
    let fighter = Body {
        race: 0,
        job: 0,
        sex: 0,
    };
    let of = |table: &str| Wanted::Weapon {
        table: format!(r"Item\{table}.ITM"),
        record: 1,
    };
    let clip = |row: usize| format!(r"Character\Human\ANI\a{row}.ANI");
    let second = |drawn: &Drawn| drawn.notes.iter().any(|n| n.contains("other hand"));
    // Type 9 is turned about in the hand, and stands in action 64.
    let mut client = armed("Human", "humf", 70, &[]);
    let blade = client.held(&of("09"), fighter).unwrap();
    let at = Hold {
        bone: 24,
        turned: true,
    };
    assert_eq!(blade.parts.last().unwrap().hold, Some(at));
    assert_eq!(blade.clips[0], clip(64));
    assert_eq!(blade.clips.len(), 5);
    assert!(!second(&blade));
    // Type 5 is the weapon hand's of a pair: the other hand's, which the game can draw too, is said and not drawn.
    let dual = client.held(&of("05"), fighter).unwrap();
    assert_eq!(dual.clips[0], clip(41));
    assert_eq!(meshes(&dual).last().copied(), Some("held.3DO"));
    let held = dual.parts.iter().filter(|p| p.hold.is_some()).count();
    assert_eq!(held, 1);
    assert!(second(&dual), "{:?}", dual.notes);
    assert!(!second(&client.held(&of("01"), fighter).unwrap()));
}

#[test]
fn a_weapon_is_held_at_its_bodys_hand_in_the_stance_of_its_type() {
    let sword = Wanted::Weapon {
        table: r"Item\01.ITM".to_owned(),
        record: 1,
    };
    let fighter = Body {
        race: 0,
        job: 0,
        sex: 0,
    };
    let drawn = armed("Human", "humf", 40, &[36])
        .held(&sword, fighter)
        .unwrap();
    // The bare body (row 0 of each part, face 0 and hair 0), every part of it left out when the client lacks it,
    // then the sword at the weapon hand's bone of a human man (24).
    assert_eq!(
        meshes(&drawn),
        [
            "upper0.3DC",
            "hand0.3DC",
            "lower0.3DC",
            "foot0.3DC",
            "face0.3DC",
            "hair0.3DC",
            "held.3DO"
        ]
    );
    assert_eq!(drawn.optional, [0, 1, 2, 3, 4, 5]);
    let holds: Vec<_> = drawn.parts.iter().map(|p| p.hold).collect();
    let at = Hold {
        bone: 24,
        turned: false,
    };
    assert_eq!(holds[..6], [None; 6]);
    assert_eq!(holds[6], Some(at));
    assert_eq!(drawn.parts[6].reader, Reader::Item);
    assert!(drawn.worn);
    // A one-handed sword stands ready in action 34 and attacks with 35 to 38; the empty 36 is no clip.
    let clip = |row: usize| format!(r"Character\Human\ANI\a{row}.ANI");
    assert_eq!(drawn.clips, [clip(34), clip(35), clip(37), clip(38)]);

    // A shield is on the shield arm (an elf woman's 14), standing in action 0: it has no attack of its own.
    let shield = Wanted::Weapon {
        table: r"Item\19.ITM".to_owned(),
        record: 1,
    };
    let ranger = Body {
        race: 1,
        job: 2,
        sex: 1,
    };
    let drawn = armed("Elf", "elwr", 2, &[]).held(&shield, ranger).unwrap();
    assert_eq!(drawn.parts.last().unwrap().hold.unwrap().bone, 14);
    assert_eq!(drawn.clips, [r"Character\Elf\ANI\a0.ANI"]);
}

#[test]
fn what_cannot_be_held_says_why() {
    let sword = Wanted::Weapon {
        table: r"Item\01.ITM".to_owned(),
        record: 1,
    };
    let fighter = Body::default();
    // The action the game stands in with a sword names no clip, or the list ends before it.
    for mut client in [
        armed("Human", "humf", 40, &[34]),
        armed("Human", "humf", 30, &[]),
    ] {
        let why = client.held(&sword, fighter).unwrap_err();
        assert!(
            why.contains("action 34") && why.contains("names no clip"),
            "{why}"
        );
    }
    // A client without the body's action list.
    let mut bare = armed("Human", "humf", 40, &[]);
    bare.files.retain(|path, _| !path.ends_with("_action.alt"));
    let why = bare.held(&sword, fighter).unwrap_err();
    assert!(why.contains(r"Character\Human\humf_action.alt"), "{why}");
    // A record the weapon table lacks is the weapon's own refusal.
    let missing = Wanted::Weapon {
        table: r"Item\01.ITM".to_owned(),
        record: 9,
    };
    assert!(
        armed("Human", "humf", 40, &[])
            .held(&missing, fighter)
            .is_err()
    );
    // Only a weapon or a shield is held.
    let armour = Wanted::Look {
        look: ItemLook::Armour { part: 0, model: 1 },
        body: fighter,
        bodies: None,
    };
    assert_eq!(
        armed("Human", "humf", 40, &[]).held(&armour, fighter),
        Err(ONLY_HELD.to_owned())
    );
}
