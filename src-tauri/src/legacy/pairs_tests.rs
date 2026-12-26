//! An old client's table and the linked old server's copy, paired. One quest edit writes both;
//! a failure on either side leaves both as they were and keeps the edits; differing layouts and rows are refused; a
//! value used from the other side is its bytes, not its text; a live-game PC refuses the save. A server map from the
//! linked folder finds its ground in the client linked to it. Real (`STUDIO_LEGACY_SAMPLES`, `STUDIO_LEGACY_SERVER`):
//! which episode's NpcQuest the server's is, logged; nothing is written into either.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::crypto::sha256;
use studio_formats::sdata::npc_quest::{Links, NpcQuestFile, NpcRecord, QuestRecord, QuestResult};
use studio_formats::tables::Step;

use super::changes::Change;
use super::changes_tests::{copies, kept};
use super::extract::open_folder;
use super::pairs::{self, FAIL_LIST, PairKind, Side};
use super::real_tests::{listing, samples};
use super::route::tests::{client_of, entry, state};
use super::server_tests::{old_server, put};
use super::setup::choose_server;
use crate::commands::legacy_open::open;
use crate::commands::table_files::open_file;
use crate::state::AppState;

pub(super) const QUEST_FILE: &str = r"Npc\NpcQuest.SData";

fn text(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

/// Episode 6's NpcQuest.SData, the form Step one found the server's in: a merchant, an item that starts quest 1, and
/// `quests` quests of six results, changed by `edit`.
pub(super) fn npc_quest(quests: u16, edit: impl FnOnce(&mut NpcQuestFile)) -> NpcQuestFile {
    let mut groups = vec![Vec::new(); 13];
    groups[0].push(NpcRecord {
        fixed: core::array::from_fn(|i| match i {
            0 | 1 => 1,
            2 => 0,
            _ => i as u8 + 1,
        }),
        texts: [text("Ann"), text("Hello.")],
        shop: vec![[1, 2]],
        gates: Vec::new(),
        links: [vec![1], Vec::new()],
    });
    let mut items = vec![Links::default(); 256 * 256];
    items[0x0101] = [vec![1], Vec::new()];
    let quest = |id: u16| QuestRecord {
        id,
        texts: [text(&format!("Quest {id}")), text("Go there.")],
        fixed: core::array::from_fn(|i| (i * 5 + id as usize * 11 + 1) as u8),
        results: (0..6)
            .map(|r| QuestResult {
                fixed: core::array::from_fn(|i| (i * 3 + r * 5 + 1) as u8),
                response: text(&format!("Done {r}")),
            })
            .collect(),
        npc_texts: (0..4).map(|k| text(&format!("Talk {k}"))).collect(),
    };
    let mut file = NpcQuestFile {
        groups,
        items,
        quests: (1..=quests).map(quest).collect(),
    };
    edit(&mut file);
    file
}

/// Episode 4's and 5's form of `file` (three results a quest), as `npc_quest_old.rs` reads it.
fn old_form(file: &NpcQuestFile) -> Vec<u8> {
    let put_text = |out: &mut Vec<u8>, t: &[u8]| {
        out.extend_from_slice(&(t.len() as u32).to_le_bytes());
        out.extend_from_slice(t);
    };
    let mut out = NpcQuestFile {
        quests: Vec::new(),
        ..file.clone()
    }
    .write();
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(file.quests.len() as u32).to_le_bytes());
    for q in &file.quests {
        out.extend_from_slice(&q.id.to_le_bytes());
        q.texts.iter().for_each(|t| put_text(&mut out, t));
        out.extend_from_slice(&q.fixed);
        for r in &q.results[..3] {
            out.extend_from_slice(&r.fixed[..24]);
            out.extend_from_slice(&r.fixed[31..]);
        }
        q.results[..3]
            .iter()
            .for_each(|r| put_text(&mut out, &r.response));
        q.npc_texts.iter().for_each(|t| put_text(&mut out, t));
    }
    out
}

