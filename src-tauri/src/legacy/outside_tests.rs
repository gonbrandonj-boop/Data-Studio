//! A client's file opened outside the studio through a copy in its temporary folder, with a
//! fake starter (no program starts in a test): never under the client; a changed copy offered once for its bytes, and
//! taken as one Replace of exactly those bytes, with Undo; names that would leave the folder refused; only the studio's
//! own folders cleared.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP64_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::changes::{Change, delete, undo};
use super::changes_more1_tests::work;
use super::changes_tests::{AT, Opened, kept};
use super::import::replace;
use super::outside::{How, Offer, Outside, clear, decline, offers, open, take};
use super::route::bytes_now;
use super::route::tests::{client_of, entry, state};
use super::save::save;
use super::tests::listing;
use crate::commands::legacy_open::open as open_client;
use crate::commands::tables::{open_table, with_doc, with_edit};
use crate::error::CommandResult;
use crate::state::AppState;

/// The fake starter: what it was asked to start, and how. No program starts.
#[derive(Default)]
pub(super) struct Starts(RefCell<Vec<(PathBuf, How)>>);

impl Starts {
    pub(super) fn start(&self) -> impl Fn(&Path, How) -> CommandResult<()> + '_ {
        |file, how| {
            self.0.borrow_mut().push((file.to_path_buf(), how));
            Ok(())
        }
    }

    pub(super) fn asked(&self) -> Vec<(PathBuf, How)> {
        self.0.borrow().clone()
    }
}

/// The client tests build ([`Opened`], readme.txt is entry 0, "hello"), and the studio's temporary folder beside it.
pub(super) fn opened() -> (Client, Outside) {
    let o = Client(Opened::new(false));
    let outside = Outside::at(o.dir.path().join("temp").join("open"));
    (o, outside)
}

/// [`Opened`], whose state goes before its folder (the state holds data.saf open, so the folder, junctions
/// and all, would otherwise be left behind).
pub(super) struct Client(Opened);

impl std::ops::Deref for Client {
    type Target = Opened;
    fn deref(&self) -> &Opened {
        &self.0
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.0.state));
    }
}

/// The copy of entry `entry` opened with its own program.
pub(super) fn copy_of(o: &Opened, outside: &Outside, entry: usize) -> PathBuf {
    copy_with(o, outside, entry, How::Own)
}

/// The copy of entry `entry` opened `how`.
pub(super) fn copy_with(o: &Opened, outside: &Outside, entry: usize, how: How) -> PathBuf {
    let starts = Starts::default();
    let file = open(
        &o.state,
        outside,
        o.id,
        &o.seen(),
        entry,
        how,
        &starts.start(),
    )
    .unwrap();
    assert_eq!(starts.asked(), vec![(file.clone(), how)]);
    file
}

/// The copies offered now, the page not reloaded.
pub(super) fn offered(state: &AppState, outside: &Outside) -> Vec<Offer> {
    offers(state, outside, false).unwrap().offers
}

/// The one Replace of entry `entry` in the client's list, and its copy's bytes.
pub(super) fn replaced(state: &AppState, id: u64, entry: usize) -> Vec<Vec<u8>> {
    let list = kept(state, id);
    let copies = list.changes.iter().filter_map(|s| match &s.change {
        Change::Replace { entry: e, copy, .. } if *e == entry => Some(copy.file.clone()),
        _ => None,
    });
    let changes = work(state, id).join("changes");
    copies
        .map(|f| std::fs::read(changes.join(f)).unwrap())
        .collect()
}

pub(super) fn refusal<T: std::fmt::Debug>(result: CommandResult<T>) -> String {
    result.unwrap_err().message
}

/// The copy is the entry's bytes, in `<temp>\open\<n>` under its own name, never in or under the client's folder, and
/// the client's folder is as it was; the starter is asked once, for that copy. A temporary folder in or under an open
/// client's folder is refused before anything is made or started.
#[test]
fn a_copy_is_made_in_the_studios_folder_never_under_the_client() {
    let (o, outside) = opened();
    let client = o.sah.parent().unwrap().to_path_buf();
    let before = listing(&client);
    let file = copy_of(&o, &outside, 0);
    assert_eq!(
        file,
        o.dir
            .path()
            .join("temp")
            .join("open")
            .join("1")
            .join("readme.txt")
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"hello");
    assert!(crate::project::depth_below(&file, &client).is_none());
    assert_eq!(listing(&client), before);

    let inside = Outside::at(client.join("temp").join("open"));
    let starts = Starts::default();
    let why = refusal(open(
        &o.state,
        &inside,
        o.id,
        &o.seen(),
        0,
        How::Own,
        &starts.start(),
    ));
    assert!(why.contains("inside the old client's folder"), "{why}");
    assert!(why.contains("Nothing was opened"), "{why}");
    assert!(starts.asked().is_empty());
    assert!(!client.join("temp").exists());
    assert_eq!(listing(&client), before);
}

