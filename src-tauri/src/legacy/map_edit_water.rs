//! A field's water as the map's 3D page edits it. A map names one water layout (a `.wtr` of the client's
//! `Entity\Water` folder), and several maps name the same one, so a setting of one map's water is never written into
//! the layout it names: the map is given a layout of its own ([`Own`]): a copy under a name no file has, with what
//! the edits set changed (its tile size, its colour, its frame time, its frames' names) and every other byte as it
//! was read, and the map's name of its layout changed to it. The copy and the map are saved as one change
//! ([`water_part`], `map_edit::save_of`): both are in the change list or neither is, each is read again once it is
//! there, and the layout the copy was made from is not touched.
//!
//! Each setting is written by its own writer of `water_write` ([`written`]), never by bytes built here, so a save
//! changes the bytes its settings own and no other; the bytes after a layout's last name are kept.
//!
//! Only a layout no other map names and that is the map's own by its name is written again in its place, whether the
//! client holds it or the change list still adds it; any other is copied first.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::error::FormatError;
use studio_formats::file_name::{decode_ansi, encode_ansi, plain_name};
use studio_formats::legacy::looks::in_client;
use studio_formats::legacy::water_write as wtr;
use studio_formats::legacy::world_write::{self as ww, WATER};
use tauri::AppHandle;

use super::{Op, bad};
use crate::error::CommandResult;
use crate::legacy::changes::refuse;
use crate::legacy::rebase::added_copy;
use crate::legacy::route::bytes_now;
use crate::legacy::row_files::{change_list, entry_now};
use crate::legacy::tables::{AddedPart, Part};
use crate::state::AppState;

/// The folder every client keeps its water layouts in, beside the textures they name (under a root `data` in
/// Episode 8).
pub(crate) const FOLDER: &str = "Entity\\Water";
/// The folder the game reads a map's sky and clouds from (`data/sky/<name>`, the same `Game.exe`, 0x57e133).
const SKY_FOLDER: &str = "Sky";
/// What a layout's file name ends in.
const ENDING: &str = ".wtr";
/// The longest name of a map's own layout, with its ending.
const NAME_MOST: usize = 64;
/// What a map's own layout is named after the map: `18_water.wtr`, then `18_water2.wtr`.
const OWN: &str = "_water";
/// The most copies of one map tried for a free name.
const MOST_COPIES: u32 = 999;

/// What a water layout holds, as the page shows it: its tile size, its colour (the file's number), its frame time
/// and its frames' names in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub tile: f32,
    pub color: u32,
    pub interval: i32,
    pub frames: Vec<String>,
}

/// The map given a water layout of its own: `to`, a copy of the layout `from` it named, with what the edit names set
/// in it. `from` and `to` are one name when the layout is the map's own already.
///
/// A setting the edit does not name is as the edits before it on the same layout left it ([`wanted`]), else as
/// `from` holds it when the map is saved. An edit kept from before a layout had more settings to edit names `tile`
/// alone, and means what it meant: a copy with that tile size.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Own {
    pub from: String,
    pub to: String,
    /// World units a texture covers before it repeats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<f32>,
    /// The colour, as the number the file holds in bytes 4 to 8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    /// The frame time, as the number the file holds in bytes 8 to 12.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<i32>,
    /// Every frame's name, in order: the layout is left with these frames and no other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<Vec<String>>,
    /// What the page showed of the layout when the edit was made: the edit list words the edit by it. Nothing is
    /// checked against it and nothing is written from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<Shown>,
}

/// What edits set in a layout: each of its settings one of them named.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Set {
    tile: Option<f32>,
    color: Option<u32>,
    interval: Option<i32>,
    frames: Option<Vec<String>>,
}

impl Set {
    /// What the edit `o` names.
    fn of(o: &Own) -> Self {
        Self {
            tile: o.tile,
            color: o.color,
            interval: o.interval,
            frames: o.frames.clone(),
        }
    }

