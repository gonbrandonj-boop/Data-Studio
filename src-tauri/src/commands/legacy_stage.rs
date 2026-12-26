//! An old client's item and monster pages draw the row's model and icon from that client's own
//! archive (`data.sah`/`data.saf`), with no project. The row asks for its files as the game client finds them
//! ([`studio_formats::legacy::looks`]); each mesh is read by the model readers ([`super::legacy_models`]) and the
//! parts are kept as one model viewer document, so `model_frame`, `model_texture` and `model_close` work on it. The
//! icon is a cell of the client's own `interface\icon` atlas. A row of the client's own `.MON`, `.ITM`, `.MLT`
//! or `.ALT` draws too, a row's clips (`.ANI`, [`studio_formats::legacy::ani`]) pose its parts, and a clip opens by
//! itself. An item worn on a body is drawn on a whole character, on the body the page picks among those that
//! may wear it. Nothing here writes.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::legacy::hold;
use studio_formats::legacy::looks::{self, Part};
use studio_formats::legacy::uses::in_ani6;
use studio_formats::legacy::{self, Reader, ani, mesh, reader_of};
use studio_formats::model::{
    AssemblyPart, HeldAt, PreviewModel, assemble_held, asset_ref, sample, to_right_handed,
};
use studio_formats::tables::looks::{Body, ItemLook};
use studio_formats::tables::session::{FieldEdit, Session};
use studio_formats::tables::{Path as ListPath, Step, TableDocument};
use tauri::AppHandle;
use tauri::ipc::Response;

use crate::commands::legacy_models::{describe, locate, read, shown_now};
use crate::commands::models::{Decoded, ModelDoc, ModelInfo, model_info, read_bytes};
use crate::commands::table_assets::{atlas_paths, first_atlas_png};
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::legacy::ani6;
use crate::legacy::row_files::entry_now;
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

#[cfg(test)]
mod costume_row_tests;
#[cfg(test)]
mod held_tests;
pub(crate) mod kept;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod transform_row_tests;
#[cfg(test)]
mod transform_weapon_tests;
#[cfg(test)]
mod weapon_skin_row_tests;

/// What an old client's row draws: its meshes in the client `archive_id`, the first one's entry and name, the alpha
/// byte the stage draws by, what kind of thing it is (the stage turns a held weapon one way, a body another) and
/// notes on how it is drawn.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientTarget {
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    pub alpha: Option<u8>,
    pub kind: &'static str,
    pub parts: Vec<Part>,
    pub notes: Vec<String>,
    /// The clips in the client that move it, the idle one first; for a `clip`, the clip at `entry`.
    pub clips: Vec<String>,
    /// Worn on a body: a part keeps only the bones it uses ([`assemble`]).
    pub worn: bool,
    /// An item worn on a body: its look and the body it is drawn on.
    pub look: Option<(ItemLook, Body)>,
    /// The bodies the page may draw it on instead: those that may wear it, the first one first; none, no choice.
    pub bodies: Vec<Body>,
    /// Of an item worn on a body, why this body draws nothing (`parts` empty), in words: the look and the bodies stay.
    pub refused: Option<String>,
    /// A weapon or shield drawn held: the character that holds it (`kind` is `equipped`). Its `clips` are then the
    /// one it stands ready in, first, and those it attacks with; `bodies`, the characters that may hold it.
    pub held_by: Option<Body>,
    /// The row is a weapon's or a shield's: the page may ask for it in a character's hand.
    pub can_hold: bool,
}

/// The model an old client's item or monster row draws, read from the client the table was opened from. `draft`: the
/// record editor's values, as if they were written. `body`: of an item worn on a body, the one picked to wear it.
/// `skin`: of a weapon skin, the model the model picker looks at and the faction it is drawn for. `held`: a weapon
/// or shield drawn in the hand of a character (`body`, else the first that may hold it) instead of alone.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn legacy_table_model(
    app: AppHandle,
    table_id: u64,
    list: ListPath,
    row: usize,
    draft: Option<Vec<FieldEdit>>,
    body: Option<Body>,
    skin: Option<SkinLook>,
    held: Option<bool>,
) -> CommandResult<ClientTarget> {
    on_state(&app, move |state| {
        let draft = draft.unwrap_or_default();
        let skin = skin.unwrap_or_default();
        match held {
            // A row no hand holds is drawn as it is: the page keeps the wish from row to row.
            Some(true) => match held_at(state, table_id, &list, row, &draft, body, skin)? {
                Some(held) => Ok(held),
                None => looked_at(state, table_id, &list, row, &draft, body, skin),
            },
            _ => looked_at(state, table_id, &list, row, &draft, body, skin),
        }
    })
    .await
}

/// How a weapon skin is drawn: `model`, the model the picker looks at, drawn instead of its row's; `fury`, of a skin
/// both factions use, drawn as the Union of Fury (or, `false`, the Alliance of Light) sees it.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct SkinLook {
    pub model: Option<u32>,
    pub fury: Option<bool>,
}

/// Opens what [`legacy_table_model`] found as one model viewer document.
#[tauri::command]
pub async fn legacy_model_open_parts(
    app: AppHandle,
    archive_id: u64,
    parts: Vec<Part>,
) -> CommandResult<ModelInfo> {
    on_state(&app, move |state| open_parts(state, archive_id, &parts)).await
}

/// Poses the parts [`legacy_model_open_parts`] opened as `model_id` by the clip `clip` of the client `archive_id` at
/// `seconds`: the document then draws them so. The clip's length in seconds.
#[tauri::command]
pub async fn legacy_model_pose_parts(
    app: AppHandle,
    model_id: u64,
    archive_id: u64,
    parts: Vec<Part>,
    clip: String,
    seconds: f32,
    worn: bool,
) -> CommandResult<f32> {
    on_state(&app, move |state| {
        pose_parts(state, model_id, archive_id, &parts, &clip, seconds, worn)
    })
    .await
}

