//! An Episode 8 file opened from an old client's archive is paired with the copy of the file
//! beside it that the game reads, and refused in words where the studio
//! cannot tell which copy that is.
#![allow(clippy::unwrap_used)]

use studio_formats::sah::name_hash;
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::tests::{Folders, client_of, entry, state};
use crate::commands::legacy_open::open;
use crate::commands::tables::{open_table, with_doc};
use crate::error::CommandResult;

const DATA: &str = "DBMonsterData.SData";
const TEXTS: &str = "DBMonsterText_USA.SData";

/// An Episode 8 file (not enveloped): 128 bytes, the columns (a length and the UTF-16 name), the rows of `i64` cells.
pub(in crate::legacy) fn ep8(columns: &[&str], rows: &[&[i64]]) -> Vec<u8> {
    let mut out = vec![0; 0x80];
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    out.extend(
        rows.iter()
            .flat_map(|r| r.iter())
            .flat_map(|c| c.to_le_bytes()),
    );
    out
}

/// One monster.
pub(in crate::legacy) fn monsters() -> Vec<u8> {
    ep8(
        &["id", "hp", "level", "only_ep8", "image"],
        &[&[0, 70_000, 3, 999, 1]],
    )
}

/// The text file that names monster 0 `name`.
pub(in crate::legacy) fn names(name: &[u8]) -> Vec<u8> {
    let mut out = ep8(&["id", "name"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&0i64.to_le_bytes());
    out.extend_from_slice(&(name.len() as u32).to_le_bytes());
    out.extend_from_slice(name);
    out
}

/// The name of the first monster of `DBMonsterData.SData` opened from an old client whose index lists `folders`.
fn first_name(folders: &Folders<'_>) -> CommandResult<String> {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client = client_of(&dir.path().join("EP8"), folders);
    let id = open(&state, &client).unwrap().id;
    let info = block_on(open_table(
        &state,
        id,
        entry(&state, id, &format!(r"Ep8\{DATA}")),
    ))?;
    // Paired with its texts, it is edited in a client: the two are saved together.
    assert!(info.editable && info.read_only_reason.is_none(), "{info:?}");
    with_doc(&state, info.table_id, |doc| {
        let list = [Step::Field("monsters".to_owned())];
        let view = doc.session.view(&list, 0, 1, "", None, None)?;
        let at = view
            .columns
            .iter()
            .position(|c| c.key == "display_name")
            .unwrap();
        Ok(view.rows[0].cells[at].text.clone())
    })
}

#[test]
fn a_text_file_held_once_is_paired() {
    let files = vec![(DATA, monsters()), (TEXTS, names(b"Only"))];
    assert_eq!(first_name(&[("Ep8", files)]).unwrap(), "Only");
}

/// A file held twice in one folder: the game keeps the later copy.
#[test]
fn a_text_file_held_twice_is_paired_through_the_later_copy_the_game_reads() {
    let files = vec![
        (DATA, monsters()),
        (TEXTS, names(b"Earlier")),
        (TEXTS, names(b"Later")),
    ];
    assert_eq!(first_name(&[("Ep8", files)]).unwrap(), "Later");
}

/// Another file of the folder whose name has the same 32-bit hash: the game reads that one under the text file's name,
/// which no table is, so the table is refused.
#[test]
fn a_text_file_whose_name_the_game_gives_another_file_is_refused() {
    let other = "DBMonsterText_USA.SDau@";
    assert_eq!(name_hash(TEXTS.as_bytes()), name_hash(other.as_bytes()));
    let files = vec![
        (DATA, monsters()),
        (TEXTS, names(b"Earlier")),
        (other, b"not a table".to_vec()),
    ];
    let why = first_name(&[("Ep8", files)]).unwrap_err();
    assert_eq!(why.code, "invalid_data", "{why:?}");
    assert!(why.message.contains(other), "{}", why.message);
    assert!(
        why.message.contains("nothing was opened"),
        "{}",
        why.message
    );
}

/// A folder the index lists twice: the game drops the earlier listing's files, which the
/// studio's index does not follow, so the table is refused.
#[test]
fn a_folder_listed_twice_is_refused() {
    let folders = [
        ("Ep8", vec![(DATA, monsters())]),
        ("Ep8", vec![(TEXTS, names(b"Later"))]),
    ];
    let why = first_name(&folders).unwrap_err();
    assert_eq!(why.code, "invalid_data", "{why:?}");
    assert!(why.message.contains("more than once"), "{}", why.message);
    assert!(
        why.message.contains("nothing was opened"),
        "{}",
        why.message
    );
}
