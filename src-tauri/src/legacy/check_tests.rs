//! Check client on small clients made here, one test for each flag, and the tool
//! leftovers kept by Rebuild and Build byte for byte.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::AtomicBool;

use studio_formats::crypto::sha256;
use studio_formats::sah::Sah;

use super::build_tests::{entries, extracted, files, folder_plan, ran};
use super::check::{ClientCheck, Flag, check, names};
use super::route::tests::{Folders, client_of, entry};
use super::tests::{Saf, client, folder, listing, state};
use crate::commands::legacy_open::{folder_rows, open, tree_of};
use crate::state::AppState;

/// The client of `folders` opened in a fresh state, its id, and the folder it lies in.
fn opened(folders: &Folders<'_>) -> (AppState, u64, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(&dir.path().join("Client"), folders);
    let id = open(&state, &sah).unwrap().id;
    (state, id, dir)
}

fn checked(state: &AppState, id: u64) -> ClientCheck {
    check(state, id, &AtomicBool::new(false), &mut |_, _| {})
        .unwrap()
        .expect("not cancelled")
}

/// The files flagged `flag`, each its path and why.
fn flagged(check: &ClientCheck, flag: Flag) -> Vec<(String, String)> {
    (check.flagged.iter())
        .filter(|g| g.title == flag.title())
        .flat_map(|g| &g.files)
        .map(|f| (f.path.clone(), f.why.clone().unwrap_or_default()))
        .collect()
}

/// The paths flagged `flag`.
fn paths(check: &ClientCheck, flag: Flag) -> Vec<String> {
    flagged(check, flag).into_iter().map(|(p, _)| p).collect()
}

/// The files not checked under `title`.
fn unchecked(check: &ClientCheck, title: &str) -> Vec<String> {
    (check.not_checked.iter())
        .filter(|g| g.title == title)
        .flat_map(|g| g.files.iter().map(|f| f.path.clone()))
        .collect()
}

/// A 4 x 4 DXT1 DDS whose `caps2` is `caps2`.
fn dds(caps2: u32) -> Vec<u8> {
    let mut b = vec![0u8; 128 + 8];
    b[..4].copy_from_slice(b"DDS ");
    let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(4, 124);
    put(8, 0x1007);
    put(12, 4);
    put(16, 4);
    put(28, 1);
    put(76, 32);
    put(80, 4);
    put(108, 0x1000);
    put(112, caps2);
    b[84..88].copy_from_slice(b"DXT1");
    b
}

/// A 2 x 1 24-bit BMP.
fn bmp() -> Vec<u8> {
    let mut b = vec![0u8; 54 + 8];
    b[..2].copy_from_slice(b"BM");
    let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(2, 62);
    put(10, 54);
    put(14, 40);
    put(18, 2);
    put(22, 1);
    b[26] = 1;
    b[28] = 24;
    b
}

/// A mono 22,050 Hz wave of `tag` holding `data`, its data chunk claiming `claimed` bytes.
fn wave(tag: u16, bits: u16, data: &[u8], claimed: u32) -> Vec<u8> {
    let mut fmt = Vec::new();
    fmt.extend(tag.to_le_bytes());
    fmt.extend(1u16.to_le_bytes());
    fmt.extend(22_050u32.to_le_bytes());
    fmt.extend((22_050u32 * 2).to_le_bytes());
    fmt.extend(2u16.to_le_bytes());
    fmt.extend(bits.to_le_bytes());
    let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    b.extend(16u32.to_le_bytes());
    b.extend(fmt);
    b.extend(b"data");
    b.extend(claimed.to_le_bytes());
    b.extend(data);
    b
}

/// A file past the end of data.saf is flagged, each one, with its extent and the game's words; one inside is not.
#[test]
fn every_file_past_the_end_of_data_saf_is_flagged() {
    let mut saf = Saf::default();
    let inside = saf.file(b"in.txt", b"0123");
    let mut late = saf.file(b"late.txt", b"4567");
    late.offset = 6;
    let mut far = saf.file(b"far.txt", b"89");
    far.offset = u64::MAX - 1;
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(
            b"",
            vec![],
            vec![folder(b"A", vec![inside, late, far], vec![])],
        ),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let mut flags = Vec::new();
    names(&index, 8, &mut flags);
    let past: Vec<(usize, &str)> = (flags.iter())
        .filter(|(f, _, _)| *f == Flag::PastTheSaf)
        .map(|(_, i, why)| (*i, why.as_str()))
        .collect();
    assert_eq!(
        past.iter().map(|p| p.0).collect::<Vec<_>>(),
        [1, 2],
        "{flags:?}"
    );
    assert!(past[0].1.contains("4 bytes at offset 6"), "{}", past[0].1);
    assert!(
        past[0].1.contains("SAH extent outside SAF data"),
        "{}",
        past[0].1
    );
}

