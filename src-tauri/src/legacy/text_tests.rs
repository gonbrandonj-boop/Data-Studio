//! The text editor and hex view of an old client's files, on small clients made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::archive::folder_write::FolderLock;
use studio_formats::crypto::sha256;

use super::changes;
use super::changes_tests::{AT, Opened, copies, file_of, kept, write};
use super::import::replace;
use super::save::save as save_client;
use super::tests::refusal;
use super::text::{HEX_PAGE, Shown, TextAt, TextFile, hex_page, open, root_files, save};

/// Korean (949) text, CR LF line ends, no newline at its end.
const KOREAN: &[u8] = b"[Game]\r\n; \xc7\xd1\xb1\xb9\xbe\xee\r\nWidth=800\r\nlast";
/// The client's readme.txt in `Opened`.
const README: TextAt = TextAt::Entry(0);

fn sha(bytes: &[u8]) -> String {
    hex::encode(sha256(bytes))
}

/// What the tab of `file` showed: a save of it as it opened.
fn as_opened(file: &TextFile) -> Shown {
    Shown {
        seen: file.seen.clone(),
        sha256: file.sha256.clone(),
        encoding: file.encoding.clone(),
        page: file.page.clone(),
    }
}

/// What a tab showed: the index `seen` and the bytes `sha256`, read as Korean (949).
fn as_shown(seen: &str, sha256: &str) -> Shown {
    Shown {
        seen: seen.to_owned(),
        sha256: sha256.to_owned(),
        encoding: "Korean (949)".to_owned(),
        page: "euc-kr".to_owned(),
    }
}

/// The place's folder of the client `o` opened.
fn work(o: &Opened) -> std::path::PathBuf {
    let archive = o.state.archive(o.id).unwrap();
    changes::work_of(&o.state, &archive).unwrap()
}

/// A file in data.saf saves into the change list as a Replace "saved from its editor", in the file's code page; only the
/// client's save writes it into data.saf, and every line not edited keeps its bytes.
#[test]
fn a_text_in_data_saf_saves_into_the_change_list_in_its_code_page() {
    let o = Opened::new(false);
    let shown = open(&o.state, o.id, &README).unwrap();
    assert_eq!((shown.text.as_str(), shown.staged), ("hello", false));
    assert_eq!(
        (shown.name.as_str(), shown.encoding.as_str()),
        ("Data\\readme.txt", "Korean (949)")
    );
    assert_eq!(shown.sha256, sha(b"hello"));

    // A Korean file replaced first is shown from the change list.
    let file = o.file("readme.txt", KOREAN);
    replace(&o.state, o.id, &o.seen(), 0, &file).unwrap();
    let shown = open(&o.state, o.id, &README).unwrap();
    assert!(shown.staged);
    assert_eq!(shown.text, "[Game]\r\n; 한국어\r\nWidth=800\r\nlast");

    let edited = shown.text.replace("Width=800", "Width=1024");
    let saved = save(&o.state, o.id, &README, &as_opened(&shown), &edited, AT).unwrap();
    let want = b"[Game]\r\n; \xc7\xd1\xb1\xb9\xbe\xee\r\nWidth=1024\r\nlast";
    assert_eq!(saved.sha256, sha(want));
    let view = saved.changes.expect("the change list");
    assert_eq!(view.replaced, vec![0]);
    let texts: Vec<String> = view.rows.iter().map(|r| r.text.clone()).collect();
    assert_eq!(
        texts.len(),
        1,
        "the editor's save takes the import's place: {texts:?}"
    );
    assert!(texts[0].contains("saved from its editor"), "{texts:?}");
    assert_eq!(open(&o.state, o.id, &README).unwrap().sha256, sha(want));
    assert_eq!(
        file_of(&o.sah, b"readme.txt").unwrap(),
        b"hello",
        "only Save writes into the client"
    );

    let outcome = save_client(&o.state, o.id, &o.seen(), AT).unwrap();
    assert!(outcome.saved, "{}", outcome.message);
    assert_eq!(file_of(&o.sah, b"readme.txt").unwrap(), want);
}

/// A typed character the code page lacks refuses the save, naming its line: nothing is kept, no copy is left.
#[test]
fn a_character_the_code_page_lacks_is_refused_with_its_line_and_nothing_is_kept() {
    let o = Opened::new(true);
    let shown = open(&o.state, o.id, &README).unwrap();
    let why = refusal(save(
        &o.state,
        o.id,
        &README,
        &as_opened(&shown),
        "hello\r\ncaf\u{e9} \u{1F600}",
        AT,
    ));
    assert!(
        why.contains("Line 2") && why.contains("Nothing was saved"),
        "{why}"
    );
    assert!(kept(&o.state, o.id).changes.is_empty());
    assert!(
        copies(&o.state, o.id).is_empty(),
        "{:?}",
        copies(&o.state, o.id)
    );
}