/// KillStatus.SData with one record of country 0, as the server tests write it.
pub(super) fn kill_status() -> Vec<u8> {
    let mut bytes = 1u32.to_le_bytes().to_vec();
    bytes.extend([0u8; 25]);
    bytes
}

/// A client holding `Npc\NpcQuest.SData` (`client`) and `Character\KillStatus.SData`, with an old server's Data
/// linked to it holding `server` and the same KillStatus; `live`: this PC runs the live game.
pub(super) struct Fixture {
    pub(super) state: AppState,
    pub(super) id: u64,
    sah: PathBuf,
    pub(super) data: PathBuf,
    _dir: tempfile::TempDir,
}

pub(super) fn fixture(client: Vec<u8>, server: Vec<u8>, live: bool) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let folders = [
        ("Character", vec![("KillStatus.SData", kill_status())]),
        ("Npc", vec![("NpcQuest.SData", client)]),
    ];
    let sah = client_of(&dir.path().join("EP6"), &folders);
    let data = old_server(&dir.path().join("Server"));
    put(&data, "NpcQuest.SData", &server);
    put(&data, "KillStatus.SData", &kill_status());
    let (profile, settings) = (dir.path().join("profile"), dir.path().join("settings"));
    let mut state = state(&profile);
    state.settings = Some(settings.clone());
    crate::prefs::update(&settings, |p| p.live_game_pc = live).unwrap();
    let id = open(&state, &sah).unwrap().id;
    choose_server(&state, id, &data).unwrap();
    Fixture {
        state,
        id,
        sah,
        data,
        _dir: dir,
    }
}

impl Fixture {
    /// Another server folder linked in place of the first, holding the same files byte for byte (a test copy beside
    /// the live one). Its Data folder.
    pub(super) fn another_server(&mut self) -> PathBuf {
        let data = old_server(&self._dir.path().join("Server2"));
        for name in ["NpcQuest.SData", "KillStatus.SData"] {
            put(&data, name, &std::fs::read(self.data.join(name)).unwrap());
        }
        choose_server(&self.state, self.id, &data).unwrap();
        std::mem::replace(&mut self.data, data)
    }

    /// The studio stopped as it stood and was started again on the same PC: the same client and profile, nothing of
    /// the run before but what is on the disk.
    pub(super) fn started_again(self) -> Fixture {
        let Fixture {
            state: stopped,
            sah,
            data,
            _dir,
            ..
        } = self;
        drop(stopped);
        let mut state = state(&_dir.path().join("profile"));
        state.settings = Some(_dir.path().join("settings"));
        let id = open(&state, &sah).unwrap().id;
        Fixture {
            state,
            id,
            sah,
            data,
            _dir,
        }
    }

    pub(super) fn server_file(&self) -> Vec<u8> {
        std::fs::read(self.data.join("NpcQuest.SData")).unwrap()
    }

    /// The client's NpcQuest.SData as its change list has it now.
    pub(super) fn client_file(&self) -> Vec<u8> {
        let at = entry(&self.state, self.id, QUEST_FILE);
        super::route::bytes_now(&self.state, self.id, at).unwrap()
    }

    fn sah_and_saf(&self) -> (Vec<u8>, Vec<u8>) {
        let saf = self.sah.with_file_name("data.saf");
        (
            std::fs::read(&self.sah).unwrap(),
            std::fs::read(saf).unwrap(),
        )
    }
}

/// The experience of result `r` of the quest in row `q`.
pub(super) fn experience(q: usize, r: usize) -> Vec<Step> {
    let field = |s: &str| Step::Field(s.to_owned());
    vec![
        field("quests"),
        Step::Index(q),
        field("results"),
        Step::Index(r),
        field("experience"),
    ]
}

/// The experience of result `r` of quest row `q` in an Episode 6 NpcQuest.SData.
pub(super) fn experience_in(file: &[u8], q: usize, r: usize) -> u32 {
    let file = NpcQuestFile::parse(file).unwrap();
    u32::from_le_bytes(file.quests[q].results[r].fixed[14..18].try_into().unwrap())
}