/// Of names the game keys alike, the earlier file is flagged: the same path held twice, two names whose hashes
/// collide (in both orders), and every file of a folder data.sah lists again further on.
#[test]
fn names_the_game_reads_as_one_flag_the_earlier_file() {
    for ep8 in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &client(&dir.path().join("Client"), ep8))
            .unwrap()
            .id;
        let check = checked(&state, id);
        let alike = flagged(&check, Flag::NamesAlike);
        let (earlier, later) = match ep8 {
            false => ("fire_r2.dds", "FireA02.dds"),
            true => ("FireA02.dds", "fire_r2.dds"),
        };
        let paths: Vec<&str> = alike.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            paths,
            [
                format!(r"Data\Effect\DDS\{earlier}"),
                r"Data\world\dungeon\A.dg".to_owned()
            ],
            "ep8 {ep8}"
        );
        assert!(
            alike[0]
                .1
                .contains(&format!("the game reads {later} for both")),
            "{}",
            alike[0].1
        );
        assert!(
            alike[1].1.starts_with(super::tree::SHADOWED),
            "{}",
            alike[1].1
        );
    }

    let mut saf = Saf::default();
    let first = folder(
        b"X",
        vec![saf.file(b"a.txt", b"A")],
        vec![folder(b"Y", vec![saf.file(b"b.txt", b"B")], vec![])],
    );
    let other = folder(b"XY", vec![saf.file(b"c.txt", b"C")], vec![]);
    let again = folder(b"x", vec![saf.file(b"d.txt", b"D")], vec![]);
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", vec![], vec![first, other, again]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let mut flags = Vec::new();
    names(&index, 4, &mut flags);
    flags.sort();
    let dropped: Vec<usize> = flags.iter().map(|(_, i, _)| *i).collect();
    assert_eq!(
        dropped,
        [0, 1],
        "X's own file and its folder Y's, never XY's: {flags:?}"
    );
    assert!(
        flags
            .iter()
            .all(|(f, _, why)| *f == Flag::NamesAlike && why.contains("lists its folder x again"))
    );
}

/// A name holding '?' (EP8's `????` folder, and a file of an ordinary folder) is flagged: the game client skips it.
#[test]
fn question_mark_names_are_flagged_as_skipped_by_the_game_client() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("Client"), true))
        .unwrap()
        .id;
    let check = checked(&state, id);
    let skipped = flagged(&check, Flag::Skipped);
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(skipped[0].0, r"Data\interface\????\????01.dds");
    assert!(
        skipped[0].1.contains("'?'") && skipped[0].1.contains("SAH directory skipped"),
        "{}",
        skipped[0].1
    );

    let (state, id, _dir) = opened(&[(
        "Icon",
        vec![("a?.txt", b"x".to_vec()), ("b.txt", b"y".to_vec())],
    )]);
    let check = checked(&state, id);
    let skipped = flagged(&check, Flag::Skipped);
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(skipped[0].0, r"Data\Icon\a?.txt");
    assert_eq!(check.fine, 1, "b.txt alone; a flagged name is never fine");
    assert!(
        skipped[0].1.contains("no game file should hold"),
        "{}",
        skipped[0].1
    );
}

/// A `.dds` whose first byte is zeroed is flagged, and only once.
#[test]
fn a_dds_with_a_zeroed_first_byte_is_flagged() {
    let mut zeroed = dds(0);
    zeroed[0] = 0;
    let (state, id, _dir) = opened(&[("wing", vec![("a.dds", zeroed), ("b.dds", dds(0))])]);
    let check = checked(&state, id);
    let flags = flagged(&check, Flag::ZeroedDds);
    assert_eq!(
        flags.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        [r"Data\wing\a.dds"]
    );
    assert!(
        flags[0].1.contains("it is not a DDS picture"),
        "{}",
        flags[0].1
    );
    assert!(paths(&check, Flag::NoReader).is_empty());
    assert_eq!(check.fine, 1, "b.dds");
}