/// The copy holds what the editors show: the change list's copy when the file is replaced there.
#[test]
fn the_copy_holds_the_change_lists_bytes_when_it_has_some() {
    let (o, outside) = opened();
    let staged = o.file("staged.txt", b"staged bytes");
    replace(&o.state, o.id, &o.seen(), 0, &staged).unwrap();
    let file = copy_of(&o, &outside, 0);
    assert_eq!(std::fs::read(&file).unwrap(), b"staged bytes");
}

/// A copy is offered only once its bytes differ from those it was made with (the same bytes written again are not a
/// change), once for those bytes: never again while that offer is open, nor after Cancel; other bytes are offered anew.
/// A question that took the offer's place asks it again.
#[test]
fn a_changed_copy_is_offered_once_and_only_when_it_changed() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    assert!(offered(&o.state, &outside).is_empty());
    std::fs::write(&file, b"hello").unwrap();
    assert!(
        offered(&o.state, &outside).is_empty(),
        "the same bytes written again"
    );

    std::fs::write(&file, b"hello, edited").unwrap();
    let first = offered(&o.state, &outside);
    assert_eq!(first.len(), 1);
    let offer = &first[0];
    assert_eq!((offer.archive_id, offer.size), (o.id, 13));
    assert_eq!(offer.name, r"Data\readme.txt");
    assert_eq!(offer.file, file);
    assert!(
        offered(&o.state, &outside).is_empty(),
        "never two offers for one copy"
    );

    decline(&outside, offer.n, &offer.sha256, true).unwrap();
    let again = offered(&o.state, &outside);
    assert_eq!(again.len(), 1, "a question took its place: asked again");
    decline(&outside, again[0].n, &again[0].sha256, false).unwrap();
    assert!(
        offered(&o.state, &outside).is_empty(),
        "Cancel: not offered again for these bytes"
    );
    assert!(
        kept(&o.state, o.id).changes.is_empty(),
        "Cancel changes nothing"
    );

    std::fs::write(&file, b"hello, edited twice").unwrap();
    assert_eq!(
        offered(&o.state, &outside).len(),
        1,
        "other bytes are offered"
    );
}

/// Yes stages one Replace whose copy is the edited copy's bytes; the editors then show them. The same offer is never
/// applied twice. Undo gives the client's bytes back. A second edit of the copy is offered and staged in its turn.
#[test]
fn a_taken_offer_is_one_replace_of_the_copys_bytes_with_undo() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    std::fs::write(&file, b"edited outside").unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    let view = take(&o.state, &outside, offer.n, &offer.sha256).unwrap();
    assert_eq!(view.replaced, vec![0]);
    assert_eq!(view.rows.len(), 1);
    assert_eq!(
        replaced(&o.state, o.id, 0),
        vec![b"edited outside".to_vec()]
    );
    assert_eq!(bytes_now(&o.state, o.id, 0).unwrap(), b"edited outside");

    let twice = refusal(take(&o.state, &outside, offer.n, &offer.sha256));
    assert!(twice.contains("answered already"), "{twice}");
    assert_eq!(kept(&o.state, o.id).changes.len(), 1);
    assert!(offered(&o.state, &outside).is_empty());

    std::fs::write(&file, b"edited outside again").unwrap();
    let second = offered(&o.state, &outside).remove(0);
    take(&o.state, &outside, second.n, &second.sha256).unwrap();
    assert_eq!(
        replaced(&o.state, o.id, 0),
        vec![b"edited outside again".to_vec()]
    );

    let id = kept(&o.state, o.id).changes[0].id;
    undo(&o.state, o.id, id).unwrap();
    assert_eq!(bytes_now(&o.state, o.id, 0).unwrap(), b"hello");
}

/// A copy made before the file was replaced in the studio is refused, in words, and stages nothing: the studio's
/// replacement is kept. Bytes changed again after the offer are not staged as the offer.
#[test]
fn an_offer_over_bytes_changed_since_is_refused() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    std::fs::write(&file, b"from the copy").unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    std::fs::write(&file, b"from the copy, saved again").unwrap();
    let why = refusal(take(&o.state, &outside, offer.n, &offer.sha256));
    assert!(why.contains("changed again since it was offered"), "{why}");
    assert!(kept(&o.state, o.id).changes.is_empty());

    let staged = o.file("studio.txt", b"from the studio");
    replace(&o.state, o.id, &o.seen(), 0, &staged).unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    let why = refusal(take(&o.state, &outside, offer.n, &offer.sha256));
    assert!(
        why.contains("changed in the studio since this copy was made"),
        "{why}"
    );
    assert!(why.contains(&file.display().to_string()), "{why}");
    assert_eq!(
        replaced(&o.state, o.id, 0),
        vec![b"from the studio".to_vec()]
    );
}