/// The client's and the server's text at `path`, as the pair shows them.
pub(super) fn both(pair: u64, path: &[Step]) -> (String, String) {
    let (list, rest) = path.split_at(path.len() - 2);
    let grid = pairs::view(pair, list, 0, 1000, false).unwrap();
    let Step::Index(row) = rest[0] else {
        panic!("{rest:?}")
    };
    let column = (grid.grid.columns.iter())
        .position(|c| c.step.as_ref() == Some(&rest[1]))
        .unwrap();
    let at = grid.grid.rows.iter().position(|r| r.index == row).unwrap();
    (
        grid.grid.rows[at].cells[column].text.clone(),
        grid.server[at][column].text.clone(),
    )
}

#[test]
fn one_quest_edit_writes_both() {
    let file = npc_quest(2, |_| ()).write();
    let f = fixture(file.clone(), file.clone(), false);
    let before = f.sah_and_saf();
    let opened = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap();
    assert_eq!(
        opened.state.all, 0,
        "the same file on both sides: {:?}",
        opened.state
    );
    let at = experience(1, 0);
    let state = pairs::set(opened.pair, Side::Both, &at, "12345").unwrap();
    assert!(state.dirty);
    assert_eq!(both(opened.pair, &at), ("12345".into(), "12345".into()));
    // Nothing is written before the save.
    assert_eq!(f.server_file(), file);
    assert!(kept(&f.state, f.id).changes.is_empty());

    let saved = pairs::save(&f.state, opened.pair).unwrap();
    // The client's file: one Replace in its change list (one Undo), data.sah and data.saf as they were.
    let list = kept(&f.state, f.id);
    assert_eq!(list.changes.len(), 1, "{list:?}");
    assert!(
        matches!(&list.changes[0].change, Change::Replace { path, .. } if path.ends_with(b"NpcQuest.SData"))
    );
    assert_eq!(experience_in(&f.client_file(), 1, 0), 12345);
    assert_eq!(f.sah_and_saf(), before);
    // The server's file, in place; its old bytes kept in the client's place.
    assert_eq!(experience_in(&f.server_file(), 1, 0), 12345);
    let kept_file = saved.kept.clone().expect("the server's old file is kept");
    assert_eq!(std::fs::read(&kept_file).unwrap(), file);
    assert!(saved.message.contains("starts again"), "{}", saved.message);
    assert!(
        saved.changes.is_some(),
        "the client's list comes back for the view"
    );
    // Every other value is the file's own, on both sides.
    let mut expected = NpcQuestFile::parse(&file).unwrap();
    expected.quests[1].results[0].fixed[14..18].copy_from_slice(&12345u32.to_le_bytes());
    assert_eq!(NpcQuestFile::parse(&f.server_file()).unwrap(), expected);
    assert_eq!(NpcQuestFile::parse(&f.client_file()).unwrap(), expected);
    // Saved: nothing is left to save, and a second save adds nothing.
    let again = pairs::save(&f.state, opened.pair).unwrap();
    assert!(again.changes.is_none() && again.kept.is_none(), "{again:?}");
    assert_eq!(kept(&f.state, f.id).changes.len(), 1);
    pairs::close(opened.pair);
}