/// A `.dds` holding a BMP is flagged as odd, the game reading it by its bytes; never as fine nor as unread.
#[test]
fn a_dds_holding_a_bmp_is_flagged_as_read_by_its_bytes() {
    let (state, id, _dir) = opened(&[("dungeon", vec![("light.dds", bmp())])]);
    let check = checked(&state, id);
    let flags = flagged(&check, Flag::NotDds);
    assert_eq!(flags.len(), 1, "{:?}", check.flagged);
    assert!(flags[0].1.starts_with("It holds a BMP"), "{}", flags[0].1);
    assert!(paths(&check, Flag::NoReader).is_empty());
    assert_eq!(check.fine, 0);
}

/// A cube map is flagged in the game's words.
#[test]
fn a_cube_map_is_flagged() {
    let (state, id, _dir) = opened(&[("Effect", vec![("sky.dds", dds(0xFE00))])]);
    let flags = flagged(&checked(&state, id), Flag::CubeMap);
    assert_eq!(flags.len(), 1);
    assert!(
        flags[0].1.contains("cube/volume layout unsupported"),
        "{}",
        flags[0].1
    );
}

/// A sound cut short and an IMA ADPCM one are flagged, each in the game's words; a PCM one plays.
#[test]
fn a_truncated_sound_and_an_ima_adpcm_one_are_flagged() {
    let (state, id, _dir) = opened(&[(
        "sound",
        vec![
            ("cut.wav", wave(1, 16, &[0; 4], 100)),
            ("ima.wav", wave(0x11, 4, &[0; 4], 4)),
            ("pcm.wav", wave(1, 16, &[0; 4], 4)),
        ],
    )]);
    let check = checked(&state, id);
    let cut = flagged(&check, Flag::Truncated);
    assert_eq!(
        Flag::Truncated.title(),
        "Sounds the game client reads as cut short"
    );
    assert_eq!(
        cut.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        [r"Data\sound\cut.wav"]
    );
    assert!(
        cut[0].1.contains("Truncated original PCM chunk"),
        "{}",
        cut[0].1
    );
    let ima = flagged(&check, Flag::ImaAdpcm);
    assert_eq!(
        ima.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        [r"Data\sound\ima.wav"]
    );
    assert!(
        ima[0]
            .1
            .contains("Duplicate or unsupported original PCM format"),
        "{}",
        ima[0].1
    );
    assert_eq!(check.fine, 1, "pcm.wav");
}

/// An `ANI_V8` clip is flagged; another clip, which no reader here takes, is not checked, never fine.
#[test]
fn an_ani_v8_clip_is_flagged_and_other_clips_are_not_checked() {
    let (state, id, _dir) = opened(&[(
        "ANI",
        vec![
            ("v8.ANI", b"ANI_V8\0\0\0\0".to_vec()),
            ("v2.ANI", b"ANI_V2\0\0\0\0".to_vec()),
        ],
    )]);
    let check = checked(&state, id);
    let v8 = flagged(&check, Flag::AniV8);
    assert_eq!(
        v8.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        [r"Data\ANI\v8.ANI"]
    );
    assert!(v8[0].1.contains("ANI_V2"), "{}", v8[0].1);
    assert_eq!(unchecked(&check, ".ANI clips"), [r"Data\ANI\v2.ANI"]);
    assert_eq!(check.fine, 0);
}

/// An empty `.mlx` is flagged; another, which no game reader reads, is not checked.
#[test]
fn an_empty_mlx_is_flagged_and_others_are_not_checked() {
    let (state, id, _dir) = opened(&[(
        "Human",
        vec![("humf.mlx", Vec::new()), ("humm.mlx", b"MLX2".to_vec())],
    )]);
    let check = checked(&state, id);
    assert_eq!(paths(&check, Flag::EmptyMlx), [r"Data\Human\humf.mlx"]);
    assert_eq!(unchecked(&check, ".MLX files"), [r"Data\Human\humm.mlx"]);
}