/// A file whose bytes changed since its tab opened it is not saved over, nor one of another index's view.
#[test]
fn a_save_over_bytes_that_changed_since_the_tab_opened_is_refused() {
    let o = Opened::new(false);
    let shown = open(&o.state, o.id, &README).unwrap();
    let other = o.file("other.txt", b"other bytes");
    replace(&o.state, o.id, &o.seen(), 0, &other).unwrap();
    let why = refusal(save(
        &o.state,
        o.id,
        &README,
        &as_opened(&shown),
        "typed",
        AT,
    ));
    assert!(why.contains("changed since its tab opened it"), "{why}");
    assert_eq!(kept(&o.state, o.id).changes.len(), 1);
    let again = open(&o.state, o.id, &README).unwrap();
    let why = refusal(save(
        &o.state,
        o.id,
        &README,
        &as_shown("00", &again.sha256),
        "typed",
        AT,
    ));
    assert!(
        why.contains("data.sah changed since this tab opened"),
        "{why}"
    );
    // Text that is as the file is saves nothing.
    let same = save(
        &o.state,
        o.id,
        &README,
        &as_opened(&again),
        "other bytes",
        AT,
    )
    .unwrap();
    assert!(
        same.changes.is_none() && same.message.contains("nothing to save"),
        "{}",
        same.message
    );
    assert_eq!(kept(&o.state, o.id).changes.len(), 1);
}

/// Only the text kinds open and save as text; every file opens in hex.
#[test]
fn only_the_text_kinds_open_as_text() {
    let o = Opened::new(false);
    let why = refusal(open(&o.state, o.id, &TextAt::Entry(2)));
    assert!(why.contains("does not open as text"), "{why}");
    let why = refusal(save(
        &o.state,
        o.id,
        &TextAt::Entry(2),
        &as_shown(&o.seen(), &sha(b"B")),
        "x",
        AT,
    ));
    assert!(why.contains("does not open as text"), "{why}");
    assert_eq!(
        hex_page(&o.state, o.id, &TextAt::Entry(2), 0).unwrap().hex,
        "42"
    );
}

/// A file beside data.sah is written in place through a temporary file, its old bytes kept in the place first; a
/// second save in the same second keeps both old files.
#[test]
fn a_file_beside_data_sah_is_written_in_place_and_the_old_one_kept() {
    let o = Opened::new(false);
    let folder = o.sah.parent().unwrap().to_path_buf();
    let ini = write(&folder.join("CONFIG.INI"), KOREAN);
    let listed = root_files(&o.state, o.id).unwrap();
    let names: Vec<(&str, bool)> = listed.iter().map(|f| (f.name.as_str(), f.text)).collect();
    assert_eq!(
        names,
        [
            ("CONFIG.INI", true),
            ("data.saf", false),
            ("data.sah", false)
        ]
    );

    let at = TextAt::Root("CONFIG.INI".to_owned());
    let shown = open(&o.state, o.id, &at).unwrap();
    assert_eq!((shown.name.as_str(), shown.staged), ("CONFIG.INI", false));
    let edited = shown.text.replace("Width=800", "Width=1024");
    let saved = save(&o.state, o.id, &at, &as_opened(&shown), &edited, AT).unwrap();
    let want: &[u8] = b"[Game]\r\n; \xc7\xd1\xb1\xb9\xbe\xee\r\nWidth=1024\r\nlast";
    assert_eq!(std::fs::read(&ini).unwrap(), want);
    assert!(saved.changes.is_none());
    let kept_in = work(&o).join("kept").join(AT);
    assert_eq!(std::fs::read(kept_in.join("CONFIG.INI")).unwrap(), KOREAN);
    assert!(saved.message.contains("kept in"), "{}", saved.message);

    let again = open(&o.state, o.id, &at).unwrap();
    save(&o.state, o.id, &at, &as_opened(&again), "x", AT).unwrap();
    assert_eq!(std::fs::read(&ini).unwrap(), b"x");
    assert_eq!(
        std::fs::read(kept_in.join("CONFIG.INI")).unwrap(),
        KOREAN,
        "the first old file stays"
    );
    assert_eq!(std::fs::read(kept_in.join("CONFIG.INI.2")).unwrap(), want);
    let left: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        left.len(),
        3,
        "no temporary file is left beside data.sah: {left:?}"
    );

    // Bytes changed on the disk since the tab opened them are not saved over.
    std::fs::write(&ini, b"changed outside").unwrap();
    let why = refusal(save(
        &o.state,
        o.id,
        &at,
        &as_shown(&again.seen, &sha(b"x")),
        "y",
        AT,
    ));
    assert!(why.contains("changed since its tab opened it"), "{why}");
    assert_eq!(std::fs::read(&ini).unwrap(), b"changed outside");
    assert!(
        refusal(save(
            &o.state,
            o.id,
            &at,
            &as_shown(&again.seen, &sha(b"changed outside")),
            "y",
            "now"
        ))
        .contains("date")
    );
}