/// A client saved after the copy was made numbers its files anew: the copy is staged on its file, found by its name,
/// never on the file that took its number.
#[test]
fn a_copy_finds_its_file_again_after_the_client_is_saved() {
    let (o, outside) = opened();
    let file = copy_with(&o, &outside, 4, How::OpenWith);
    assert_eq!(std::fs::read(&file).unwrap(), b"MESH");
    delete(&o.state, o.id, &o.seen(), &[2], &[]).unwrap();
    assert!(save(&o.state, o.id, &o.seen(), AT).unwrap().saved);
    std::fs::write(&file, b"after the save").unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    take(&o.state, &outside, offer.n, &offer.sha256).unwrap();
    assert_eq!(
        replaced(&o.state, o.id, 3),
        vec![b"after the save".to_vec()]
    );
    assert!(replaced(&o.state, o.id, 4).is_empty());
    assert_eq!(bytes_now(&o.state, o.id, 4).unwrap(), b"OLD");
}

/// Names that would reach outside the copy's folder (`..`, a drive, a root, a slash), Windows' device names and key
/// material are refused in words before anything is made or started; a program is not opened with its own program
/// (Windows would run it), only with Open with.
#[test]
fn names_that_escape_the_folder_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        ("..", b"up".to_vec()),
        ("C:evil.txt", b"drive".to_vec()),
        ("up/../evil.txt", b"slash".to_vec()),
        ("NUL.txt", b"device".to_vec()),
        ("archive.key", b"key".to_vec()),
        ("eft.exe", b"MZ".to_vec()),
    ];
    let sah = client_of(&dir.path().join("EP"), &[("t", files.to_vec())]);
    let state = state(&dir.path().join("profile"));
    let id = open_client(&state, &sah).unwrap().id;
    let seen = hex::encode(state.archive(id).unwrap().pack.client().index_sha256());
    let root = dir.path().join("temp").join("open");
    let outside = Outside::at(root.clone());
    let starts = Starts::default();
    let at = |name: &str| entry(&state, id, &format!(r"t\{name}"));
    for (name, _) in &files[..5] {
        let why = refusal(open(
            &state,
            &outside,
            id,
            &seen,
            at(name),
            How::OpenWith,
            &starts.start(),
        ));
        assert!(why.contains("Nothing was opened"), "{name}: {why}");
        assert!(
            !why.contains("archive.key"),
            "{name}: no key name in the words: {why}"
        );
    }
    assert!(starts.asked().is_empty());
    assert!(!root.exists() || std::fs::read_dir(&root).unwrap().next().is_none());

    let program = refusal(open(
        &state,
        &outside,
        id,
        &seen,
        at("eft.exe"),
        How::Own,
        &starts.start(),
    ));
    assert!(program.contains("Open with"), "{program}");
    assert!(program.contains("Nothing was opened"), "{program}");
    let file = open(
        &state,
        &outside,
        id,
        &seen,
        at("eft.exe"),
        How::OpenWith,
        &starts.start(),
    )
    .unwrap();
    assert_eq!(starts.asked(), vec![(file, How::OpenWith)]);
}

/// A program that does not start leaves no copy behind.
#[test]
fn a_start_that_fails_leaves_no_copy() {
    let (o, outside) = opened();
    let fails = |_: &Path, _: How| Err(crate::error::CommandError::new("io", "no such program"));
    assert!(open(&o.state, &outside, o.id, &o.seen(), 0, How::Own, &fails).is_err());
    let root = o.dir.path().join("temp").join("open");
    assert!(std::fs::read_dir(&root).unwrap().next().is_none());
    assert!(offered(&o.state, &outside).is_empty());
}

/// At close only this studio's own `open\<n>` folders go: another studio's numbered folder, any other folder or file,
/// and the folder itself stay; a copy changed since it was last offered stays too (what was typed is not lost).
#[test]
fn clearing_touches_only_the_studios_own_folders() {
    let (o, outside) = opened();
    let root = o.dir.path().join("temp").join("open");
    let theirs = root.join("1");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("theirs.txt"), b"another studio's").unwrap();
    std::fs::create_dir_all(root.join("other")).unwrap();
    std::fs::write(root.join("note.txt"), b"not the studio's").unwrap();

    let first = copy_of(&o, &outside, 0);
    assert_eq!(
        first,
        root.join("2").join("readme.txt"),
        "another studio's number is never taken"
    );
    let taken = copy_of(&o, &outside, 0);
    std::fs::write(&taken, b"taken").unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    take(&o.state, &outside, offer.n, &offer.sha256).unwrap();
    let typed = copy_of(&o, &outside, 1);
    std::fs::write(&typed, b"typed, never offered").unwrap();

    clear(&o.state, &outside);
    assert!(!root.join("2").exists() && !root.join("3").exists());
    assert_eq!(std::fs::read(&typed).unwrap(), b"typed, never offered");
    assert_eq!(
        std::fs::read(theirs.join("theirs.txt")).unwrap(),
        b"another studio's"
    );
    assert!(root.join("other").is_dir());
    assert_eq!(
        std::fs::read(root.join("note.txt")).unwrap(),
        b"not the studio's"
    );
}