#[test]
fn a_failure_on_the_second_leaves_both() {
    let file = npc_quest(2, |_| ()).write();
    let f = fixture(file.clone(), file.clone(), false);
    let pair = pairs::open(&f.state, f.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    let at = experience(0, 2);
    pairs::set(pair, Side::Both, &at, "777").unwrap();

    FAIL_LIST.with(|fail| fail.set(true));
    let refused = pairs::save(&f.state, pair);
    FAIL_LIST.with(|fail| fail.set(false));
    let e = refused.unwrap_err();
    assert!(e.message.contains("put back"), "{}", e.message);
    // The server's file is put back as it was; the client's list holds nothing, and no copy is left.
    assert_eq!(f.server_file(), file);
    assert!(kept(&f.state, f.id).changes.is_empty());
    assert!(
        copies(&f.state, f.id)
            .iter()
            .all(|p| !p.to_string_lossy().ends_with(".part")
                && !p.to_string_lossy().ends_with(".copy")),
        "{:?}",
        copies(&f.state, f.id)
    );
    assert_eq!(f.client_file(), file);
    // The edits stay, and the next save writes both.
    assert_eq!(both(pair, &at), ("777".into(), "777".into()));
    pairs::save(&f.state, pair).unwrap();
    assert_eq!(experience_in(&f.server_file(), 0, 2), 777);
    assert_eq!(experience_in(&f.client_file(), 0, 2), 777);
    pairs::close(pair);
}

#[test]
fn a_failure_on_the_first_leaves_both() {
    let file = npc_quest(1, |_| ()).write();
    let f = fixture(file.clone(), file.clone(), false);
    let pair = pairs::open(&f.state, f.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    pairs::set(pair, Side::Both, &experience(0, 1), "5").unwrap();
    // The server's file cannot be written over.
    let server = f.data.join("NpcQuest.SData");
    let mut read_only = std::fs::metadata(&server).unwrap().permissions();
    read_only.set_readonly(true);
    std::fs::set_permissions(&server, read_only.clone()).unwrap();
    let refused = pairs::save(&f.state, pair);
    #[allow(clippy::permissions_set_readonly_false)]
    read_only.set_readonly(false);
    std::fs::set_permissions(&server, read_only).unwrap();
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(f.server_file(), file);
    assert!(kept(&f.state, f.id).changes.is_empty());
    assert!(
        copies(&f.state, f.id)
            .iter()
            .all(|p| !p.to_string_lossy().ends_with(".part"))
    );
    assert_eq!(f.client_file(), file);
    assert!(pairs::save(&f.state, pair).is_ok());
    assert_eq!(experience_in(&f.server_file(), 0, 1), 5);
    pairs::close(pair);
}

#[test]
fn differing_layouts_and_rows_are_refused() {
    let file = npc_quest(2, |_| ());
    // Episode 4's or 5's form against Episode 6's.
    let f = fixture(old_form(&file), file.write(), false);
    let e = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap_err();
    assert!(e.message.contains("not paired"), "{}", e.message);
    // The same form, another number of quests.
    let f = fixture(file.write(), npc_quest(3, |_| ()).write(), false);
    let e = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap_err();
    assert!(
        e.message.contains("quests") && e.message.contains("not paired"),
        "{}",
        e.message
    );
    // The same number of quests, another quest in a row.
    let other = npc_quest(2, |q| q.quests[1].id = 7).write();
    let f = fixture(file.write(), other, false);
    let e = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap_err();
    assert!(e.message.contains("not paired"), "{}", e.message);
    // A file the server's folder does not have.
    std::fs::remove_file(f.data.join("KillStatus.SData")).unwrap();
    assert!(pairs::open(&f.state, f.id, PairKind::KillStatus).is_err());
}

/// The value is taken as the table holds it, never retyped through the text the view shows; the file is written in its
/// own form, as any edited text is (`sdata::fields::stored_text`: a changed text and its NUL).
#[test]
fn a_value_used_from_the_other_side_is_its_own() {
    // The server's NPC name in Korean bytes (CP949), the client's in English: Step one's one differing NPC.
    let client = npc_quest(1, |_| ()).write();
    let server = npc_quest(1, |q| {
        q.groups[0][0].texts[0] = b"\xb8\xca\xc0\xcc".to_vec()
    })
    .write();
    let f = fixture(client.clone(), server.clone(), false);
    let opened = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap();
    assert_eq!(opened.state.all, 1, "{:?}", opened.state);
    let found = &opened.state.differences[0];
    assert_eq!(found.column, "name");
    let mut name = found.list.clone();
    name.extend([Step::Index(found.row.unwrap()), Step::Field("name".into())]);
    // Used from the server: the client's name is the server's bytes.
    let state = pairs::use_value(opened.pair, Side::Server, &name).unwrap();
    assert_eq!(state.all, 0, "{state:?}");
    pairs::save(&f.state, opened.pair).unwrap();
    let name = &NpcQuestFile::parse(&f.client_file()).unwrap().groups[0][0].texts[0];
    assert_eq!(name.strip_suffix(&[0]).unwrap_or(name), b"\xb8\xca\xc0\xcc");
    // Opened again, the two are the same.
    pairs::close(opened.pair);
    let opened = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap();
    assert_eq!(opened.state.all, 0, "{:?}", opened.state);
    // The server's file held that value already: it is not written, nor kept.
    assert_eq!(f.server_file(), server);
    // A whole quest row used from the client.
    let edited = pairs::set(opened.pair, Side::Client, &experience(0, 0), "99").unwrap();
    assert_eq!(edited.all, 1);
    let row = vec![Step::Field("quests".into()), Step::Index(0)];
    assert_eq!(
        pairs::use_value(opened.pair, Side::Client, &row)
            .unwrap()
            .all,
        0
    );
    assert_eq!(
        both(opened.pair, &experience(0, 0)),
        ("99".into(), "99".into())
    );
    pairs::close(opened.pair);
}

#[test]
fn a_live_game_pc_refuses_the_save() {
    let file = npc_quest(1, |_| ()).write();
    let f = fixture(file.clone(), file.clone(), true);
    let pair = pairs::open(&f.state, f.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    pairs::set(pair, Side::Both, &experience(0, 0), "1").unwrap();
    let e = pairs::save(&f.state, pair).unwrap_err();
    assert!(e.message.contains("live game"), "{}", e.message);
    assert_eq!(f.server_file(), file);
    assert!(kept(&f.state, f.id).changes.is_empty());
    pairs::close(pair);
}

#[test]
fn kill_status_pairs_and_a_reopened_pair_keeps_its_edits() {
    let file = npc_quest(1, |_| ()).write();
    let f = fixture(file.clone(), file, false);
    let first = pairs::open(&f.state, f.id, PairKind::KillStatus).unwrap();
    assert_eq!(first.state.all, 0);
    let quest = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap();
    pairs::set(quest.pair, Side::Server, &experience(0, 0), "3").unwrap();
    // The view went away and came back: the same pair, with its edit.
    let again = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap();
    assert_eq!(again.pair, quest.pair);
    assert!(
        again.state.dirty && again.state.all == 1,
        "{:?}",
        again.state
    );
    pairs::close(quest.pair);
    pairs::close(first.pair);
    let fresh = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap();
    assert!(!fresh.state.dirty && fresh.state.all == 0);
    pairs::close(fresh.pair);
}

/// An extracted folder's side goes into its place's change list too, as one change; the folder's file waits for the
/// list's save.
#[test]
fn an_extracted_folders_pair_saves_into_its_change_list() {
    let file = npc_quest(1, |_| ()).write();
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("out").join("Data");
    put(&folder, "Npc/NpcQuest.SData", &file);
    put(&folder, "Character/KillStatus.SData", &kill_status());
    let data = old_server(&dir.path().join("Server"));
    put(&data, "NpcQuest.SData", &file);
    let mut state = state(&dir.path().join("profile"));
    let settings = dir.path().join("settings");
    state.settings = Some(settings.clone());
    crate::prefs::update(&settings, |p| p.live_game_pc = false).unwrap();
    let id = open_folder(&state, &folder, Some(false)).unwrap().id;
    choose_server(&state, id, &data).unwrap();
    let pair = pairs::open(&state, id, PairKind::NpcQuest).unwrap().pair;
    pairs::set(pair, Side::Both, &experience(0, 0), "42").unwrap();
    pairs::save(&state, pair).unwrap();
    assert_eq!(kept(&state, id).changes.len(), 1);
    assert_eq!(
        std::fs::read(folder.join("Npc").join("NpcQuest.SData")).unwrap(),
        file
    );
    let at = entry(&state, id, QUEST_FILE);
    assert_eq!(
        experience_in(&super::route::bytes_now(&state, id, at).unwrap(), 0, 0),
        42
    );
    assert_eq!(
        experience_in(&std::fs::read(data.join("NpcQuest.SData")).unwrap(), 0, 0),
        42
    );
    pairs::close(pair);
}

/// A server map opened from the linked folder stands on its client's ground: the client linked to that folder, open
/// or not; any other table names none.
#[test]
fn a_server_map_finds_the_client_linked_to_its_folder() {
    let file = npc_quest(1, |_| ()).write();
    let f = fixture(file.clone(), file, false);
    let map = super::server::table(
        &f.state,
        f.id,
        &f.data.join("Map").join("0.svmap").to_string_lossy(),
    )
    .unwrap();
    let table = open_file(&f.state, Path::new(&map)).unwrap().table_id;
    let found = pairs::map_client(&f.state, table).unwrap();
    assert!(found.linked && found.client == Some(f.id), "{found:?}");
    crate::commands::archive::close(&f.state, f.id).unwrap();
    let found = pairs::map_client(&f.state, table).unwrap();
    assert!(found.linked && found.client.is_none(), "{found:?}");
    let other = f._dir.path().join("elsewhere").join("0.svmap");
    put(
        other.parent().unwrap(),
        "0.svmap",
        &std::fs::read(&map).unwrap(),
    );
    let table = open_file(&f.state, &other).unwrap().table_id;
    let found = pairs::map_client(&f.state, table).unwrap();
    assert!(!found.linked && found.client.is_none(), "{found:?}");
}

/// Real (`STUDIO_LEGACY_SAMPLES`, `STUDIO_LEGACY_SERVER`, that `Data`): which episode's NpcQuest.SData the server's
/// is (Step one: Episode 6's, 8 rows apart in text bytes), and KillStatus.SData, the same in Episodes 4 to 6. Each client
/// is read in place, the server's files too: nothing is written into either.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_servers_npc_quest_is_episode_6s() {
    let Some(samples) = samples() else { return };
    let Some(server) = std::env::var_os("STUDIO_LEGACY_SERVER").map(PathBuf::from) else {
        return;
    };
    let files = || {
        ["NpcQuest.SData", "KillStatus.SData"]
            .map(|n| sha256(&std::fs::read(server.join(n)).unwrap()))
    };
    let (before, server_before) = (listing(&samples), files());
    let mut paired = Vec::new();
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let profile = tempfile::tempdir().unwrap();
        let state = state(profile.path());
        let id = open(&state, &samples.join(client).join("data.saf"))
            .unwrap()
            .id;
        choose_server(&state, id, &server).unwrap();
        for kind in [PairKind::NpcQuest, PairKind::KillStatus] {
            match pairs::open(&state, id, kind) {
                Ok(o) => {
                    let rows: std::collections::HashSet<_> = o
                        .state
                        .differences
                        .iter()
                        .map(|d| (d.list.clone(), d.row))
                        .collect();
                    println!(
                        "{client} {kind:?}: paired, {} values differ in {} rows",
                        o.state.all,
                        rows.len()
                    );
                    paired.push((client, kind, o.state.all));
                    pairs::close(o.pair);
                }
                Err(e) => println!("{client} {kind:?}: not paired: {}", e.message),
            }
        }
    }
    let npc: Vec<_> = paired
        .iter()
        .filter(|p| p.1 == PairKind::NpcQuest)
        .collect();
    assert_eq!(
        npc.len(),
        1,
        "only one episode's NpcQuest is the server's: {paired:?}"
    );
    assert_eq!(npc[0].0, "EP6");
    println!(
        "the server's NpcQuest.SData is Episode 6's ({} values differ)",
        npc[0].2
    );
    for client in ["EP4", "EP5", "EP6"] {
        assert!(
            paired.contains(&(client, PairKind::KillStatus, 0)),
            "{client}: {paired:?}"
        );
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing was written beside a client"
    );
    assert_eq!(
        files(),
        server_before,
        "nothing was written into the server's folder"
    );
}
