//! A table file another program holds (the game, `ps_game` or `ps_dbAgent` while they run), saved through
//! [`save_file`] itself: the save says in words which programs may hold it and what to do, writes nothing, and keeps
//! every edit, so the same save goes through once the file is let go. A read-only file says so instead.
#![allow(
    clippy::unwrap_used,
    reason = "a test fails loudly on a broken fixture"
)]

use std::os::windows::fs::OpenOptionsExt as _;
use std::path::Path;

use studio_formats::tables::Step;

use super::old_forms_tests::state;
use crate::commands::table_files::{open_file, save_file};
use crate::commands::tables::with_edit;
use crate::error::CommandError;
use crate::state::AppState;

/// Windows: other handles may read the file (and nothing else).
const SHARE_READ: u32 = 1;

/// The counts of Episode 8's `NpcQuest.SData` with no NPC and no quest (as `ep8_alone_tests`).
const NO_QUESTS: usize = 13 + 2 * 256 * 256 + 1;

/// An Episode 8 `NpcQuest.SData` and its text file in `dir`, opened, with one quest added: its table and data file.
fn edited(dir: &Path, state: &AppState) -> (u64, std::path::PathBuf) {
    let npc = dir.join("Npc");
    std::fs::create_dir_all(&npc).unwrap();
    let data = npc.join("NpcQuest.SData");
    std::fs::write(&data, vec![0; 4 * NO_QUESTS]).unwrap();
    std::fs::write(npc.join("NpcQuestTrans_USA.SData"), vec![0; 4 * 14]).unwrap();
    let info = open_file(state, &data).unwrap();
    assert!(info.editable, "{:?}", info.read_only_reason);
    let quests = || Step::Field("quests".to_owned());
    with_edit(state, info.table_id, |doc| {
        let at = doc.session.insert_row(&[quests()], None, None)?;
        doc.session.set(
            &[quests(), Step::Index(at), Step::Field("id".to_owned())],
            "1",
        )?;
        Ok(())
    })
    .unwrap();
    (info.table_id, data)
}

/// Asserts that the failed save is code `in_use`, named the holders and the next step, and kept the edit (the file is
/// checked once let go). Windows refuses a rename over a held file with 32 or with 5, so either wording is right.
fn refused_and_kept(state: &AppState, table: u64, refused: &CommandError) {
    let message = &refused.message;
    assert!(
        refused.code == "in_use" || refused.code == "io",
        "{}: {message}",
        refused.code
    );
    assert!(
        message.contains("is open in another program")
            || message.contains("may be open in another program"),
        "{message}"
    );
    assert!(
        message.contains("game.exe")
            && message.contains("ps_game.exe")
            && message.contains("ps_dbAgent.exe"),
        "{message}"
    );
    assert!(
        message.contains("Close it there") || message.contains("close it there"),
        "{message}"
    );
    assert!(!message.contains("os error"), "{message}");
    let dirty = with_edit(state, table, |doc| Ok(doc.session.dirty())).unwrap();
    assert!(dirty, "the edit must stay unsaved after a refused save");
}

#[test]
fn a_file_held_with_no_sharing_is_refused_in_words_and_the_edit_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (table, data) = edited(dir.path(), &state);

    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&data)
        .unwrap();
    let refused = save_file(&state, table).unwrap_err();
    refused_and_kept(&state, table, &refused);

    drop(held);
    assert_eq!(
        std::fs::read(&data).unwrap(),
        vec![0; 4 * NO_QUESTS],
        "nothing was written"
    );
    save_file(&state, table).unwrap();
    assert_ne!(std::fs::read(&data).unwrap(), vec![0; 4 * NO_QUESTS]);
}

#[test]
fn a_file_held_for_reading_only_is_refused_at_the_rename_and_the_edit_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (table, data) = edited(dir.path(), &state);

    // As the game holds its files: others may read them, not write, rename over or delete them.
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .open(&data)
        .unwrap();
    let refused = save_file(&state, table).unwrap_err();
    assert!(
        refused.message.contains("so nothing was saved"),
        "{}",
        refused.message
    );
    refused_and_kept(&state, table, &refused);

    drop(held);
    assert_eq!(
        std::fs::read(&data).unwrap(),
        vec![0; 4 * NO_QUESTS],
        "nothing was written"
    );
    save_file(&state, table).unwrap();
    assert_ne!(std::fs::read(&data).unwrap(), vec![0; 4 * NO_QUESTS]);
}

#[test]
fn a_read_only_file_says_so_and_the_edit_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (table, data) = edited(dir.path(), &state);

    let read_only = ReadOnly::set(&data);
    let refused = save_file(&state, table).unwrap_err();
    assert!(
        refused.message.contains("is read-only"),
        "{}",
        refused.message
    );
    assert!(
        refused.message.contains("clear Read-only"),
        "{}",
        refused.message
    );
    assert_eq!(std::fs::read(&data).unwrap(), vec![0; 4 * NO_QUESTS]);
    assert!(with_edit(&state, table, |doc| Ok(doc.session.dirty())).unwrap());

    drop(read_only);
    save_file(&state, table).unwrap();
}

/// A file made read-only until dropped, also when an assertion fails first: Windows will not delete a read-only file,
/// so the temporary folder could not be cleaned up.
struct ReadOnly(std::path::PathBuf);

impl ReadOnly {
    fn set(path: &Path) -> Self {
        let mut rights = std::fs::metadata(path).unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(path, rights).unwrap();
        Self(path.to_path_buf())
    }
}

impl Drop for ReadOnly {
    fn drop(&mut self) {
        if let Ok(meta) = std::fs::metadata(&self.0) {
            let mut rights = meta.permissions();
            #[allow(
                clippy::permissions_set_readonly_false,
                reason = "clears the read-only flag a test set, on its own temporary file"
            )]
            rights.set_readonly(false);
            let _ = std::fs::set_permissions(&self.0, rights);
        }
    }
}

/// A refusal on the temporary file's folder (it carries the folder's path, not the file's) keeps the system's words: it
/// is not the game holding the table.
#[test]
fn a_refusal_on_the_folder_is_not_called_a_held_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Item.SData");
    let denied = studio_formats::FormatError::io(dir.path(), std::io::Error::from_raw_os_error(5));
    let said = super::refused_rename(&file, denied);
    assert_eq!(said.code, "io", "{}", said.message);
    assert!(
        !said.message.contains("another program"),
        "{}",
        said.message
    );
}