/// Episode 8's quest text file that holds another number of rows than its quests is flagged with the count; the set
/// that fits is not.
#[test]
fn quest_texts_that_do_not_fit_their_quests_are_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = super::tables_tests::opened(dir.path(), &super::tables_tests::ep8_client());
    let flags = flagged(&checked(&state, id), Flag::QuestTexts);
    assert_eq!(flags.len(), 1, "{flags:?}");
    assert_eq!(flags[0].0, r"Data\BinarySData\NpcQuestTrans_USA.SData");
    assert!(
        flags[0].1.contains("1 rows where NpcQuest has 0"),
        "{}",
        flags[0].1
    );
}

/// Bytes the kind's reader refuses are flagged with its words: a mesh, a picture, a world file, a volume DDS (one with
/// a volume flag and a single slice is a plain picture to the game).
#[test]
fn bytes_no_reader_takes_are_flagged_with_the_readers_words() {
    let mut volume = dds(0x20_0000);
    volume[24] = 2;
    let mut slice = dds(0x20_0000);
    slice[24] = 1;
    let short = dds(0)[..132].to_vec();
    let (state, id, _dir) = opened(&[(
        "Item",
        vec![
            ("1.3DO", b"junk".to_vec()),
            ("map.tga", b"not a picture".to_vec()),
            ("0.wld", b"junk".to_vec()),
            ("volume.dds", volume),
            ("slice.dds", slice),
            ("short.dds", short),
        ],
    )]);
    let check = checked(&state, id);
    let flags = flagged(&check, Flag::NoReader);
    let got: Vec<&str> = flags.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(
        got,
        [
            r"Data\Item\1.3DO",
            r"Data\Item\map.tga",
            r"Data\Item\0.wld",
            r"Data\Item\volume.dds",
            r"Data\Item\short.dds"
        ]
    );
    assert!(
        flags[4].1.contains("the game cannot read this file here"),
        "{}",
        flags[4].1
    );
    assert!(
        flags[3].1.contains("cube/volume layout unsupported"),
        "{}",
        flags[3].1
    );
    assert_eq!(check.fine, 1, "slice.dds");
    assert!(flags[0].1.contains(".3DO item mesh"), "{}", flags[0].1);
    assert!(
        flags[1].1.contains("no picture the game reads"),
        "{}",
        flags[1].1
    );
    assert!(flags[2].1.contains("world file"), "{}", flags[2].1);
}

/// Tool leftovers and kinds no reader here takes are listed as not checked, never fine and never flagged; a file a
/// reader takes is fine. The client's folder is as it was, and a Cancel gives no check.
#[test]
fn leftovers_and_kinds_no_reader_takes_are_not_checked_and_nothing_is_written() {
    let leftovers = [
        "Thumbs.db",
        "a.psd",
        "b.eps",
        "c.zip",
        "eft.exe",
        "d.bat",
        "e.tol",
        "f.grp",
        "g.dg_pv",
        "holes.bin",
        "vssver.scc",
    ];
    let mut kept: Vec<(&str, Vec<u8>)> = leftovers
        .iter()
        .map(|n| (*n, n.as_bytes().to_vec()))
        .collect();
    kept.extend([
        ("readme.txt", b"hello".to_vec()),
        ("odd.qqq", b"?".to_vec()),
        ("noext", b"?".to_vec()),
    ]);
    let (state, id, dir) = opened(&[("Effect", kept)]);
    let before = listing(dir.path().join("Client").as_path());
    let check = checked(&state, id);
    let mut left = unchecked(&check, "Tool leftovers");
    left.sort();
    let mut want: Vec<String> = leftovers
        .iter()
        .map(|n| format!(r"Data\Effect\{n}"))
        .collect();
    want.sort();
    assert_eq!(left, want);
    assert_eq!(unchecked(&check, ".QQQ files"), [r"Data\Effect\odd.qqq"]);
    // A name with no extension is grouped in words, not as ". files".
    assert_eq!(
        unchecked(&check, "Files with no extension"),
        [r"Data\Effect\noext"]
    );
    assert!(check.flagged.is_empty(), "{:?}", check.flagged);
    assert_eq!(
        (check.files, check.fine),
        (14, 1),
        "readme.txt alone is fine"
    );
    assert_eq!(
        listing(dir.path().join("Client").as_path()),
        before,
        "nothing is written"
    );
    let cancelled = check_cancelled(&state, id);
    assert!(cancelled, "a Cancel gives no check");
}