/// The poses of `parts` through the clip `clip` of the client `archive_id`, for a picture that plays it without asking
/// for every frame: u32 poses, u32 frames of the clip (its last frame's number), u32 frames from one pose to the next,
/// u32 meshes, each mesh's u32 vertex count; then pose after pose, mesh after mesh, the positions and then the normals
/// (three f32 a vertex each), as `model_frame` gives them after [`legacy_model_pose_parts`]. Pose k is the game's frame
/// `k * step`; no more than `most` poses are given.
#[tauri::command]
pub async fn legacy_model_clip_poses(
    app: AppHandle,
    archive_id: u64,
    parts: Vec<Part>,
    clip: String,
    most: u32,
) -> CommandResult<Response> {
    on_state(&app, move |state| {
        clip_poses(state, archive_id, &parts, &clip, most)
    })
    .await
    .map(Response::new)
}

/// Opens the clip at `entry` of the old client `archive_id` (`.ANI`) in the model viewer.
#[tauri::command]
pub async fn legacy_clip_open(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<ModelInfo> {
    on_state(&app, move |state| open_clip(state, archive_id, entry)).await
}

/// The open clip view `model_id` given its clip as it is now ([`clip_view`]): a view shows a clip document's steps
/// by asking this after each.
#[tauri::command]
pub async fn legacy_clip_reshow(app: AppHandle, model_id: u64) -> CommandResult<ModelInfo> {
    on_state(&app, move |state| reshow_clip(state, model_id)).await
}

/// An icon atlas of the old client `archive_id` as PNG: `interface\icon\<file>`, else `fallback` (the client loads the
/// fallback only into a slot `file` left empty).
#[tauri::command]
pub async fn legacy_icon_atlas(
    app: AppHandle,
    archive_id: u64,
    file: String,
    fallback: Option<String>,
) -> CommandResult<Response> {
    on_state(&app, move |state| {
        icon_png(state, archive_id, &file, fallback.as_deref())
    })
    .await
    .map(Response::new)
}

/// The words of a row the game draws nothing for.
fn not_drawn(why: impl AsRef<str>) -> CommandError {
    CommandError::new("invalid_input", format!("Not drawn: {}.", why.as_ref()))
}

/// The open archive `id`, which must be an old client.
pub(crate) fn client(state: &AppState, id: u64) -> CommandResult<Arc<OpenArchive>> {
    let archive = state.archive(id)?;
    Ok(archive)
}

/// The table at `path` of the client `archive_id` as the game reads it: an open one as it is now, else the staged
/// bytes, else the archive's; `None` when the client has no such file.
pub(crate) fn client_table(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    archive_id: u64,
    path: &str,
) -> Result<Option<Arc<TableDocument>>, String> {
    let Some(entry) = entry_now(state, archive, path) else {
        return Ok(None);
    };
    let open = state
        .tables()
        .values()
        .any(|d| d.archive_id == archive_id && d.entry == entry);
    // An open table is read as it is now; any other is the same while the client and its change list are, and while
    // the page it is read in before its own texts are asked is: one chosen for the table by hand, else its client's.
    let now = crate::legacy::route::page_of::of_table(state, archive_id, entry);
    let page = format!("{:?} {:?}", now.page, now.from);
    let key = (!open)
        .then(|| kept::Key::of(state, archive, archive_id, entry, page))
        .flatten();
    TABLES
        .or_read(key, || table_at(state, archive, archive_id, entry))
        .map(Some)
        .map_err(|e| format!("{path} does not read: {e}"))
}

/// The client tables kept once read: the bodies' lists (a costume is drawn from a list per part of each body that
/// wears it, about 80 for one faction), a costume table and a monster table, for a few clients.
static TABLES: kept::Kept<TableDocument> = kept::Kept::new(128);
/// The meshes kept once read: a few bodies' parts.
static MESHES: kept::Kept<legacy::Opened> = kept::Kept::new(64);

/// [`client_table`] of the entry `entry`.
pub(crate) fn table_at(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    archive_id: u64,
    entry: usize,
) -> Result<TableDocument, String> {
    with_table(state, archive, archive_id, entry, |s| s.doc.clone())
}

/// [`table_at`], and the code page its texts are shown in: an open table's own, else the one it opens in
/// ([`crate::legacy::route::page_of`]). A reader that shows a table's names shows them in this page, as the table does.
pub(crate) fn table_told(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    archive_id: u64,
    entry: usize,
) -> Result<(TableDocument, studio_formats::tables::text::CodePage), String> {
    with_table(state, archive, archive_id, entry, |s| {
        (s.doc.clone(), s.code_page)
    })
}

/// What `look` reads in the client's table at `entry` as it is now: an open one with its edits, else the change list's
/// copy, else the pack's. An open table is looked at while the open tables are held: `look` asks nothing of them.
pub(crate) fn with_table<T>(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    archive_id: u64,
    entry: usize,
    look: impl FnOnce(&Session) -> T,
) -> Result<T, String> {
    {
        let tables = state.tables();
        let mut open = tables.values();
        if let Some(doc) = open.find(|d| d.archive_id == archive_id && d.entry == entry) {
            return Ok(look(&doc.session));
        }
    }
    let read = || -> CommandResult<Session> {
        let bytes = read_bytes(archive, entry, state.staged_replacement(archive_id, entry))?;
        let route = crate::legacy::route::Entry::of(state, archive_id, archive, entry)?;
        Ok(route.open(bytes)?.0)
    };
    read().map(|s| look(&s)).map_err(|e| e.message)
}

/// [`legacy_table_model`] on the app state.
#[cfg(test)]
pub(crate) fn target(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
    draft: &[FieldEdit],
    body: Option<Body>,
) -> CommandResult<ClientTarget> {
    looked_at(state, table_id, list, row, draft, body, SkinLook::default())
}

/// [`target`], a weapon skin drawn as `skin` says ([`legacy_table_model`]).
pub(crate) fn looked_at(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
    draft: &[FieldEdit],
    body: Option<Body>,
    skin: SkinLook,
) -> CommandResult<ClientTarget> {
    let (archive_id, mut wanted, own) = asked(state, table_id, list, row, draft, skin)?;
    let archive = client(state, archive_id)?;
    // The body picked, any of them; one the game lets not wear the
    // item (`Body::may_wear`) is drawn as picked, and said so.
    let mut foreign = false;
    if let (
        looks::Wanted::Look {
            body: on,
            bodies: Some(bodies),
            ..
        },
        Some(body),
    ) = (&mut wanted, body)
    {
        foreign = !bodies.contains(&body);
        *on = body;
    }
    // A body part list's own row is drawn from the list as the record editor has it, draft and all; a costume
    // table's own row from that table, whichever of the two costume tables the game of this client reads: while a
    // costume table that is not Episode 8's own is the one open, Episode 8's is not there for the look and the open
    // one stands for the older file, so the row is found as that file keeps its rows.
    let mut tables = |path: &str| match &own {
        Some((title, doc)) if path.eq_ignore_ascii_case(looks::in_client(title)) => {
            Ok(Some(doc.clone()))
        }
        Some((_, doc)) if doc.schema_id == *b"DLCL" && path == looks::EP8_COSTUMES => Ok(None),
        Some((_, doc)) if doc.schema_id == *b"DLCL" && path == looks::COSTUMES => {
            Ok(Some(doc.clone()))
        }
        _ => client_table(state, &archive, archive_id, path),
    };
    // Whether the page may ask for it in a character's hand ([`held_at`]).
    let title = with_doc(state, table_id, |doc| Ok(doc.title.clone()))?;
    let can_hold = hand_holds(&wanted, looks::in_client(&title));
    let drawn =
        resolve(state, &archive, archive_id, &wanted, &mut tables).and_then(|mut target| {
            target.can_hold = can_hold;
            bones_fit(state, &archive, archive_id, &target)?;
            target
                .notes
                .extend(foreign.then(|| NOT_A_WEARER.to_owned()));
            target
                .notes
                .extend(costume_notes(state, &archive, &own, row));
            Ok(target)
        });
    // An item worn on a body keeps its look and the bodies that may wear it when this body refuses it, so the page's
    // body bar stays and another may be picked.
    match (drawn, wanted) {
        (
            Err(e),
            looks::Wanted::Look {
                look,
                body,
                bodies: Some(bodies),
            },
        ) => {
            // With nothing drawn the page shows the refusal alone: what explains it is said in it.
            let mut why = vec![e.message];
            why.extend(foreign.then(|| NOT_A_WEARER.to_owned()));
            why.extend(looks::row_gaps(&look, &body, &mut tables));
            why.extend(costume_notes(state, &archive, &own, row));
            Ok(ClientTarget {
                archive_id,
                entry: 0,
                title: String::new(),
                alpha: None,
                kind: kind_of(&look),
                parts: Vec::new(),
                notes: Vec::new(),
                clips: Vec::new(),
                worn: true,
                look: Some((look, body)),
                bodies,
                refused: Some(why.join(" ")),
                held_by: None,
                can_hold,
            })
        }
        (drawn, _) => drawn,
    }
}

/// Whether what `wanted` draws is something a hand holds ([`held_at`]): a weapon's or a shield's row, or a row of a
/// weapon or shield table itself (`own`: the open table's path in the client).
fn hand_holds(wanted: &looks::Wanted, own: &str) -> bool {
    match wanted {
        looks::Wanted::Own { kind: "held", .. } => hold::is_held(own),
        looks::Wanted::Weapon { table, .. }
        | looks::Wanted::Skin { table, .. }
        | looks::Wanted::Sided { table, .. } => hold::is_held(table),
        _ => false,
    }
}

/// The words for a character picked to hold an item that the game lets not hold it.
const NOT_A_HOLDER: &str = "In the game, a character of this race, sex and class cannot equip this item: it is shown \
     in this one's hand only because it was picked.";

/// [`looked_at`] for a weapon or a shield drawn in the hand of a character, as the game draws it equipped
/// ([`looks::held_on`]): on `body`, else on the first character that may hold it. `None`: the row is nothing a hand
/// holds.
pub(crate) fn held_at(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
    draft: &[FieldEdit],
    body: Option<Body>,
    skin: SkinLook,
) -> CommandResult<Option<ClientTarget>> {
    let (archive_id, wanted, _) = asked(state, table_id, list, row, draft, skin)?;
    let archive = client(state, archive_id)?;
    let at = [list, &[Step::Index(row)]].concat();
    // Who may hold it, and the open table's path in the client (its title).
    let (bodies, title) = with_doc(state, table_id, |doc| {
        let ask = |s: &Session| {
            let schema_id = s.rules.map_or("", |r| r.schema_id);
            looks::holders(schema_id, &s.doc.schema, &s.doc.root, list, row)
        };
        Ok((doc.session.with_draft(&at, draft, ask).0, doc.title.clone()))
    })?;
    let by = body.or(bodies.first().copied()).unwrap_or_default();
    let mut tables = |path: &str| client_table(state, &archive, archive_id, path);
    // A weapon or shield table's own row is held as an item's row of that table is.
    let own = looks::in_client(&title);
    if !hand_holds(&wanted, own) {
        return Ok(None);
    }
    let drawn = match &wanted {
        looks::Wanted::Own { drawn, .. } => looks::held_item(drawn.clone(), own, &by, &mut tables),
        _ => looks::held_on(&wanted, &by, &mut tables),
    };
    let foreign = !bodies.contains(&by);
    let about = ("equipped", None, bodies.clone());
    let held = drawn.map_err(not_drawn).and_then(|drawn| {
        let mut target = settle(state, &archive, archive_id, drawn, about, Some(by))?;
        // The hand is a bone of each motion: one that moves fewer bones has no hand. Only the headers are read.
        // Without the one it stands in nothing is drawn; an attack without it is left out, and said.
        let hand = (target.parts.iter())
            .filter_map(|p| p.hold)
            .map(|h| usize::from(h.bone))
            .max();
        if let Some(hand) = hand {
            let mut kept = Vec::new();
            for (i, clip) in std::mem::take(&mut target.clips).into_iter().enumerate() {
                let at = (ani::HEAD, ani::bones as Bones);
                let read = bones_of(state, &archive, archive_id, &clip, at, |e| {
                    format!("{clip}: {e}")
                });
                // An attack whose file does not read is left out like one the client lacks; the motion it stands
                // in must read.
                let bones = match read {
                    Ok(bones) => bones,
                    Err(e) if i > 0 => {
                        target.notes.push(format!("{}: it is left out.", e.message));
                        continue;
                    }
                    Err(e) => return Err(e),
                };
                let why = format!(
                    "{clip} moves {bones} bones and the game holds this item at bone {hand} of the motion"
                );
                match (bones > hand, i) {
                    (true, _) => kept.push(clip),
                    (false, 0) => return Err(not_drawn(why)),
                    (false, _) => target.notes.push(format!("{why}: it is left out.")),
                }
            }
            target.clips = kept;
        }
        target
            .notes
            .extend(foreign.then(|| NOT_A_HOLDER.to_owned()));
        Ok(target)
    });
    // A character that cannot hold it keeps the page's choice of another: who was asked and who may, with the reason
    // in place of the parts (as an item no body wears: `looked_at`).
    Ok(Some(held.unwrap_or_else(|e| {
        let mut why = vec![e.message];
        why.extend(foreign.then(|| NOT_A_HOLDER.to_owned()));
        ClientTarget {
            archive_id,
            entry: 0,
            title: String::new(),
            alpha: None,
            kind: "equipped",
            parts: Vec::new(),
            notes: Vec::new(),
            clips: Vec::new(),
            worn: true,
            look: None,
            bodies,
            refused: Some(why.join(" ")),
            held_by: Some(by),
            can_hold: true,
        }
    })))
}

/// What the row asks for and the archive its table was opened from ([`wanted`]), a weapon skin and a row with a
/// model for each faction as `skin` says they are drawn ([`legacy_table_model`]). Refused in words when the row
/// draws nothing.
fn asked(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
    draft: &[FieldEdit],
    skin: SkinLook,
) -> CommandResult<(u64, looks::Wanted, Own)> {
    let (archive_id, wanted, own) = wanted(state, table_id, list, row, draft)?;
    let mut wanted = wanted.map_err(not_drawn)?;
    // A skin both factions use is drawn as the faction asked for sees it; one of a faction, as that one.
    if let (Some(fury), looks::Wanted::Skin { skin: of, .. }) = (skin.fury, &mut wanted)
        && of.both
    {
        of.fury = fury;
    }
    // A row with a model for each faction is drawn as the faction asked for sees it: the Alliance of Light's
    // unless told.
    let sided = match &wanted {
        looks::Wanted::Sided { table, sides } => {
            let record = sides[usize::from(skin.fury == Some(true))].clone();
            let table = table.clone();
            Some(looks::Wanted::Weapon {
                table,
                record: record.map_err(not_drawn)?,
            })
        }
        _ => None,
    };
    if let Some(weapon) = sided {
        wanted = weapon;
    }
    // A skin's model looked at in the picker, before its DBWeaponSkinData row holds it.
    if let (Some(record), looks::Wanted::Skin { table, .. }) = (skin.model, &wanted) {
        if record == 0 {
            return Err(not_drawn(
                "a skin's model 0 draws the equipped weapon's own model, and the skin none",
            ));
        }
        let table = table.clone();
        wanted = looks::Wanted::Weapon { table, record };
    }
    Ok((archive_id, wanted, own))
}

/// The words for a body picked that the game lets not wear the item.
const NOT_A_WEARER: &str = "In the game, a character of this race, sex and class cannot wear this item: it is shown on \
     this body only because it was picked.";

/// The client loads no entity whose clip has fewer bones than one of its parts (`LoadEntityModelAt`): each clip it
/// loads is held to each part's mesh. Only the headers are read, when the row opens. A worn part keeps only the bones it uses, and a `.glb`
/// record is loaded before this check: neither is held to it.
// shortcut: a file broken past its header is refused when it is read whole (open or pose), so a file broken twice may
// name its later fault first; read the files whole here if that order ever matters.
fn bones_fit(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    target: &ClientTarget,
) -> CommandResult<()> {
    let parts: Vec<&Part> = target
        .parts
        .iter()
        .filter(|p| p.reader == Reader::Character)
        .collect();
    if target.worn || parts.is_empty() {
        return Ok(());
    }
    // The clips are read before the parts, as the client reads them; a refused one refuses the record.
    let mut fewest: Option<(usize, &str)> = None;
    for clip in &target.clips {
        let at = (ani::HEAD, ani::bones as Bones);
        let bones = bones_of(state, archive, archive_id, clip, at, |e| {
            format!("Entity animation {clip}: {e}")
        })?;
        if fewest.is_none_or(|(least, _)| bones < least) {
            fewest = Some((bones, clip));
        }
    }
    let Some((least, clip)) = fewest else {
        return Ok(());
    };
    for part in parts {
        let at = (mesh::HEAD, mesh::bones as Bones);
        let bones = bones_of(state, archive, archive_id, &part.mesh, at, |e| {
            format!("{}: {e}", part.mesh)
        })?;
        if least < bones {
            return Err(not_drawn(format!(
                "{clip} moves {least} of the {bones} bones of {}: Entity animation has fewer bones than its mesh",
                part.mesh
            )));
        }
    }
    Ok(())
}

/// A reader of a bone count from a file's first bytes and its whole size.
type Bones = fn(&[u8], usize) -> studio_formats::Result<usize>;

/// The bone count `bones` reads from the first `max` bytes of the client's file at `path` (its staged bytes when it
/// has some); refused with `words` on the reader's.
fn bones_of(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    path: &str,
    (max, bones): (usize, Bones),
    words: impl Fn(String) -> String,
) -> CommandResult<usize> {
    let entry = entry_now(state, archive, path)
        .ok_or_else(|| not_drawn(format!("{path} is not in this client")))?;
    let (head, size) = match state.staged_replacement(archive_id, entry) {
        Some(staged) => {
            let mut bytes = read_bytes(archive, entry, Some(staged))?;
            let size = bytes.len();
            bytes.truncate(max);
            (bytes, size)
        }
        None => {
            let head = archive.pack.read_entry_prefix(entry, max)?;
            let size = archive
                .pack
                .entries()
                .get(entry)
                .map_or(head.len() as u64, |e| e.size);
            (head, usize::try_from(size).unwrap_or(usize::MAX))
        }
    };
    bones(&head, size).map_err(|e| not_drawn(words(e.to_string())))
}

/// The table's own path and document, the draft in it.
type Own = Option<(String, Arc<TableDocument>)>;

/// What a costume table's own row `row` is drawn with that the game would not draw so: another record with its
/// costume model, which the game takes instead (an earlier one in the older file, a later one in Episode 8's table),
/// and Episode 8's own costume table beside this one.
fn costume_notes(state: &AppState, archive: &OpenArchive, own: &Own, row: usize) -> Vec<String> {
    let Some((title, doc)) = own.as_ref().filter(|(_, doc)| doc.schema_id == *b"DLCL") else {
        return Vec::new();
    };
    let newer = looks::EP8_COSTUMES;
    let is_newer = looks::in_client(title).eq_ignore_ascii_case(newer);
    let mut notes = Vec::new();
    if let Some(taken) = looks::costume_taken(&doc.schema, &doc.root, row, is_newer) {
        let side = if is_newer { "after" } else { "before" };
        notes.push(format!(
            "Row {taken} of this table has the same costume model {side} this one: the game takes that row, and it \
             is the one drawn."
        ));
    }
    let taken = looks::costume_taken(&doc.schema, &doc.root, row, is_newer).unwrap_or(row);
    if let Some(face) = looks::costume_face(&doc.schema, &doc.root, taken).filter(|_| is_newer) {
        notes.push(format!(
            "Face is {face} in the row the game takes, and the game does not read that column of this table: a \
             character in a costume keeps its own face. Face 0 is drawn here."
        ));
    }
    if !is_newer && entry_now(state, archive, newer).is_some() {
        notes.push(format!(
            "This client's game reads {newer} for its costumes, not this file: the row is drawn as this file has it."
        ));
    }
    notes
}

/// What row `row` of the list `list` of the open table `table_id` asks for, the draft in it, and the archive the table
/// was opened from; and a body part list's own document, which the row is drawn from.
pub(crate) fn wanted(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
    draft: &[FieldEdit],
) -> CommandResult<(u64, Result<looks::Wanted, String>, Own)> {
    let at = [list, &[Step::Index(row)]].concat();
    with_doc(state, table_id, |doc| {
        // A client table's title is its path in the client (`display_name`): its own rows name files beside it.
        let ask = |s: &studio_formats::tables::Session| {
            let schema_id = s.rules.map_or("", |r| r.schema_id);
            let wanted =
                looks::wanted(schema_id, &doc.title, &s.doc.schema, &s.doc.root, list, row);
            let own = matches!(schema_id, "MLT_" | "DLCL")
                .then(|| (doc.title.clone(), Arc::new(s.doc.clone())));
            (wanted, own)
        };
        let (wanted, own) = doc.session.with_draft(&at, draft, ask).0;
        Ok((doc.archive_id, wanted, own))
    })
}

/// The files `wanted` draws in the client `archive`, each checked there, its tables read with `tables`.
pub(crate) fn resolve(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    wanted: &looks::Wanted,
    tables: &mut looks::Tables<'_>,
) -> CommandResult<ClientTarget> {
    let drawn = looks::drawn(wanted, tables).map_err(not_drawn)?;
    let about = match wanted {
        looks::Wanted::Weapon { .. } | looks::Wanted::Skin { .. } | looks::Wanted::Sided { .. } => {
            ("held", None, Vec::new())
        }
        looks::Wanted::Look { look, body, bodies } => (
            kind_of(look),
            bodies.as_ref().map(|_| (*look, *body)),
            bodies.clone().unwrap_or_default(),
        ),
        looks::Wanted::Own { kind, .. } => (*kind, None, Vec::new()),
    };
    settle(state, archive, archive_id, drawn, about, None)
}

/// The stage's name for what is drawn, an item's look and the body it is worn on, and the bodies the page may draw
/// it on instead.
type About = (&'static str, Option<(ItemLook, Body)>, Vec<Body>);

/// The files of `drawn`, each checked in the client `archive`, as the stage's target. `held_by`: a weapon or shield
/// in the hand of that character ([`held_at`]), whose first clip, the one it stands in, the client must have.
fn settle(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    mut drawn: looks::Drawn,
    (kind, look, bodies): About,
    held_by: Option<Body>,
) -> CommandResult<ClientTarget> {
    let mut notes = drawn.notes;
    // An `.ALT`'s clips, a body's or its own row's, are where the client's game takes them (ps0032 0x40891d).
    if drawn.worn || drawn.parts.is_empty() {
        let ani6 = ani6::plays_ani6(archive);
        let played = |path| ani6::played(ani6, path);
        drawn.clips = drawn.clips.into_iter().map(played).collect();
        let first = drawn.clips.first();
        notes.extend(first.and_then(|path| ani6::words(state, archive, path)));
    }
    // A file the change list adds is drawn once the client is saved: files are read by their place in the client.
    let waits = |path: &str| crate::legacy::clone_skin::waits(state, archive_id, path);
    let missing = |path: &str| {
        not_drawn(match waits(path) {
            true => format!(
                "{path} is a new file in the change list: it is drawn once the client is saved"
            ),
            false => format!("{path} is not in this client"),
        })
    };
    let mut entry = None;
    let mut parts = Vec::with_capacity(drawn.parts.len());
    for (i, mut part) in drawn.parts.into_iter().enumerate() {
        let Some(at) = entry_now(state, archive, &part.mesh) else {
            // The body around a worn row: the game leaves a missing part out.
            if drawn.optional.contains(&i) {
                notes.push(format!(
                    "{} is not in this client: left out, as the game leaves it out.",
                    part.mesh
                ));
                continue;
            }
            return Err(missing(&part.mesh));
        };
        entry.get_or_insert(at);
        // An entity part's texture is read with it (the client throws without it); a weapon's or an armour's is drawn
        // white.
        if let Some(texture) = part
            .texture
            .take_if(|t| entry_now(state, archive, t).is_none())
        {
            if drawn.textures_needed {
                return Err(missing(&texture));
            }
            notes.push(match waits(&texture) {
                true => format!(
                    "{texture} is a new file in the change list: {} is drawn white until the client is saved.",
                    part.mesh
                ),
                false => format!(
                    "{texture} is not in this client, so {} is drawn white.",
                    part.mesh
                ),
            });
        }
        parts.push(part);
    }
    // Every clip the record names must be there, also one the model never plays.
    if let Some(clip) = drawn
        .needed
        .iter()
        .find(|c| entry_now(state, archive, c).is_none())
    {
        return Err(not_drawn(format!(
            "{clip}, a clip its record names, is not in this client, and the game draws nothing without it"
        )));
    }
    // A clip of the body's actions the client lacks (an entity's are all `needed`): the game reads the clip of every
    // motion it loads and draws no body when one is missing; a motion it
    // does not load needs none. Noted, and the row is drawn without it.
    let stands_in = held_by.and(drawn.clips.first().cloned());
    let (clips, gone): (Vec<String>, Vec<String>) = drawn
        .clips
        .into_iter()
        .partition(|clip| entry_now(state, archive, clip).is_some());
    notes.extend(
        gone.iter()
            .map(|clip| match in_ani6(clip) {
                // Episode 8 (0x4090a0): the clip is read when it is first played, and only from there.
                true => format!("{clip} is not in this client: the game does not play this motion."),
                false => format!(
                    "{clip} is not in this client: the game draws no body whose loaded action names a missing clip. \
                     Here the row is drawn without it."
                ),
            }),
    );
    // What a character holds is placed by a bone of the motion it stands in: without that clip there is no hand.
    if let Some(ready) = stands_in.filter(|clip| !clips.contains(clip)) {
        return Err(not_drawn(format!(
            "{ready}, the motion the game stands in with this item, is not in this client"
        )));
    }
    // An action's clip is its own page: the clip itself.
    if kind == "clip" && parts.is_empty() {
        let clip = clips.first().ok_or_else(|| match gone.first() {
            Some(clip) => match ani6::words(state, archive, clip) {
                Some(words) => not_drawn(format!(
                    "{clip} is not in this client. {}",
                    words.trim_end_matches('.')
                )),
                None => missing(clip),
            },
            None => not_drawn("it names no clip"),
        })?;
        entry = entry_now(state, archive, clip);
    }
    let entry = entry.ok_or_else(|| not_drawn("it names no mesh"))?;
    Ok(ClientTarget {
        archive_id,
        entry,
        title: archive.pack.display_name(entry),
        // A catalog record's parts set no alpha byte (`entity_files`); a held part's is its record's, and each part of
        // a body keeps its own.
        alpha: (kind == "held").then(|| parts[0].alpha),
        kind,
        parts,
        notes,
        clips,
        worn: drawn.worn,
        look,
        bodies,
        refused: None,
        // Only a table's row is asked for in a hand ([`looked_at`]); what is held already can be.
        can_hold: held_by.is_some(),
        held_by,
    })
}

/// The stage's name for what a look is (the `kind` of a look).
fn kind_of(look: &ItemLook) -> &'static str {
    match look {
        ItemLook::Armour { .. } => "armour",
        ItemLook::Hair { .. } => "hair",
        ItemLook::Costume { .. } | ItemLook::Transform { .. } => "costume",
        ItemLook::Cloak { .. } => "cloak",
        ItemLook::Pet { .. } => "pet",
        ItemLook::Mount { .. } => "mount",
        ItemLook::Wing { .. } | ItemLook::WingRow { .. } => "wing",
        _ => "monster",
    }
}

/// A cloak's skinned collar (`cloak\Character\<race>\3DC\Static\`), drawn unlit: a human collar's normals lie
/// along its surface, so a light of ours turns it black. The game lights it.
fn collar(mesh: &str) -> bool {
    let path = mesh.to_ascii_lowercase();
    path.starts_with(r"cloak\character\") && path.contains(r"\3dc\static\")
}

/// Each part read by its reader from the client: the parts to put together, the alpha byte per mesh, each part's
/// layout, and the first part's entry and reader. `held`: by part, where one a character holds is drawn.
struct ReadParts {
    assembly: Vec<AssemblyPart>,
    held: Vec<Option<HeldAt>>,
    alphas: Vec<u8>,
    layouts: Vec<String>,
    first: (usize, Reader),
}

/// `parts` read from the client `archive`, as the client reads each. `edited`: for a model view, which draws an item
/// mesh that is being edited as its document shows it; not for poses a map keeps for its crowd, which are of the
/// files themselves.
fn read_parts(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    archive_id: u64,
    parts: &[Part],
    edited: bool,
) -> CommandResult<ReadParts> {
    // The client draws 1 to 10 parts of a model (`LoadEntityModelAt`).
    if parts.len() > 10 {
        return Err(not_drawn(format!(
            "{} parts are more than the 10 the client draws",
            parts.len()
        )));
    }
    let mut assembly = Vec::with_capacity(parts.len());
    let (mut alphas, mut layouts, mut first) = (Vec::new(), Vec::new(), None);
    // A part a character holds is drawn at its hand's bone of the pose (`looks::held_on`).
    let held = (parts.iter())
        .map(|part| {
            part.hold.map(|hold| HeldAt {
                bone: usize::from(hold.bone),
                local: hold.local(),
            })
        })
        .collect();
    for part in parts {
        // The reader comes from the path, as the client gives it; the UI's choice is not taken on trust.
        let reader = reader_of(&part.mesh)
            .filter(|r| *r == part.reader)
            .ok_or_else(|| not_drawn(format!("{} is no mesh an old client reads", part.mesh)))?;
        let entry = entry_now(state, archive, &part.mesh)
            .ok_or_else(|| not_drawn(format!("{} is not in this client", part.mesh)))?;
        first.get_or_insert((entry, reader));
        // A file whose document shows a step or a preview is read from the document each time and never kept: what
        // is kept is the file alone, so a preview is never drawn once its document is gone, and the meshes typed
        // through do not push the kept ones out.
        let shown = match edited {
            true => shown_now(state, archive, archive_id, entry, reader, 0),
            false => None,
        };
        let opened = match shown {
            Some(shown) => shown.map(Arc::new),
            None => {
                let key = kept::Key::of(state, archive, archive_id, entry, format!("{reader:?}"));
                MESHES.or_read(key, || read(state, archive, archive_id, entry, reader, 0))
            }
        }
        .map_err(|e| not_drawn(format!("{}: {}", part.mesh, e.message)))?;
        let opened = legacy::Opened::clone(&opened);
        alphas.extend(std::iter::repeat_n(part.alpha, opened.model.meshes.len()));
        layouts.push(opened.layout);
        assembly.push(AssemblyPart {
            name: archive.pack.display_name(entry),
            model: opened.model,
            texture: part.texture.as_deref().map(|t| asset_ref(t.as_bytes())),
            unlit: collar(&part.mesh),
        });
    }
    let first = first.ok_or_else(|| not_drawn("it names no mesh"))?;
    Ok(ReadParts {
        assembly,
        held,
        alphas,
        layouts,
        first,
    })
}

/// [`legacy_model_open_parts`] on the app state: each part read by its reader from the client, put together as stored.
pub(crate) fn open_parts(
    state: &AppState,
    archive_id: u64,
    parts: &[Part],
) -> CommandResult<ModelInfo> {
    let archive = client(state, archive_id)?;
    let ReadParts {
        assembly,
        held,
        alphas,
        layouts,
        first: (entry, reader),
    } = read_parts(state, &archive, archive_id, parts, true)?;
    let mut model =
        assemble_held(&assembly, None, false, &held).map_err(|e| not_drawn(e.to_string()))?;
    to_right_handed(&mut model);
    let textures = model
        .textures
        .iter()
        .map(|t| locate(state, &archive, archive_id, t.path.as_deref()))
        .collect();
    let doc = ModelDoc {
        archive_id,
        entry,
        title: archive.pack.display_name(entry),
        decoded: Decoded::Model(Box::new(model)),
        textures,
        meshes: Vec::new(),
        alphas,
        look: true,
    };
    let id = state.next_id();
    let info = describe(state, id, &doc, &archive, reader, &layouts.join("; "))?;
    state.models().insert(id, doc);
    Ok(info)
}

/// The clip `path` of the client `archive`, read as the client reads it.
fn read_clip(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    path: &str,
) -> CommandResult<studio_formats::model::Animation> {
    let entry = entry_now(state, archive, path)
        .ok_or_else(|| not_drawn(format!("{path} is not in this client")))?;
    if let Some(clip) = crate::legacy::clip_doc::shown(state, archive, archive_id, entry) {
        return Ok(clip);
    }
    let bytes = read_bytes(archive, entry, state.staged_replacement(archive_id, entry))?;
    ani::read(&bytes).map_err(|e| not_drawn(format!("{path}: {e}")))
}

/// A document [`open_parts`] made from the client `archive_id`.
fn is_row(d: &ModelDoc, archive_id: u64) -> bool {
    d.look && d.archive_id == archive_id && matches!(d.decoded, Decoded::Model(_))
}

/// [`legacy_model_pose_parts`] on the app state.
pub(crate) fn pose_parts(
    state: &AppState,
    model_id: u64,
    archive_id: u64,
    parts: &[Part],
    clip: &str,
    seconds: f32,
    worn: bool,
) -> CommandResult<f32> {
    let archive = client(state, archive_id)?;
    let not_open = || CommandError::not_found(format!("model {model_id} is not open"));
    let not_row = || {
        CommandError::new(
            "invalid_input",
            "this model is not the parts of an old client's row",
        )
    };
    // Refused before any file is read.
    if !is_row(
        state.models().get(&model_id).ok_or_else(not_open)?,
        archive_id,
    ) {
        return Err(not_row());
    }
    let animation = read_clip(state, &archive, archive_id, clip)?;
    let read = read_parts(state, &archive, archive_id, parts, true)?;
    let pose = sample(&animation, seconds);
    let mut model = assemble_held(&read.assembly, Some(&pose), worn, &read.held)
        .map_err(|e| not_drawn(format!("with {clip}: {e}")))?;
    to_right_handed(&mut model);
    let mut models = state.models();
    let d = models.get_mut(&model_id).ok_or_else(not_open)?;
    let Decoded::Model(old) = &d.decoded else {
        return Err(not_row());
    };
    // Only the parts it was opened with: never another document's meshes or textures.
    let names = |m: &PreviewModel| m.meshes.iter().map(|m| m.name.clone()).collect::<Vec<_>>();
    if !is_row(d, archive_id) || names(old) != names(&model) || old.textures != model.textures {
        return Err(CommandError::new(
            "invalid_input",
            "these parts are not the ones this model was opened with",
        ));
    }
    d.decoded = Decoded::Model(Box::new(model));
    Ok(animation.duration_seconds)
}

/// Reads the parts the open view `model_id` was opened with again, each as its document has it now, and draws them
/// as stored (in no clip's pose): the same view, drawn anew.
#[tauri::command]
pub async fn legacy_model_reshow_parts(
    app: AppHandle,
    model_id: u64,
    archive_id: u64,
    parts: Vec<Part>,
) -> CommandResult<ModelInfo> {
    on_state(&app, move |state| {
        reshow_parts(state, model_id, archive_id, &parts)
    })
    .await
}

/// [`legacy_model_reshow_parts`] on the app state.
pub(crate) fn reshow_parts(
    state: &AppState,
    model_id: u64,
    archive_id: u64,
    parts: &[Part],
) -> CommandResult<ModelInfo> {
    let archive = client(state, archive_id)?;
    let not_open = || CommandError::not_found(format!("model {model_id} is not open"));
    let not_these = || {
        CommandError::new(
            "invalid_input",
            "these parts are not the ones this model was opened with",
        )
    };
    // Refused before any file is read.
    if !is_row(
        state.models().get(&model_id).ok_or_else(not_open)?,
        archive_id,
    ) {
        return Err(not_these());
    }
    let read = read_parts(state, &archive, archive_id, parts, true)?;
    let mut model = assemble_held(&read.assembly, None, false, &read.held)
        .map_err(|e| not_drawn(e.to_string()))?;
    to_right_handed(&mut model);
    let mut models = state.models();
    let d = models.get_mut(&model_id).ok_or_else(not_open)?;
    let Decoded::Model(old) = &d.decoded else {
        return Err(not_these());
    };
    // Only the parts it was opened with: never another document's meshes or textures.
    let names = |m: &PreviewModel| m.meshes.iter().map(|m| m.name.clone()).collect::<Vec<_>>();
    if !is_row(d, archive_id) || names(old) != names(&model) || old.textures != model.textures {
        return Err(not_these());
    }
    d.decoded = Decoded::Model(Box::new(model));
    describe(
        state,
        model_id,
        d,
        &archive,
        read.first.1,
        &read.layouts.join("; "),
    )
}

/// The most bytes [`clip_poses`] answers with: a body with more vertices is given fewer poses.
const MOST_POSE_BYTES: usize = 24 << 20;

/// How many poses of a clip of `frames` frames are given when at most `most` are wanted, and how many frames lie from one
/// to the next: every frame while they fit, else every second, third... A clip without frames has the one pose.
pub(crate) fn pose_steps(frames: u32, most: u32) -> (u32, u32) {
    let (frames, most) = (frames.max(1), most.max(1));
    let step = frames.div_ceil(most);
    (frames.div_ceil(step), step)
}

/// [`legacy_model_clip_poses`] on the app state.
pub(crate) fn clip_poses(
    state: &AppState,
    archive_id: u64,
    parts: &[Part],
    clip: &str,
    most: u32,
) -> CommandResult<Vec<u8>> {
    let archive = client(state, archive_id)?;
    let animation = read_clip(state, &archive, archive_id, clip)?;
    let read = read_parts(state, &archive, archive_id, parts, false)?;
    let at = |frame: u32| -> CommandResult<PreviewModel> {
        // The game's frame `frame` is `frame / 30` seconds in (`sample`).
        let pose = sample(&animation, frame as f32 / animation.fps);
        let mut model = assemble_held(&read.assembly, Some(&pose), false, &read.held)
            .map_err(|e| not_drawn(format!("with {clip}: {e}")))?;
        to_right_handed(&mut model);
        Ok(model)
    };
    let first = at(0)?;
    let floats: usize = first.meshes.iter().map(|m| m.positions.len()).sum();
    if floats.saturating_mul(8) > MOST_POSE_BYTES {
        return Err(not_drawn(format!(
            "with {clip}: one pose of it is over {} MiB",
            MOST_POSE_BYTES >> 20
        )));
    }
    let fit = (MOST_POSE_BYTES / (floats * 8).max(1)).clamp(1, 4096) as u32;
    let (poses, step) = pose_steps(animation.last_frame, most.min(fit));
    let mut out = Vec::with_capacity(16 + first.meshes.len() * 4 + floats * 8 * poses as usize);
    for word in [poses, animation.last_frame, step, first.meshes.len() as u32] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    for mesh in &first.meshes {
        out.extend_from_slice(&((mesh.positions.len() / 3) as u32).to_le_bytes());
    }
    for k in 0..poses {
        let posed;
        let model = if k == 0 {
            &first
        } else {
            posed = at(k * step)?;
            &posed
        };
        if model.meshes.len() != first.meshes.len() {
            return Err(not_drawn(format!(
                "with {clip}: its poses do not all have the same meshes"
            )));
        }
        for (mesh, one) in model.meshes.iter().zip(&first.meshes) {
            if mesh.positions.len() != one.positions.len() {
                return Err(not_drawn(format!(
                    "with {clip}: its poses are not all the same size"
                )));
            }
            // A mesh stored without normals gives none in any pose: zeros, which a picture replaces with its own.
            let normals =
                (0..one.positions.len()).map(|i| mesh.normals.get(i).copied().unwrap_or(0.0));
            for v in mesh.positions.iter().copied().chain(normals) {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// The clip at `entry` of the old client `archive_id` as a view plays it now: its document's, where one has steps
/// that are not in the change list, else the file the list holds.
fn clip_view(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    id: u64,
) -> CommandResult<(ModelDoc, ModelInfo)> {
    let archive = client(state, archive_id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this client"
        )));
    }
    let title = archive.pack.display_name(entry);
    let animation = match crate::legacy::clip_doc::shown(state, &archive, archive_id, entry) {
        Some(clip) => clip,
        None => {
            let bytes = read_bytes(&archive, entry, state.staged_replacement(archive_id, entry))?;
            ani::read(&bytes)
                .map_err(|e| CommandError::new("invalid_input", format!("{title}: {e}")))?
        }
    };
    let layout = ani::layout(&animation);
    let doc = ModelDoc {
        archive_id,
        entry,
        title,
        decoded: Decoded::Animation(Box::new(animation)),
        textures: Vec::new(),
        meshes: Vec::new(),
        alphas: Vec::new(),
        look: false,
    };
    let mut info = model_info(id, &doc, &|e| archive.pack.display_name(e));
    "ANI".clone_into(&mut info.schema_id);
    layout.clone_into(&mut info.layout);
    info.notes.extend(ani6::words(state, &archive, &doc.title));
    Ok((doc, info))
}

/// [`legacy_clip_open`] on the app state.
pub(crate) fn open_clip(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<ModelInfo> {
    let id = state.next_id();
    let (doc, info) = clip_view(state, archive_id, entry, id)?;
    state.models().insert(id, doc);
    Ok(info)
}

/// [`legacy_clip_reshow`] on the app state.
pub(crate) fn reshow_clip(state: &AppState, id: u64) -> CommandResult<ModelInfo> {
    let lone_clip = |d: &ModelDoc| !d.look && matches!(d.decoded, Decoded::Animation(_));
    let not_a_clip = || CommandError::not_found("this view is no open clip: open the file again");
    let (archive_id, entry) = {
        let docs = state.models();
        let d = docs
            .get(&id)
            .filter(|d| lone_clip(d))
            .ok_or_else(not_a_clip)?;
        (d.archive_id, d.entry)
    };
    let (doc, info) = clip_view(state, archive_id, entry, id)?;
    let mut docs = state.models();
    let d = (docs.get_mut(&id))
        .filter(|d| lone_clip(d) && d.archive_id == archive_id && d.entry == entry)
        .ok_or_else(not_a_clip)?;
    *d = doc;
    Ok(info)
}

/// [`legacy_icon_atlas`] on the app state.
pub(crate) fn icon_png(
    state: &AppState,
    archive_id: u64,
    file: &str,
    fallback: Option<&str>,
) -> CommandResult<Vec<u8>> {
    let archive = client(state, archive_id)?;
    let paths = atlas_paths(file, fallback)?;
    if let Some(problem) = paths.iter().find_map(|p| asset_ref(p.as_bytes()).problem) {
        return Err(CommandError::new("invalid_input", problem));
    }
    let read = paths.iter().filter_map(|path| {
        let entry = entry_now(state, &archive, path)?;
        let staged = state.staged_replacement(archive_id, entry);
        Some((
            archive.pack.display_name(entry),
            read_bytes(&archive, entry, staged),
        ))
    });
    first_atlas_png(read).unwrap_or_else(|| {
        let nor: String = paths[1..].iter().map(|p| format!(", nor is {p}")).collect();
        Err(CommandError::not_found(format!(
            "{} is not in this client{nor}",
            paths[0]
        )))
    })
}