/// An Episode 6 `Item.SData`, enveloped, with one sword.
fn item_sdata() -> Vec<u8> {
    let mut fixed = vec![0u8; EP64_RECORD];
    (fixed[0], fixed[1], fixed[4]) = (1, 1, 5);
    let items = ItemFile {
        record: EP64_RECORD,
        groups: vec![vec![ItemRecord {
            texts: [b"Sword\0".to_vec(), Vec::new()],
            fixed,
        }]],
    };
    envelope::seal(&items.write()).unwrap()
}

/// A table open on the file with edits not saved is never overwritten by an offer: refused in words, nothing staged,
/// the edits kept; offered again once that is settled.
#[test]
fn an_offer_over_a_table_open_with_edits_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let sah = client_of(
        &dir.path().join("EP6"),
        &[("Item", vec![("Item.SData", item_sdata())])],
    );
    let state = state(&dir.path().join("profile"));
    let id = open_client(&state, &sah).unwrap().id;
    let seen = hex::encode(state.archive(id).unwrap().pack.client().index_sha256());
    let at = entry(&state, id, r"Item\Item.SData");
    let outside = Outside::at(dir.path().join("temp").join("open"));
    let starts = Starts::default();
    let file = open(
        &state,
        &outside,
        id,
        &seen,
        at,
        How::OpenWith,
        &starts.start(),
    )
    .unwrap();
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let level = [
        Step::Field("items".to_owned()),
        Step::Index(0),
        Step::Field("required_level".to_owned()),
    ];
    with_edit(&state, table, |doc| Ok(doc.session.set(&level, "7")?)).unwrap();

    let mut edited = std::fs::read(&file).unwrap();
    edited.extend(b"!");
    std::fs::write(&file, &edited).unwrap();
    let offer = offered(&state, &outside).remove(0);
    let why = refusal(take(&state, &outside, offer.n, &offer.sha256));
    assert!(
        why.contains("open as a table with edits not saved"),
        "{why}"
    );
    assert!(kept(&state, id).changes.is_empty());
    assert!(with_doc(&state, table, |doc| Ok(doc.session.dirty())).unwrap());
    assert_eq!(
        offered(&state, &outside).len(),
        1,
        "offered again once that is settled"
    );
}

/// One `.txt` of a real EP4 client (`STUDIO_LEGACY_SAMPLES`), read in place: its copy is edited outside, staged as
/// one Replace of exactly those bytes, and the client's folder is never written.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn an_ep4_text_edited_outside_comes_back_as_its_replace() {
    let Some(samples) = super::real_tests::samples() else {
        eprintln!("skipped: set STUDIO_LEGACY_SAMPLES");
        return;
    };
    let before = super::real_tests::listing(&samples);
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open_client(&state, &samples.join("EP4").join("data.sah"))
        .unwrap()
        .id;
    let archive = state.archive(id).unwrap();
    let seen = hex::encode(archive.pack.client().index_sha256());
    let text = (0..archive.pack.entries().len())
        .find(|&i| {
            let name = archive.pack.display_name(i);
            name.is_ascii() && !name.contains('?') && name.to_ascii_lowercase().ends_with(".txt")
        })
        .expect("a .txt in EP4's archive");
    drop(archive);
    let outside = Outside::at(dir.path().join("temp").join("open"));
    let starts = Starts::default();
    let file = open(&state, &outside, id, &seen, text, How::Own, &starts.start()).unwrap();
    let mut edited = std::fs::read(&file).unwrap();
    assert_eq!(edited, bytes_now(&state, id, text).unwrap());
    edited.extend(b"\r\nedited outside the studio\r\n");
    std::fs::write(&file, &edited).unwrap();

    let offer = offered(&state, &outside).remove(0);
    take(&state, &outside, offer.n, &offer.sha256).unwrap();
    assert_eq!(replaced(&state, id, text), vec![edited.clone()]);
    assert_eq!(bytes_now(&state, id, text).unwrap(), edited);
    drop(state);
    assert_eq!(super::real_tests::listing(&samples), before);
}
