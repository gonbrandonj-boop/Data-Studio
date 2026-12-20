//! The faces an old client has for its NPCs: the pictures of its own `interface\NpcFace` folder, each named by the
//! number an `NpcQuest.SData` keeps as the Portrait model, for the record editor's face picker (`FacePicker.tsx`).
//! Read-only, and only from the client asked for: never from a project's packs or another open client.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::looks::in_client;
use studio_formats::tables::looks::npc_face_path;
use studio_formats::texture::import::header_size;
use tauri::AppHandle;
use tauri::ipc::Response;

use super::changes::{self, AfterSave, COPIES, ChangeList};
use crate::commands::legacy_models::entry_at;
use crate::commands::legacy_stage::client;
use crate::commands::table_assets::first_atlas_png;
use crate::error::{CommandError, CommandResult};
use crate::file_io::read_source;
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

const FACES: &str = r"interface\npcface\";

/// The numbers the files of `interface\NpcFace` are named by, among the lower-case entry names `names`: `38.tga` is 38. A
/// file of another folder, or of a folder inside it, or named by no number, is none.
fn named_faces<'a>(names: impl Iterator<Item = &'a str>) -> BTreeSet<u16> {
    names
        .filter_map(|name| name.strip_prefix(FACES))
        .filter_map(|file| {
            let digits = file
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(file.len());
            file[..digits].parse().ok()
        })
        .collect()
}

/// A face of the samples is a file under 100 KB of at most 128 x 128 pixels: far more is no face, and not read for one.
const MAX_BYTES: u64 = 4 << 20;
const MAX_SIDE: u32 = 1024;

/// Every Portrait model the old client `archive_id` has a picture for, in order.
#[tauri::command]
pub async fn legacy_npc_faces(app: AppHandle, archive_id: u64) -> CommandResult<Vec<u16>> {
    on_state(&app, move |state| faces(state, archive_id)).await
}

/// The picture the old client `archive_id` shows for the Portrait model `model`, as PNG.
#[tauri::command]
pub async fn legacy_npc_face(
    app: AppHandle,
    archive_id: u64,
    model: i64,
) -> CommandResult<Response> {
    on_state(&app, move |state| face_png(state, archive_id, model))
        .await
        .map(Response::new)
}

/// A client's files as its change list leaves them.
struct Now<'a> {
    archive: &'a OpenArchive,
    work: &'a Path,
    /// `None`: nothing is changed, so every file is where the client has it.
    after: Option<AfterSave<'a>>,
}

/// Where a face's bytes are: an entry of the client, or a copy the change list adds.
enum Place {
    Entry(usize),
    Added(PathBuf),
}

impl<'a> Now<'a> {
    fn of(archive: &'a OpenArchive, work: &'a Path, list: &'a ChangeList) -> CommandResult<Self> {
        let after = match list.changes.is_empty() {
            true => None,
            false => Some(changes::after_save(
                archive.pack.client().index(),
                &list.changes,
            )),
        };
        Ok(Self {
            archive,
            work,
            after,
        })
    }

    /// The lower-case names of the files in the faces' folder.
    fn names(&self) -> Vec<String> {
        let shown = |path: &[u8]| in_client(&decode_ansi(path)).to_ascii_lowercase();
        let after = self.after.as_ref();
        let stays = |entry: usize| after.is_none_or(|a| !a.moved.contains_key(&entry));
        let mut names: Vec<String> = (self.archive.rows.iter())
            .filter(|row| stays(row.index))
            .map(|row| in_client(&row.name_lower).to_owned())
            .collect();
        if let Some(after) = after {
            names.extend(after.moved.values().flatten().map(|p| shown(p)));
            names.extend(after.added.iter().map(|(p, _)| shown(p)));
        }
        names.retain(|name| name.starts_with(FACES));
        names
    }