/// Names that are not a plain file beside data.sah are refused, and key material is neither listed nor opened.
#[test]
fn names_other_than_a_plain_file_beside_data_sah_are_refused() {
    let o = Opened::new(false);
    let folder = o.sah.parent().unwrap().to_path_buf();
    write(&folder.join("archive.key"), b"dummy");
    std::fs::create_dir(folder.join("sub.ini")).unwrap();
    write(&o.dir.path().join("outside.ini"), b"outside");
    let names: Vec<String> = root_files(&o.state, o.id)
        .unwrap()
        .into_iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(names, ["data.saf", "data.sah"]);
    for name in [
        "archive.key",
        "..\\outside.ini",
        "../outside.ini",
        "",
        "..",
        "C:outside.ini",
        "sub.ini",
        "none.ini",
    ] {
        let at = TextAt::Root(name.to_owned());
        assert!(open(&o.state, o.id, &at).is_err(), "{name}");
        assert!(hex_page(&o.state, o.id, &at, 0).is_err(), "{name}");
        assert!(
            save(
                &o.state,
                o.id,
                &at,
                &as_shown("", &sha(b"outside")),
                "x",
                AT
            )
            .is_err(),
            "{name}"
        );
    }
    assert_eq!(
        std::fs::read(o.dir.path().join("outside.ini")).unwrap(),
        b"outside"
    );
    let why = refusal(open(&o.state, o.id, &TextAt::Root("data.sah".to_owned())));
    assert!(why.contains("does not open as text"), "{why}");
}

/// A hex page holds up to 64 KiB from its offset, of an entry, its copy in the change list or a file beside data.sah.
#[test]
fn hex_pages_hold_the_bytes_from_their_offset() {
    let o = Opened::new(false);
    let page = |at: &TextAt, offset| hex_page(&o.state, o.id, at, offset).unwrap();
    let p = page(&README, 0);
    assert_eq!((p.size, p.offset, p.hex.as_str()), (5, 0, "68656c6c6f"));
    assert_eq!(page(&README, 3).hex, "6c6f");
    assert_eq!(page(&README, 9).hex, "");

    let big: Vec<u8> = (0..HEX_PAGE + 10).map(|i| (i % 251) as u8).collect();
    let file = o.file("big.txt", &big);
    replace(&o.state, o.id, &o.seen(), 0, &file).unwrap();
    let p = page(&README, 0);
    assert_eq!((p.size, p.hex.len() as u64), (HEX_PAGE + 10, HEX_PAGE * 2));
    assert_eq!(
        page(&README, HEX_PAGE).hex,
        hex::encode(&big[HEX_PAGE as usize..])
    );

    let saf = std::fs::read(o.sah.with_extension("saf")).unwrap();
    let p = page(&TextAt::Root("data.saf".to_owned()), 2);
    assert_eq!((p.size, p.hex), (saf.len() as u64, hex::encode(&saf[2..])));
}

/// A file beside data.sah is not written while a build, an extraction or a save holds the client's folder.
#[test]
fn a_file_beside_data_sah_is_not_written_while_the_folder_is_held() {
    let o = Opened::new(false);
    let folder = o.sah.parent().unwrap().to_path_buf();
    let notice = write(&folder.join("notice.txt"), b"old");
    let at = TextAt::Root("notice.txt".to_owned());
    let shown = open(&o.state, o.id, &at).unwrap();
    let held = FolderLock::take_for(&folder, "a build").unwrap().unwrap();
    let why = refusal(save(&o.state, o.id, &at, &as_opened(&shown), "new", AT));
    assert!(
        why.contains("a build") && why.contains("Nothing was saved"),
        "{why}"
    );
    assert_eq!(std::fs::read(&notice).unwrap(), b"old");
    drop(held);
    save(&o.state, o.id, &at, &as_opened(&shown), "new", AT).unwrap();
    assert_eq!(std::fs::read(&notice).unwrap(), b"new");
}