    /// `self`, with what the edit `later` names in its place: the edit made last decides a setting.
    fn then(self, later: Self) -> Self {
        Self {
            tile: later.tile.or(self.tile),
            color: later.color.or(self.color),
            interval: later.interval.or(self.interval),
            frames: later.frames.or(self.frames),
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Refuses a name the studio does not give a layout: plain letters, digits, `_` and `-` before `.wtr`, so that it is
/// one file name in every client and code page.
fn check_name(name: &str) -> CommandResult<()> {
    let stem = name
        .len()
        .checked_sub(ENDING.len())
        .and_then(|at| name.is_char_boundary(at).then(|| name.split_at(at)))
        .filter(|(_, end)| same(end, ENDING))
        .map(|(stem, _)| stem);
    let plain = |stem: &str| {
        !stem.is_empty()
            && stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    match stem {
        // Letters and digits can still spell a device (`CON.wtr`): Windows would open that, not a file.
        Some(stem) if plain(stem) && name.len() <= NAME_MOST && plain_name(name.as_bytes()) => {
            Ok(())
        }
        _ => Err(refuse(format!(
            "A water layout of the map's own is named with letters, digits, _ and - before {ENDING}, at most \
             {NAME_MOST} characters: {name:?} is not written"
        ))),
    }
}

/// The water layout the map `bytes` names; empty for a field that names none.
fn named(bytes: &[u8]) -> CommandResult<String> {
    match ww::water_name(bytes).map_err(bad)? {
        Some(name) => Ok(decode_ansi(&name)),
        None => Err(refuse(
            "A dungeon has no water: only a field names a water layout",
        )),
    }
}

/// A frame's name as a layout's file holds it: the bytes the page's text for it stands for (Windows-1252, as
/// [`water_info`] shows a name). Refused: a character with no such byte, a NUL or more bytes than the name's place
/// holds (`water_write::check_name`), and a name that fills its whole place. The last is the studio's own refusal,
/// no rule of the game: what the game does with a name of 256 bytes and no NUL after it is not known.
fn frame_bytes(name: &str) -> studio_formats::error::Result<Vec<u8>> {
    let bytes = encode_ansi(name).ok_or_else(|| {
        FormatError::invalid(format!(
            "{name:?} has a character a water frame's name cannot hold (the names are Windows-1252 bytes)"
        ))
    })?;
    wtr::check_name(&bytes)?;
    if bytes.len() == wtr::NAME_BYTES {
        return Err(FormatError::invalid(format!(
            "A water frame's name of {} bytes fills its whole place, with no NUL after it: what the game does with \
             one is not known, so the studio does not write it",
            wtr::NAME_BYTES
        )));
    }
    Ok(bytes)
}

/// Refuses what the studio does not write into a layout, before the tab holds the edit: a tile size out of its
/// range, a frame time of 0 or less, more frames than a layout holds, a frame's name [`frame_bytes`] refuses, and an
/// edit that names no setting at all. The frame time's refusal is the studio's own, no rule of the game: the reader
/// takes any number, and what the game does with one of 0 or less is not known.
fn check_set(set: &Set) -> CommandResult<()> {
    let not_made = "The edit was not made, and nothing was changed.";
    if *set == Set::default() {
        return Err(refuse(format!(
            "The water edit names no tile size, colour, frame time or frames. {not_made}"
        )));
    }
    if let Some(tile) = set.tile {
        wtr::check_tile(tile).map_err(bad)?;
    }
    if let Some(interval) = set.interval.filter(|i| *i <= 0) {
        return Err(refuse(format!(
            "A water layout's frame time of {interval} is not written: what the game does with one of 0 or less \
             is not known. {not_made}"
        )));
    }
    // The studio's own refusal, like the frame time's: the reader takes a layout with no frame, none of the real
    // layouts is one (27, 30 or 32 frames), and the game counts its frames round by their number.
    if set.frames.as_ref().is_some_and(Vec::is_empty) {
        return Err(refuse(format!(
            "A water layout with no frame is not written: what the game does with one is not known. {not_made}"
        )));
    }
    let frames = set.frames.as_deref().unwrap_or(&[]);
    if frames.len() > wtr::FRAMES_MOST {
        return Err(refuse(format!(
            "A water layout holds at most {} frames, not {}. {not_made}",
            wtr::FRAMES_MOST,
            frames.len()
        )));
    }
    for (at, name) in frames.iter().enumerate() {
        frame_bytes(name)
            .map_err(|why| refuse(format!("Water frame {}: {why}. {not_made}", at + 1)))?;
    }
    Ok(())
}

/// The edit `o` applied to the field: its name of its water layout becomes `o.to`. The layout's file is made at the
/// save ([`water_part`]); here the edit is checked against the map as it is.
pub(super) fn own(episode8: bool, bytes: &mut Vec<u8>, o: &Own) -> CommandResult<()> {
    check_set(&Set::of(o))?;
    check_name(&o.to)?;
    let now = named(bytes)?;
    if now.is_empty() {
        return Err(refuse(
            "This map names no water layout: there is none to copy. Give it one first.",
        ));
    }
    if !same(&now, &o.from) {
        return Err(refuse(format!(
            "The map names the water layout {now} now, not {}: the edit was made for another",
            o.from
        )));
    }
    ww::rename(episode8, bytes, WATER, 0, o.to.as_bytes())
        .map(|_| ())
        .map_err(bad)
}

/// A layout of the client as it is now.
struct Found {
    /// Its path as the client's lists name it.
    path: String,
    /// Its entry; none for one the change list adds, which the client does not hold yet.
    entry: Option<usize>,
    bytes: Vec<u8>,
}

/// The layout `name` of the open client `id`: its entry as the change list leaves it, else the copy the list adds.
fn layout(state: &AppState, id: u64, name: &str) -> CommandResult<Option<Found>> {
    let archive = state.archive(id)?;
    let path = format!("{FOLDER}\\{name}");
    if let Some(entry) = entry_now(state, &archive, &path) {
        let path = in_client(&archive.pack.display_name(entry)).to_owned();
        let bytes = bytes_now(state, id, entry)?;
        return Ok(Some(Found {
            path,
            entry: Some(entry),
            bytes,
        }));
    }
    let Some(copy) = added_copy(state, id, &path) else {
        return Ok(None);
    };
    let bytes = std::fs::read(&copy)
        .map_err(|e| refuse(format!("{path}, which the change list adds: {e}")))?;
    Ok(Some(Found {
        path,
        entry: None,
        bytes,
    }))
}

/// A map file of the client's `World` folder itself: `World\18.wld`, under a root `data` too.
fn map_file(path: &str) -> Option<&str> {
    let path = in_client(path);
    let file = path
        .get(..6)
        .filter(|h| same(h, "world\\"))
        .map(|_| &path[6..])?;
    let ending = file.len().checked_sub(4).and_then(|at| file.get(at..));
    (!file.contains('\\') && file.len() > 4 && ending.is_some_and(|e| same(e, ".wld")))
        .then_some(file)
}

/// Whether `bytes` hold `name` anywhere, in any case, as a name ending in a NUL: the test for a file that does not
/// read as a map.
fn holds_name(bytes: &[u8], name: &str) -> bool {
    let Some(mut want) = encode_ansi(name) else {
        return false;
    };
    if want.is_empty() {
        return false;
    }
    want.push(0);
    bytes
        .windows(want.len())
        .any(|w| w.eq_ignore_ascii_case(&want))
}

/// What a save says of the water settings among `ops` that it does not write, because the map `after` names another
/// layout than the one they were made for (a layout picked after them takes their place); none when every setting
/// is written or there is none.
pub(super) fn settings_left_out(ops: &[Op], after: &[u8]) -> CommandResult<Option<String>> {
    let Some(last) = ops.iter().rev().find_map(|op| match op {
        Op::Water(o) => Some(o),
        _ => None,
    }) else {
        return Ok(None);
    };
    let now = named(after)?;
    Ok((!same(&last.to, &now)).then(|| {
        let now = match now.is_empty() {
            true => "no water layout".to_owned(),
            false => now,
        };
        format!(
            "The water settings made for {} are not written: the map names {now} now.",
            last.to
        )
    }))
}

/// The other maps of the client that name the water layout `name`, as they are now; the map at `but` is left out.
pub(crate) fn others_naming(
    state: &AppState,
    id: u64,
    but: usize,
    name: &str,
) -> CommandResult<Vec<String>> {
    let archive = state.archive(id)?;
    let mut out = Vec::new();
    for (entry, e) in archive.pack.entries().iter().enumerate() {
        if entry == but || e.id == 0 {
            continue;
        }
        let path = archive.pack.display_name(entry);
        let Some(file) = map_file(&path) else {
            continue;
        };
        // A map that names none and a dungeon are passed over. A file the studio does not read as a map (one with
        // bytes after its last list, say) is taken to name the layout when its bytes hold the name at all: its
        // lists cannot be told apart, and a layout is never written for one map while another may name it. A
        // file whose names are scrambled (Episode 8's FL2) holds no name to find: it is passed over, and only a
        // layout that is the saved map's own by its name is ever written.
        let bytes = bytes_now(state, id, entry)?;
        let names = match ww::water_name(&bytes) {
            Ok(named) => named.is_some_and(|named| same(&decode_ansi(&named), name)),
            Err(_) => holds_name(&bytes, name),
        };
        if names {
            out.push(file.to_owned());
        }
    }
    out.sort();
    Ok(out)
}

/// The map's name without its folder and ending: `18` of `World\18.wld`.
fn stem_of(title: &str) -> String {
    let file = title.rsplit(['\\', '/']).next().unwrap_or(title);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    stem.chars()
        .map(
            |c| match c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                true => c,
                false => '_',
            },
        )
        .collect()
}

/// Whether the layout `name` is the map `title`'s own by its name: `18_water.wtr`, `18_water2.wtr`.
fn own_name(title: &str, name: &str) -> bool {
    let head = format!("{}{OWN}", stem_of(title));
    let rest = name
        .get(..head.len())
        .filter(|h| same(h, &head))
        .map(|_| &name[head.len()..]);
    // A name from a map's file may hold any characters: cut only where one ends.
    let cut = rest.and_then(|r| {
        let at = r.len().checked_sub(ENDING.len())?;
        r.get(..at).zip(r.get(at..))
    });
    cut.is_some_and(|(n, end)| same(end, ENDING) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A name for the map `title`'s own layout that no file of the layouts' folder has, in the client or its change list.
fn free_name(state: &AppState, id: u64, title: &str) -> CommandResult<String> {
    let stem = stem_of(title);
    for n in 1..=MOST_COPIES {
        let name = match n {
            1 => format!("{stem}{OWN}{ENDING}"),
            n => format!("{stem}{OWN}{n}{ENDING}"),
        };
        if layout(state, id, &name)?.is_none() {
            check_name(&name)?;
            return Ok(name);
        }
    }
    Err(refuse(format!(
        "No name is free for a water layout of {title}'s own"
    )))
}

/// The layout a save of the map writes, and how.
pub(super) enum Write {
    /// A layout the client holds, the map's own: written again in its place.
    Again(Part),
    /// A layout the client does not hold: a new file.
    New(AddedPart),
}

/// The layout the save of a map writes with it.
pub(super) struct WaterPart {
    /// The layout's path in the client, and the entry it replaces (none: a new file).
    pub(super) path: String,
    pub(super) write: Write,
    /// The words of what was done, for the save's message.
    pub(super) words: String,
}

impl WaterPart {
    pub(super) fn bytes(&self) -> &[u8] {
        match &self.write {
            Write::Again(part) => &part.bytes,
            Write::New(part) => &part.bytes,
        }
    }
}

/// The layout the edits `ops` leave the map naming, when one of them made it: what it is copied from, its name, and
/// what they set in it. Edits made one after another on the map's own layout are one copy of the first layout, with
/// each setting as the last edit that named it left it; an edit on another layout starts again with its own alone.
fn wanted(ops: &[Op], named_now: &str) -> Option<(String, String, Set)> {
    let mut chain: Option<(String, String, Set)> = None;
    for op in ops {
        let Op::Water(o) = op else { continue };
        chain = Some(match chain {
            Some((origin, to, set)) if same(&to, &o.from) => {
                (origin, o.to.clone(), set.then(Set::of(o)))
            }
            _ => (o.from.clone(), o.to.clone(), Set::of(o)),
        });
    }
    chain.filter(|(_, to, _)| same(to, named_now))
}

/// How a colour is worded: the number the file holds, as eight hex digits.
fn colour_words(color: u32) -> String {
    format!("0x{color:08X}")
}

/// `name` in words, with what the game reads it as when that is another name (`water_write::name_as_read`: the
/// last three bytes of a name of three or more are read as `dds`).
fn name_words(name: &str, bytes: &[u8]) -> String {
    let read = wtr::name_as_read(bytes);
    match read == bytes {
        true => format!("\"{name}\""),
        false => format!("\"{name}\" (read by the game as {})", decode_ansi(&read)),
    }
}

/// The most bytes a save copies while it changes a layout's frames one by one ([`with_frames`]).
const FRAME_WORK_MOST: u64 = 256 << 20;

/// The layout `bytes` left with the frames `names`, in order, and the words of what was done: its last frames taken
/// away while it has more, each frame the page shows under another name named again, and the rest added after the
/// last. A frame that reads as its name already is not written, so the 256 bytes of its place stay as they were.
fn with_frames(
    bytes: &[u8],
    names: &[String],
    words: &mut Vec<String>,
) -> studio_formats::error::Result<Vec<u8>> {
    let had = wtr::read(bytes)?.textures;
    // Each frame taken away, named or added is a copy of the layout read again, so a layout of many thousand frames
    // with as many of them changed would be hours of work: refused, where the real layouts (32 frames at most, 8 KiB)
    // are a thousandth of the limit.
    let steps = had.len().abs_diff(names.len())
        + (had.iter().zip(names))
            .filter(|(read, name)| decode_ansi(read) != **name)
            .count();
    let longest = bytes.len().max(wtr::NAME_BYTES * names.len());
    if (steps as u64).saturating_mul(longest as u64) > FRAME_WORK_MOST {
        return Err(FormatError::invalid(format!(
            "The water layout is {} bytes and {steps} of its frames would change: that is more than the studio \
             changes in one save",
            bytes.len()
        )));
    }
    let mut out = bytes.to_vec();
    for _ in names.len()..had.len() {
        out = wtr::without_last_frame(&out)?;
    }
    match had.len().saturating_sub(names.len()) {
        0 => {}
        1 => words.push("its last frame taken away".to_owned()),
        n => words.push(format!("its last {n} frames taken away")),
    }
    let said = words.len();
    for (at, name) in names.iter().enumerate() {
        let name_bytes = frame_bytes(name)?;
        match had.get(at) {
            Some(read) if decode_ansi(read) == *name => {}
            Some(_) => {
                out = wtr::with_name(&out, at, &name_bytes)?;
                words.push(format!(
                    "frame {} named {}",
                    at + 1,
                    name_words(name, &name_bytes)
                ));
            }
            None => {
                out = wtr::with_frame_added(&out, &name_bytes)?;
                words.push(format!(
                    "a frame {} added after the last",
                    name_words(name, &name_bytes)
                ));
            }
        }
    }
    if words.len() == said && had.len() <= names.len() {
        words.push("its frames as they were".to_owned());
    }
    Ok(out)
}

/// The layout `bytes` with what `set` names set in it, and the words of each: the tile size, the colour, the frame
/// time and the frames, each by its own writer (`water_write`), which changes the bytes that setting owns alone and
/// reads the layout again before it gives it. Refused, with nothing made, when `bytes` are no layout or a writer
/// refuses a value.
pub(super) fn written(
    bytes: &[u8],
    set: &Set,
) -> studio_formats::error::Result<(Vec<u8>, Vec<String>)> {
    wtr::read(bytes)?;
    let (mut out, mut words) = (bytes.to_vec(), Vec::new());
    if let Some(tile) = set.tile {
        out = wtr::with_tile(&out, tile)?;
        words.push(format!("the tile size {tile}"));
    }
    if let Some(color) = set.color {
        out = wtr::with_color(&out, color)?;
        words.push(format!("the colour {}", colour_words(color)));
    }
    if let Some(interval) = set.interval {
        out = wtr::with_interval(&out, interval)?;
        words.push(format!("the frame time {interval}"));
    }
    if let Some(names) = &set.frames {
        out = with_frames(&out, names, &mut words)?;
    }
    Ok((out, words))
}

/// A layout read again must be one.
pub(super) fn reads(bytes: &[u8]) -> studio_formats::error::Result<()> {
    wtr::read(bytes).map(|_| ())
}

/// The water layout the save of the map at `entry` (`title`, its bytes with the edits `after`) writes with it: none
/// when no edit of `ops` gave the map a layout of its own, or the map names another since. Refused, with nothing to
/// write, when the layout it is copied from is not in the client or does not read, or the name it would be written
/// under is another map's layout too.
pub(super) fn water_part(
    state: &AppState,
    id: u64,
    (entry, title): (usize, &str),
    after: &[u8],
    ops: &[Op],
) -> CommandResult<Option<WaterPart>> {
    if !ops.iter().any(|op| matches!(op, Op::Water(_))) {
        return Ok(None);
    }
    let Some((origin, to, set)) = wanted(ops, &named(after)?) else {
        return Ok(None);
    };
    let nothing = "Nothing was written, and the edits are still here.";
    let from = layout(state, id, &origin)?.ok_or_else(|| {
        refuse(format!(
            "The client has no {FOLDER}\\{origin}: the map's own water layout cannot be copied from it. {nothing}"
        ))
    })?;
    let (bytes, set_words) = written(&from.bytes, &set)
        .map_err(|why| refuse(format!("{}: {why}. {nothing}", from.path)))?;
    let others = others_naming(state, id, entry, &to)?;
    if !others.is_empty() {
        return Err(refuse(format!(
            "{to} is the water layout of {} too: it is not written for this map alone. {nothing}",
            others.join(", ")
        )));
    }
    // Only a layout that is this map's own by its name is ever written, whether the client holds a file of that name,
    // the change list adds one, or it is new.
    if !own_name(title, &to) {
        return Err(refuse(format!(
            "{FOLDER}\\{to} is not this map's own by its name: it is not written. {nothing}"
        )));
    }
    let there = layout(state, id, &to)?;
    let kept = match same(&origin, &to) {
        true => String::new(),
        false => {
            let sharing = others_naming(state, id, entry, &origin)?.len();
            format!(
                ", a copy of {origin} in everything else; {origin}, which {sharing} other map{} name{}, is as it was",
                if sharing == 1 { "" } else { "s" },
                if sharing == 1 { "s" } else { "" },
            )
        }
    };
    let (path, write) = match there {
        Some(Found {
            path,
            entry: Some(at),
            bytes: now,
        }) => {
            let part = Part {
                entry: at,
                was: sha256(&now),
                bytes,
            };
            (path, Write::Again(part))
        }
        // New to the client: beside the layout it is a copy of, so under a root `data` where that one is.
        _ => {
            let archive = state.archive(id)?;
            let folder = match from.entry {
                Some(at) => archive.pack.display_name(at),
                None => from.path.clone(),
            };
            let folder = folder
                .rsplit_once('\\')
                .map_or(FOLDER, |(folder, _)| folder);
            let path = format!("{folder}\\{to}");
            let part = AddedPart {
                path: path.clone().into_bytes(),
                bytes,
                check: reads,
            };
            (in_client(&path).to_owned(), Write::New(part))
        }
    };
    Ok(Some(WaterPart {
        words: format!(
            "its own water layout {path} ({}{kept})",
            set_words.join(", ")
        ),
        path,
        write,
    }))
}

/// Where a Save as to `target` puts the map's own layout `part`: beside the copy, under its own name. Refused when a
/// file that is there is not a water layout.
pub(super) fn beside(target: &Path, part: &WaterPart) -> CommandResult<(PathBuf, Vec<u8>)> {
    let name = part.path.rsplit('\\').next().unwrap_or(&part.path);
    let path = target.with_file_name(name);
    let file = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    if file(&path) == file(target) {
        return Err(refuse(format!(
            "The copy would be saved as {name}, the name of the map's own water layout that goes beside it. Nothing \
             was written; save the map under another name."
        )));
    }
    match std::fs::read(&path) {
        Ok(there) if wtr::read(&there).is_err() => Err(refuse(format!(
            "{} is there and is not a water layout: the map's own layout would replace it. Nothing was written; \
             save the map somewhere else.",
            path.display()
        ))),
        Ok(_) => Ok((path, part.bytes().to_vec())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((path, part.bytes().to_vec())),
        Err(e) => Err(refuse(format!(
            "{} cannot be read ({e}): nothing was written.",
            path.display()
        ))),
    }
}

/// What the page shows of a water layout, and what giving the map its own would do.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaterInfo {
    /// The layout asked about; empty: the map names none.
    pub name: String,
    /// Where the client has it; none when it does not.
    pub path: Option<String>,
    /// The change list adds it: the client's files do not hold it until the client is saved.
    pub staged: bool,
    pub tile: Option<f32>,
    /// The quad's colour, ARGB.
    pub color: Option<u32>,
    /// Milliseconds a frame.
    pub interval: Option<i32>,
    /// The frames' textures, in order; an empty name is a frame without one.
    pub frames: Vec<String>,
    /// The other maps that name it.
    pub shared_by: Vec<String>,
    /// The map's own already: another setting is written into it, not into a new copy.
    pub own: bool,
    /// The name a setting of this map's water is written under: `name` when it is its own, else a free name.
    pub to: String,
    /// Every layout of the client's folder and of its change list, for naming another.
    pub layouts: Vec<String>,
    /// Every file of the folder the game reads a map's sky and clouds from.
    pub skies: Vec<String>,
    /// The map's file holds its three sky names; a dungeon's may hold none, and none is ever added.
    pub sky_names: bool,
    /// Why the layout cannot be shown or copied.
    pub problem: Option<String>,
}

/// The files directly in `folder` whose names end in one of `endings` (any when none is given), in the client and
/// among those its change list adds there, by name.
fn files_in(
    state: &AppState,
    id: u64,
    folder: &str,
    endings: &[&str],
) -> CommandResult<Vec<String>> {
    let archive = state.archive(id)?;
    let head = format!("{folder}\\");
    let in_folder = |path: &str| {
        let path = in_client(path);
        let file =
            (path.get(..head.len()).filter(|h| same(h, &head))).map(|_| &path[head.len()..])?;
        let low = file.to_ascii_lowercase();
        let wanted = endings.is_empty() || endings.iter().any(|e| low.ends_with(e));
        (!file.contains('\\') && wanted).then(|| file.to_owned())
    };
    let mut out: Vec<String> = (archive.pack.entries().iter().enumerate())
        .filter(|(_, e)| e.id != 0)
        .filter_map(|(i, _)| in_folder(&archive.pack.display_name(i)))
        .collect();
    if let Some(list) = change_list(state, &archive) {
        let live = list.changes.iter().filter(|s| s.lost.is_none());
        out.extend(live.filter_map(|s| match &s.change {
            crate::legacy::changes::Change::Add { path, .. } => in_folder(&decode_ansi(path)),
            _ => None,
        }));
    }
    out.sort_by_key(|n| n.to_ascii_lowercase());
    out.dedup_by(|a, b| same(a, b));
    Ok(out)
}

/// The water layout the game view reads beside the map it is handed (`after`: the map at `entry` with the edits
/// `ops`, or as the change list holds it): the one that map names, as the save would write it ([`water_part`]) or as
/// the change list leaves it, since the client itself may not hold it so yet. None: a dungeon, a map that names no
/// layout, or one the client does not have. Refused in the save's words when the save would refuse the layout.
pub(crate) fn handed(
    state: &AppState,
    id: u64,
    entry: usize,
    after: &[u8],
    ops: &[Op],
) -> CommandResult<Option<(String, Vec<u8>)>> {
    // A name with a folder in it is not written beside the map: the game view reads the client's own for it.
    let name = match ww::water_name(after) {
        Ok(Some(name)) if plain_name(&name) => decode_ansi(&name),
        _ => return Ok(None),
    };
    let title = state.archive(id)?.pack.display_name(entry);
    if let Some(part) = water_part(state, id, (entry, &title), after, ops)? {
        return Ok(Some((name, part.bytes().to_vec())));
    }
    Ok(layout(state, id, &name)?.map(|found| (name, found.bytes)))
}

/// Whether a map's file holds its three sky names: a field's always does, a dungeon's only when bytes follow its fog
/// (`world_write::atmosphere::world_tail`), and none is ever added to a file. Both episodes' rules read that part of
/// the file alike, so the one that reads the file answers.
fn sky_names(bytes: &[u8]) -> bool {
    [false, true].into_iter().any(|episode8| {
        ww::map(ww::Form::World { episode8 }, bytes).is_ok_and(|map| map.name_list("sky").is_ok())
    })
}

/// [`legacy_water_info`] on the app state.
pub(crate) fn water_info(
    state: &AppState,
    id: u64,
    entry: usize,
    name: &str,
) -> CommandResult<WaterInfo> {
    let title = state.archive(id)?.pack.display_name(entry);
    let mut info = WaterInfo {
        name: name.to_owned(),
        path: None,
        staged: false,
        tile: None,
        color: None,
        interval: None,
        frames: Vec::new(),
        shared_by: Vec::new(),
        own: false,
        to: String::new(),
        layouts: files_in(state, id, FOLDER, &[ENDING])?,
        skies: files_in(state, id, SKY_FOLDER, &[])?,
        sky_names: sky_names(&bytes_now(state, id, entry)?),
        problem: None,
    };
    if name.is_empty() {
        return Ok(info);
    }
    info.shared_by = others_naming(state, id, entry, name)?;
    let found = layout(state, id, name)?;
    // By its name alone, as the save decides it ([`water_part`]): the window never offers an edit the save refuses.
    info.own = info.shared_by.is_empty() && found.is_some() && own_name(&title, name);
    info.to = match info.own {
        true => name.to_owned(),
        false => free_name(state, id, &title)?,
    };
    let Some(found) = found else {
        info.problem = Some(format!("The client has no {FOLDER}\\{name}"));
        return Ok(info);
    };
    info.staged = found.entry.is_none();
    info.path = Some(found.path.clone());
    match wtr::read(&found.bytes) {
        Ok(read) => {
            info.tile = Some(read.tile);
            info.color = Some(read.color);
            info.interval = Some(read.interval);
            info.frames = read.textures.iter().map(|t| decode_ansi(t)).collect();
        }
        Err(why) => {
            info.problem = Some(format!(
                "{} does not read as a water layout: {why}",
                found.path
            ))
        }
    }
    Ok(info)
}

/// What the client `archive_id` holds for the water layout `name` (the one the map at `entry` names with the tab's
/// edits): its values, its frames, the other maps that name it, and the name a setting of this map's own water is
/// written under.
#[tauri::command]
pub async fn legacy_water_info(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    name: String,
) -> CommandResult<WaterInfo> {
    crate::state::on_state(&app, move |state| {
        water_info(state, archive_id, entry, &name)
    })
    .await
}

#[cfg(test)]
#[path = "map_edit_water_tests.rs"]
mod tests;