    fn find(&self, path: &str) -> Option<Place> {
        let kept = || entry_at(self.archive, path);
        let Some(after) = &self.after else {
            return kept().map(Place::Entry);
        };
        let named = |p: &[u8]| in_client(&decode_ansi(p)).eq_ignore_ascii_case(path);
        if let Some((_, copy)) = after.added.iter().rev().find(|(p, _)| named(p)) {
            return Some(Place::Added(self.work.join(COPIES).join(&copy.file)));
        }
        (after.moved.iter())
            .find(|(_, now)| now.as_deref().is_some_and(named))
            .map(|(&entry, _)| entry)
            .or_else(|| kept().filter(|entry| !after.moved.contains_key(entry)))
            .map(Place::Entry)
    }
}

/// Those of `paths` (in the client) the client does not have once its change list is saved.
pub(super) fn missing(
    state: &AppState,
    archive: &OpenArchive,
    mut paths: Vec<String>,
) -> CommandResult<Vec<String>> {
    let work = changes::work_of(state, archive)?;
    let list = changes::looked_at(archive, &work)?;
    let now = Now::of(archive, &work, &list)?;
    paths.retain(|path| now.find(path).is_none());
    Ok(paths)
}

fn faces(state: &AppState, archive_id: u64) -> CommandResult<Vec<u16>> {
    let archive = client(state, archive_id)?;
    let work = changes::work_of(state, &archive)?;
    let list = changes::looked_at(&archive, &work)?;
    let now = Now::of(&archive, &work, &list)?;
    let names = now.names();
    if names.is_empty() {
        return Err(CommandError::not_found(
            "This client has no interface\\NpcFace folder with pictures, so there is no face to choose from. The \
             Portrait model can still be typed as a number.",
        ));
    }
    // A name only starts with its number (`38 .tga`): the client's lookup says whether it loads a picture for it.
    Ok(named_faces(names.iter().map(String::as_str))
        .into_iter()
        .filter(|&n| npc_face_path(n.into()).is_ok_and(|path| now.find(&path).is_some()))
        .collect())
}