/// Past 16 MiB the hex view refuses in words (its rows would outgrow what the window scrolls); a
/// save beside data.sah leaves no temporary file or folder beside the client's.
#[test]
fn the_hex_view_refuses_a_file_over_16_mib() {
    let o = Opened::new(false);
    let folder = o.sah.parent().unwrap().to_path_buf();
    let big = folder.join("big.bin");
    let size = 16 * 1024 * 1024;
    std::fs::File::create(&big)
        .unwrap()
        .set_len(size + 1)
        .unwrap();
    let at = TextAt::Root("big.bin".to_owned());
    let why = refusal(hex_page(&o.state, o.id, &at, 0));
    assert!(
        why.contains("more than the hex view shows (16 MiB)"),
        "{why}"
    );
    std::fs::OpenOptions::new()
        .write(true)
        .open(&big)
        .unwrap()
        .set_len(size)
        .unwrap();
    assert_eq!(
        hex_page(&o.state, o.id, &at, size - 16).unwrap().hex.len(),
        32
    );
    std::fs::remove_file(&big).unwrap();
    // the save's temporary folder was beside the client's folder, and is gone.
    let around = |dir: &std::path::Path| {
        let mut names: Vec<_> = (std::fs::read_dir(dir).unwrap())
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        names
    };
    let (inside, outside) = (around(&folder), around(folder.parent().unwrap()));
    write(&folder.join("notice.txt"), b"old");
    let notice = TextAt::Root("notice.txt".to_owned());
    let shown = open(&o.state, o.id, &notice).unwrap();
    save(&o.state, o.id, &notice, &as_opened(&shown), "new", AT).unwrap();
    std::fs::remove_file(folder.join("notice.txt")).unwrap();
    assert_eq!(
        (around(&folder), around(folder.parent().unwrap())),
        (inside, outside)
    );
}

/// A file read as UTF-8 because Korean (949) cannot read it stays UTF-8 for its tab's next saves, even once
/// its own save removed the bytes 949 could not read ("é" in UTF-8 is also two bytes 949 reads, as another letter).
#[test]
fn a_file_read_as_utf8_stays_utf8_after_its_own_save() {
    let o = Opened::new(false);
    let folder = o.sah.parent().unwrap().to_path_buf();
    let file = write(&folder.join("map.cfg"), "\u{e9}\n# \u{fffd}\n".as_bytes());
    let at = TextAt::Root("map.cfg".to_owned());
    let shown = open(&o.state, o.id, &at).unwrap();
    assert_eq!(shown.encoding, "UTF-8");
    let first = save(&o.state, o.id, &at, &as_opened(&shown), "\u{e9}\n", AT).unwrap();
    let tab = Shown {
        sha256: first.sha256.clone(),
        ..as_opened(&shown)
    };
    let next = save(&o.state, o.id, &at, &tab, "\u{e9}\nx=2\n", AT);
    assert!(next.is_ok(), "{next:?}");
    assert_eq!(std::fs::read(&file).unwrap(), "\u{e9}\nx=2\n".as_bytes());
}