fn check_cancelled(state: &AppState, id: u64) -> bool {
    check(state, id, &AtomicBool::new(true), &mut |_, _| {})
        .unwrap()
        .is_none()
}

/// Rebuild keeps each tool leftover with its name and bytes, Build from a folder of them does too, and the tree
/// shows them as plain files, unmarked.
#[test]
fn rebuild_and_build_keep_tool_leftovers_byte_for_byte_as_plain_files() {
    let leftovers: &Folders<'_> = &[
        (
            "Effect",
            vec![
                ("eft.exe", b"MZ tool".to_vec()),
                ("Thumbs.db", vec![0xD0, 0xCF, 0x11, 0xE0]),
            ],
        ),
        (
            "art",
            vec![
                ("a.psd", b"8BPS".to_vec()),
                ("b.eps", b"%!PS".to_vec()),
                ("c.zip", b"PK\x03\x04".to_vec()),
            ],
        ),
        (
            "tools",
            vec![
                ("d.bat", b"@echo off\r\n".to_vec()),
                ("e.tol", b"list".to_vec()),
                ("f.grp", b"grp".to_vec()),
            ],
        ),
        (
            "dungeon",
            vec![
                ("g.dg_pv", b"pv".to_vec()),
                ("holes.bin", vec![0; 8]),
                ("vssver.scc", b"scc".to_vec()),
            ],
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(&dir.path().join("Client"), leftovers);
    let id = open(&state, &sah).unwrap().id;
    let rows: Vec<_> = (0..tree_of(&state, id).unwrap().len())
        .flat_map(|f| folder_rows(&state, id, f).unwrap())
        .collect();
    assert_eq!(rows.len(), 11);
    assert!(rows.iter().all(|r| r.mark.is_none()), "shown unmarked");

    let out = tempfile::tempdir().unwrap();
    ran(&super::build::rebuild(&state, id, out.path()).unwrap());
    let rebuilt = out.path().join("data.sah");
    assert_eq!(
        entries(&state, &rebuilt),
        entries(&state, &sah),
        "Rebuild keeps every name and byte"
    );

    let back = tempfile::tempdir().unwrap();
    let data = extracted(&state, id, back.path());
    let built = tempfile::tempdir().unwrap();
    let plan = folder_plan(&state, &data, 5, built.path()).unwrap();
    assert_eq!(plan.left_out_count, 0, "{:?}", plan.left_out);
    ran(&plan);
    let new = open(&state, &built.path().join("data.sah")).unwrap().id;
    let again = tempfile::tempdir().unwrap();
    assert_eq!(
        files(&extracted(&state, new, again.path())),
        files(&data),
        "Build keeps every file and byte"
    );
}

/// No check runs while the client is being saved, and the words say so.
#[test]
fn a_check_waits_for_no_save_and_is_refused_while_one_runs() {
    let (state, id, _dir) = opened(&[("Icon", vec![("a.txt", b"x".to_vec())])]);
    let save = super::hold::running(&state, id, super::hold::SAVED).unwrap();
    let refused = check(&state, id, &AtomicBool::new(false), &mut |_, _| {}).unwrap_err();
    assert!(
        refused.message.contains("being saved right now"),
        "{}",
        refused.message
    );
    drop(save);
    assert_eq!(checked(&state, id).files, 1);
}

/// The quest texts are counted from data.saf as it is, as the dialog says: a text file staged to fit its
/// quests, which the tables page counts as fitting, still shows data.saf's misfit here.
#[test]
fn quest_texts_are_counted_from_data_saf_whatever_is_staged() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = super::tables_tests::opened(dir.path(), &super::tables_tests::ep8_client());
    let archive = state.archive(id).unwrap();
    let usa = entry(&state, id, r"BinarySData\NpcQuestTrans_USA.SData");
    let fits = archive
        .pack
        .read_entry(entry(&state, id, r"Npc\NpcQuestTrans_USA.SData"))
        .unwrap();
    let was = sha256(&archive.pack.read_entry(usa).unwrap());
    let part = super::tables::Part {
        entry: usa,
        was,
        bytes: fits,
    };
    super::tables::stage_files(&state, id, vec![part])
        .unwrap()
        .unwrap();
    let page = super::tables::list(&state, id).unwrap();
    let staged = page
        .tables
        .iter()
        .flat_map(|t| &t.texts)
        .find(|t| t.entry == usa)
        .unwrap();
    assert_eq!(
        staged.misfit, None,
        "the tables page counts the staged copy"
    );

    let flags = flagged(&checked(&state, id), Flag::QuestTexts);
    assert_eq!(flags.len(), 1, "{flags:?}");
    assert!(
        flags[0].1.contains("1 rows where NpcQuest has 0"),
        "{}",
        flags[0].1
    );
}