fn face_png(state: &AppState, archive_id: u64, model: i64) -> CommandResult<Vec<u8>> {
    let path = npc_face_path(model).map_err(|m| CommandError::new("invalid_input", m))?;
    let archive = client(state, archive_id)?;
    let work = changes::work_of(state, &archive)?;
    let list = changes::looked_at(&archive, &work)?;
    let missing = || CommandError::not_found(format!("{path} is not in this client"));
    let place = Now::of(&archive, &work, &list)?.find(&path);
    let (copy, entry) = match place.ok_or_else(missing)? {
        Place::Added(file) => (Some(file), None),
        Place::Entry(entry) => (state.staged_replacement(archive_id, entry), Some(entry)),
    };
    let too_large = || {
        CommandError::new(
            "invalid_data",
            format!("{path} is too large for a face, so it is not shown"),
        )
    };
    let size = match (&copy, entry.and_then(|e| archive.rows.get(e))) {
        (Some(file), _) => std::fs::metadata(file).map_or(0, |m| m.len()),
        (None, row) => row.map_or(0, |row| row.size),
    };
    if size > MAX_BYTES {
        return Err(too_large());
    }
    let bytes = match (&copy, entry) {
        (Some(copy), _) => read_source(copy)?,
        (None, Some(entry)) => archive.pack.read_entry(entry)?,
        (None, None) => return Err(missing()),
    };
    // A packed picture of a few bytes can be of any size.
    if header_size(&bytes).is_some_and(|(width, height)| width.max(height) > MAX_SIDE) {
        return Err(too_large());
    }
    first_atlas_png([(path.clone(), Ok(bytes))]).unwrap_or_else(|| Err(missing()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use studio_formats::tables::Step;
    use tauri::async_runtime::block_on;

    use super::*;
    use crate::commands::legacy_stage::tests::Opened;
    use crate::commands::model_choices::client_choices;
    use crate::commands::tables::open_table;

    /// The numbers the client's own lookup finds a picture for: no other name, no other kind of file, once each.
    #[test]
    fn a_clients_faces_are_the_numbered_pictures_of_its_own_folder() {
        let o = Opened::new();
        assert_eq!(faces(&o.state, o.id).unwrap(), [7, 38]);
        let png = face_png(&o.state, o.id, 38).unwrap();
        let be = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((be(16), be(20)), (3, 2));
        let e = face_png(&o.state, o.id, 9).unwrap_err();
        assert_eq!(e.code, "not_found");
        assert!(
            e.message
                .contains(r"interface\NpcFace\9.tga is not in this client"),
            "{}",
            e.message
        );
        assert!(face_png(&o.state, o.id, 65536).is_err());
    }

    #[test]
    fn a_client_without_the_folder_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(dir.path().join("profile"));
        let sah = crate::legacy::tests::client(&dir.path().join("EP4"), false);
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        let e = faces(&state, id).unwrap_err();
        assert_eq!(e.code, "not_found");
        assert_eq!(
            e.message,
            "This client has no interface\\NpcFace folder with pictures, so there is no face to choose from. The \
             Portrait model can still be typed as a number."
        );
        assert!(faces(&state, 999).is_err());
    }

    /// The faces are those the client has once its change list is saved: added, renamed and replaced ones with their new
    /// picture, none that is deleted.
    #[test]
    fn faces_follow_the_change_list() {
        use crate::legacy::{changes, import};
        let o = Opened::new();
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, width: u16| {
            let path = dir.path().join(name);
            std::fs::write(&path, crate::commands::legacy_stage::tests::tga(width, 2)).unwrap();
            path
        };
        let archive = client(&o.state, o.id).unwrap();
        let seen = changes::view(&o.state, o.id).unwrap().index_sha256;
        let at = |n: i64| entry_at(&archive, &npc_face_path(n).unwrap()).unwrap();
        let index = archive.pack.client().index();
        let folder = (changes::folder_paths(index).iter())
            .position(|p| p.to_ascii_lowercase().ends_with(b"npcface"))
            .unwrap();
        let width = |n: i64| {
            let png = face_png(&o.state, o.id, n).unwrap();
            u32::from_be_bytes(png[16..20].try_into().unwrap())
        };
        let added = file("50.tga", 5);
        import::import(&o.state, o.id, &seen, folder, &[added], &[], None).unwrap();
        import::replace(&o.state, o.id, &seen, at(38), &file("new.tga", 6)).unwrap();
        assert_eq!(faces(&o.state, o.id).unwrap(), [7, 38, 50]);
        assert_eq!((width(50), width(38)), (5, 6));
        changes::rename(
            &o.state,
            o.id,
            &seen,
            changes::Target::File(at(38)),
            "60.tga",
        )
        .unwrap();
        changes::delete(&o.state, o.id, &seen, &[at(7)], &[]).unwrap();
        assert_eq!(faces(&o.state, o.id).unwrap(), [50, 60]);
        assert_eq!(width(60), 6);
        for gone in [7, 38] {
            let e = face_png(&o.state, o.id, gone).unwrap_err();
            assert_eq!(e.code, "not_found");
        }
        changes::delete(&o.state, o.id, &seen, &[], &[folder]).unwrap();
        assert!(faces(&o.state, o.id).is_err());
    }

    /// A face is a small picture: a file far larger is not read whole for a tile.
    #[test]
    fn a_picture_far_too_large_for_a_face_is_refused() {
        let o = Opened::new();
        let archive = client(&o.state, o.id).unwrap();
        let at = entry_at(&archive, r"interface\NpcFace\38.tga").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.tga");
        std::fs::write(&path, vec![0; MAX_BYTES as usize + 1]).unwrap();
        let seen = crate::legacy::changes::view(&o.state, o.id).unwrap();
        crate::legacy::import::replace(&o.state, o.id, &seen.index_sha256, at, &path).unwrap();
        let e = face_png(&o.state, o.id, 38).unwrap_err();
        assert!(e.message.contains("too large for a face"), "{}", e.message);
        // Few bytes, and far too wide by the header, whatever the format.
        let tga = crate::commands::legacy_stage::tests::tga(2, 2);
        let patched = |start: &[u8], at: usize, width: &[u8]| {
            let mut bytes = vec![0; 200];
            bytes[..start.len()].copy_from_slice(start);
            bytes[at..at + width.len()].copy_from_slice(width);
            bytes
        };
        let mut kinds: Vec<Vec<u8>> = [1, 2, 3, 9, 10, 11]
            .map(|kind| {
                let mut bytes = tga.clone();
                bytes[2] = kind;
                if kind % 8 == 1 {
                    // A colour map of one 24-bit colour.
                    (bytes[1], bytes[5], bytes[7], bytes[16]) = (1, 1, 24, 8);
                } else if kind % 8 == 3 {
                    bytes[16] = 8;
                }
                if kind % 8 != 2 {
                    bytes[17] = 0x20;
                }
                bytes[12..14].copy_from_slice(&60_000u16.to_le_bytes());
                bytes
            })
            .into();
        let wide = 60_000u32;
        let mut bmp = patched(b"BM", 18, &wide.to_le_bytes());
        (bmp[14], bmp[22], bmp[26], bmp[28]) = (40, 2, 1, 24);
        let mut dds = patched(b"DDS ", 16, &wide.to_le_bytes());
        dds[12] = 2;
        kinds.extend([bmp, dds, patched(b"GIF89a", 6, &60_000u16.to_le_bytes())]);
        for bytes in kinds {
            std::fs::write(&path, &bytes).unwrap();
            let seen = crate::legacy::changes::view(&o.state, o.id).unwrap();
            crate::legacy::import::replace(&o.state, o.id, &seen.index_sha256, at, &path).unwrap();
            let e = face_png(&o.state, o.id, 38).unwrap_err();
            let said = e.message.contains("too large for a face");
            assert!(said, "{:?}: {}", &bytes[..4], e.message);
        }
    }

    /// Four real clients (`STUDIO_LEGACY_SAMPLES`, read only): each has faces, every one of them decodes, and the
    /// Portrait models of its NPCs are what those faces are named by.
    #[test]
    #[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
    fn the_samples_npcs_name_faces_of_their_own_client() {
        let Some(samples) = crate::legacy::real_tests::samples() else {
            return;
        };
        for name in ["EP4", "EP5", "EP6", "EP8"] {
            let dir = tempfile::tempdir().unwrap();
            let mut state = AppState::default();
            state.profile = Some(dir.path().join("profile"));
            let sah = samples.join(name).join("data.sah");
            let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
            let found = faces(&state, id).unwrap();
            let bad: Vec<_> = found
                .iter()
                .filter(|&&n| face_png(&state, id, n.into()).is_err())
                .collect();
            let archive = client(&state, id).unwrap();
            let quests = entry_at(&archive, r"Npc\NpcQuest.SData").unwrap();
            let table = block_on(open_table(&state, id, quests)).unwrap().table_id;
            let npcs = [Step::Field("npcs".to_owned())];
            let used: Vec<u16> = client_choices(&state, table, &npcs, 0, &[])
                .unwrap()
                .models
                .iter()
                .filter(|m| m.uses > 0)
                .map(|m| u16::try_from(m.model).unwrap())
                .collect();
            let bare: Vec<_> = used.iter().filter(|n| !found.contains(n)).collect();
            println!(
                "{name}: {} faces, not decoded {bad:?}; of {} models its NPCs use, no face: {bare:?}",
                found.len(),
                used.len()
            );
            assert!(found.len() > 100 && bad.is_empty(), "{name}: {bad:?}");
            // Episode 8's has models newer than its pictures.
            assert!(bare.len() * 4 < used.len(), "{name}");
        }
    }

    /// Only the files of the face folder itself name faces, by the number their name starts with.
    #[test]
    fn the_face_folder_names_faces_by_their_number() {
        let names = [
            r"interface\npcface\38.tga",
            r"interface\npcface\1200.dds",
            r"interface\npcface\frame.tga",
            r"interface\npcface\old\1300.tga",
            r"interface\icon\1400.tga",
            r"interface\npcface\70000.tga",
        ];
        assert_eq!(
            super::named_faces(names.into_iter()),
            std::collections::BTreeSet::from([38, 1200])
        );
    }
}