/// The client folder's own files, sorted.
fn names_in(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = (std::fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Denies the user writing into `dir` itself (not into the folders in it) until dropped.
#[cfg(windows)]
struct Unwritable(std::path::PathBuf);

#[cfg(windows)]
impl Unwritable {
    fn new(dir: &std::path::Path) -> Self {
        let user = std::env::var("USERNAME").unwrap();
        let done = std::process::Command::new("icacls")
            .arg(dir)
            .args(["/deny", &format!("{user}:(W)")])
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
        Self(dir.to_path_buf())
    }
}

#[cfg(windows)]
impl Drop for Unwritable {
    fn drop(&mut self) {
        let user = std::env::var("USERNAME").unwrap_or_default();
        let _ = std::process::Command::new("icacls")
            .arg(&self.0)
            .args(["/remove:d", &user])
            .output();
    }
}

/// A save beside data.sah needs only the client's own folder, not the one above it (a client in a folder
/// whose parent the user may not write in, as under Program Files).
#[cfg(windows)]
#[test]
fn a_save_beside_data_sah_does_not_need_the_folder_above_the_client() {
    let o = Opened::new(false);
    let folder = o.sah.parent().unwrap().to_path_buf();
    let notice = write(&folder.join("notice.txt"), b"old");
    let at = TextAt::Root("notice.txt".to_owned());
    let shown = open(&o.state, o.id, &at).unwrap();
    let first = save(&o.state, o.id, &at, &as_opened(&shown), "older", AT).unwrap();
    let before = names_in(&folder);
    let parent = Unwritable::new(folder.parent().unwrap());
    assert!(std::fs::create_dir(folder.parent().unwrap().join("probe")).is_err());
    let tab = Shown {
        sha256: first.sha256.clone(),
        ..as_opened(&shown)
    };
    let saved = save(&o.state, o.id, &at, &tab, "new", AT);
    drop(parent);
    assert!(saved.is_ok(), "{saved:?}");
    assert_eq!(std::fs::read(&notice).unwrap(), b"new");
    assert_eq!(names_in(&folder), before);
}

/// A save beside data.sah of a client opened through a junction, here to the user's temporary folder (on
/// another drive than the tests' own on this PC, where a rename from one to the other cannot work).
#[test]
fn a_save_beside_data_sah_works_through_a_junction() {
    let elsewhere = std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("Temp"))
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let real = tempfile::Builder::new()
        .prefix("studio-junction-")
        .tempdir_in(&elsewhere)
        .unwrap();
    let sah = super::tests::client_with_copies(&real.path().join("EP"), false);
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("EP");
    super::build_guard_tests::junction(&link, sah.parent().unwrap());
    let state = super::tests::state(&dir.path().join("profile"));
    let id = crate::commands::legacy_open::open(&state, &link.join("data.sah"))
        .unwrap()
        .id;
    write(&link.join("notice.txt"), b"old");
    let before = names_in(&link);
    let at = TextAt::Root("notice.txt".to_owned());
    let shown = open(&state, id, &at).unwrap();
    let saved = save(&state, id, &at, &as_opened(&shown), "new", AT);
    let after = names_in(&link);
    crate::legacy::build_guard_tests::remove_junction(&link);
    assert!(saved.is_ok(), "{saved:?}");
    assert_eq!(
        std::fs::read(real.path().join("EP").join("notice.txt")).unwrap(),
        b"new"
    );
    assert_eq!(after, before);
}

/// Opening a client removes what a studio killed in a save beside data.sah left there
/// (`.studio-save-<n>.tmp`), and nothing else.
#[test]
fn opening_a_client_removes_only_a_save_s_leftovers() {
    let o = Opened::new(false);
    let folder = o.sah.parent().unwrap().to_path_buf();
    for name in [
        ".studio-save-7.tmp",
        ".studio-save-12.tmp",
        ".studio-save-x.tmp",
        ".studio-save-.tmp",
        "studio-save-7.tmp",
        ".studio-save-7.tmp.bak",
        ".studio-save-7.TMP.txt",
    ] {
        write(&folder.join(name), b"x");
    }
    std::fs::create_dir(folder.join(".studio-save-8.tmp")).unwrap();
    let kept: Vec<String> = names_in(&folder)
        .into_iter()
        .filter(|n| n != ".studio-save-7.tmp" && n != ".studio-save-12.tmp")
        .collect();
    crate::commands::legacy_open::open(&o.state, &o.sah).unwrap();
    assert_eq!(names_in(&folder), kept);
}

/// A page chosen for the client is the page of its text files too: read in it, written in it, and as before once the
/// client is Automatic again.
#[test]
fn a_text_file_is_read_and_written_in_the_page_chosen_for_its_client() {
    use crate::legacy::route::page_of::choose;
    let o = Opened::new(false);
    let chinese = "[Game]\r\n; 骑士之剑\r\nWidth=800";
    let gbk = studio_formats::tables::text::CodePage::from_label("GBK").unwrap();
    let file = o.file("readme.txt", &gbk.encode_exact(chinese).unwrap());
    replace(&o.state, o.id, &o.seen(), 0, &file).unwrap();
    assert_eq!(
        open(&o.state, o.id, &README).unwrap().encoding,
        "Korean (949)"
    );

    choose(&o.state, o.id, Some("GBK")).unwrap();
    let shown = open(&o.state, o.id, &README).unwrap();
    assert_eq!(shown.text, chinese);
    assert_ne!(shown.encoding, "Korean (949)");
    let edited = shown.text.replace("Width=800", "Width=1024");
    let saved = save(&o.state, o.id, &README, &as_opened(&shown), &edited, AT).unwrap();
    assert_eq!(saved.sha256, sha(&gbk.encode_exact(&edited).unwrap()));

    choose(&o.state, o.id, None).unwrap();
    assert_eq!(
        open(&o.state, o.id, &README).unwrap().encoding,
        "Korean (949)"
    );
}