/// Episode 8's game finds a file by the number of its whole path (ps0032 0x6C5FC0): two files of different folders with
/// one number are named by the check, by a build and before an import, for Episode 8 alone.
#[test]
fn files_episode_8_cannot_tell_apart_are_named() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let input = dir.path().join("Data");
    let (lost, read) = (
        "Monster/DDS/Arthelstan_handbn.dds",
        "Strip/ANI/NPC_strip_l_03_idle.ANI",
    );
    super::changes_tests::write(&input.join(lost), &dds(0));
    super::changes_tests::write(&input.join(read), b"ANI_V6");
    for (episode, alike) in [(8, true), (6, false)] {
        let out = dir.path().join(format!("EP{episode}"));
        std::fs::create_dir_all(&out).unwrap();
        let plan = folder_plan(&state, &input, episode, &out).unwrap();
        let ran = super::build::run(&plan, &super::build_tests::never(), |_, _, _| {}).unwrap();
        let message = super::build::message(&plan, &ran);
        assert_eq!(message.contains("same path number"), alike, "{message}");
        let id = open(&state, &out.join("data.sah")).unwrap().id;
        let found = flagged(&checked(&state, id), Flag::PathsAlike);
        assert_eq!(found.len(), usize::from(alike), "{found:?}");
        if let Some((path, why)) = found.first() {
            assert_eq!(path, r"Data\Monster\DDS\Arthelstan_handbn.dds");
            assert!(why.contains("NPC_strip_l_03_idle.ANI"), "{why}");
        }
    }

    let only = dir.path().join("Only");
    super::changes_tests::write(&only.join(lost), &dds(0));
    let out = dir.path().join("Small");
    std::fs::create_dir_all(&out).unwrap();
    ran(&folder_plan(&state, &only, 8, &out).unwrap());
    let id = open(&state, &out.join("data.sah")).unwrap().id;
    let seen = super::changes_tests::seen(&state, id);
    let plan = super::import::import_plan(&state, id, &seen, 0, &[input.join("Strip")]).unwrap();
    assert_eq!(plan.alike.len(), 1, "{:?}", plan.alike);
    let plan = super::import::import_plan(&state, id, &seen, 0, &[input.join("Monster")]).unwrap();
    assert!(
        plan.alike.is_empty(),
        "the same file again is a replacement"
    );

    // The client is compared as a save of the change list leaves it.
    let alike = |id: u64, folder: &str| {
        let seen = super::changes_tests::seen(&state, id);
        let plan = super::import::import_plan(&state, id, &seen, 0, &[input.join(folder)]);
        plan.unwrap().alike.len()
    };
    super::changes::rename(
        &state,
        id,
        &seen,
        super::changes::Target::File(0),
        "Other.dds",
    )
    .unwrap();
    assert_eq!(alike(id, "Strip"), 0, "the list renames the other one");
    assert_eq!(alike(id, "Monster"), 0, "over a file of the client");
    let seen = super::changes_tests::seen(&state, id);
    super::changes::delete(&state, id, &seen, &[0], &[]).unwrap();
    assert_eq!(alike(id, "Strip"), 0, "the list deletes the other one");

    let none = dir.path().join("None");
    super::changes_tests::write(&none.join("Wolf.dds"), &dds(0));
    let out = dir.path().join("Bare");
    std::fs::create_dir_all(&out).unwrap();
    ran(&folder_plan(&state, &none, 8, &out).unwrap());
    let id = open(&state, &out.join("data.sah")).unwrap().id;
    let seen = super::changes_tests::seen(&state, id);
    let monster = [input.join("Monster")];
    super::import::import(&state, id, &seen, 0, &monster, &[], None).unwrap();
    assert_eq!(alike(id, "Strip"), 1, "the list adds the other one");
    assert_eq!(alike(id, "Monster"), 0, "over a file of the list");
}
