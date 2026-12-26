//! The old client's character files as documents of the grid, and back into the file they came from: weapons and shields
//! (`.ITM`), body parts (`.MLT`) and a body's actions (`.ALT`), read as the client reads them.
//! [`mon_file`] does the same for `.MON`.

use super::mon_file::{self, no_file_name, read, readable, set_names, stored, tables};
use super::{LayoutStore, TableDocument};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table};
use crate::sdata::fields::{
    bytes_of, count, int_of, is_set, new_row, object_of, put_text, set, set_bytes, set_int,
    tables_of, take_text,
};

/// The largest character file the studio opens. The studio's own limit, not the game's: these lists are a few
/// kilobytes, each count in them is checked against the bytes that are left before anything is made of it, and a
/// file this long is no such list.
const MAX_FILE: usize = 32 * 1024 * 1024;
/// The largest number its `Reader::Float` takes.
const MAX_FLOAT: f32 = 1e8;
const NAMES: [&str; 2] = ["meshes", "textures"];
const TRAIL: [&str; 3] = ["trail_color", "trail_base", "trail_tip"];

/// The table the file at `path` (an archive path or a file's, `\` or `/` between folders) opens as, by its extension.
/// `.dat` is generic: a `.dat` is an emblem list only under `cloak\emblem\`.
pub fn schema_of_path(path: &str) -> Option<[u8; 4]> {
    let mut parts = path.rsplit(['\\', '/']);
    let extension = parts.next()?.rsplit_once('.')?.1;
    if !extension.eq_ignore_ascii_case("dat") {
        return schema_of(extension);
    }
    let mut under = |folder: &str| parts.next().is_some_and(|f| f.eq_ignore_ascii_case(folder));
    (under("emblem") && under("cloak")).then_some(*b"EMBL")
}

/// The table a file with this extension opens as.
pub fn schema_of(extension: &str) -> Option<[u8; 4]> {
    Some(match extension.to_ascii_lowercase().as_str() {
        "mon" => *b"MON_",
        "itm" => *b"ITM_",
        "mlt" => *b"MLT_",
        "alt" => *b"ALT_",
        other => return super::legacy_lists::schema_of(other),
    })
}

/// `bytes` as a `schema_id` table in `layout`. Refused: a file the client refuses.
pub fn open(
    schema_id: [u8; 4],
    bytes: &[u8],
    layout: u32,
    layouts: &LayoutStore,
) -> Result<Vec<u8>> {
    let schema = layouts.get(layout)?;
    let root = match &schema_id {
        b"MON_" => return mon_file::open(bytes, layout, layouts),
        b"ALT_" => ActionFile::parse(bytes)?.root(&schema)?,
        b"CPRO" | b"CTEX" | b"EMBL" => super::legacy_lists::root_of(schema_id, bytes, &schema)?,
        _ => MappingFile::parse(bytes, schema_id == *b"MLT_")?.root(&schema)?,
    };
    TableDocument::from_root(schema_id, layout, layouts, root)?.encode_verified(layouts)
}

/// The form `bytes` are in, in words, as [`open`] reads them: the signature, what that form holds,
/// and its rows. Refused as [`open`] refuses the file.
pub fn form_of(schema_id: [u8; 4], bytes: &[u8]) -> Result<String> {
    Ok(match &schema_id {
        b"MON_" => mon_file::form_of(bytes)?,
        b"CPRO" | b"CTEX" | b"EMBL" => super::legacy_lists::form_of(schema_id, bytes)?,
        b"ALT_" => {
            let file = ActionFile::parse(bytes)?;
            format!("AL3 action list · {} actions", file.actions.len())
        }
        _ => {
            let file = MappingFile::parse(bytes, schema_id == *b"MLT_")?;
            let form = match file.signature {
                b"ITM" => "ITM weapon list (version 1)",
                b"IT2" => {
                    "IT2 weapon list (version 2, with the weapon's place on each of 32 bodies)"
                }
                b"pandaIT2" => {
                    "pandaIT2 weapon list (with the weapon's place on each of 48 bodies)"
                }
                _ => "ML2 body part list",
            };
            format!("{form} · {} rows", file.entries.len())
        }
    })
}

/// The file again with `doc`'s values. `original` (the file as it was opened) gives what the grid does not show, to the
/// rows that came from it and, in an `.ITM`, to the new ones made from those. `doc` is the open session's own document:
/// in one decoded again every row has an origin, so a new row in a removed one's place would pass for it. Refused: a
/// value the client refuses or reads as another, and one the file has no place for.
pub fn write(doc: &TableDocument, original: &[u8]) -> Result<Vec<u8>> {
    write_as(doc, original, None, &mut Vec::new())
}

/// [`write`] in the format `to`: a `.MON` file as MO2 or MO4, an Episode 8 weapon list as ITM. `None`: its own. `notes`
/// gets what that format has no place for and the copy leaves out, and which rows new ones are held like.
pub fn write_as(
    doc: &TableDocument,
    original: &[u8],
    to: Option<&[u8]>,
    notes: &mut Vec<String>,
) -> Result<Vec<u8>> {
    let body = doc.schema_id == *b"MLT_";
    // What was written is read again: the client's rules are in `parse`.
    match (&doc.schema_id, to) {
        (b"MON_", None) => mon_file::write(doc, original),
        (b"CPRO" | b"CTEX" | b"EMBL", None) => super::legacy_lists::write(doc, original),
        (b"MON_", Some(b"MO2")) => mon_file::write_as(doc, original, Some(*b"MO2"), notes),
        (b"MON_", Some(b"MO4")) => mon_file::write_as(doc, original, Some(*b"MO4"), notes),
        (b"ALT_", None) => {
            let out = ActionFile::parse(original)?.update(doc)?.write();
            ActionFile::parse(&out).map(|_| out)
        }
        (b"MLT_" | b"ITM_", None) | (b"ITM_", Some(b"ITM")) => {
            let mut file = MappingFile::parse(original, body)?;
            if to.is_some() {
                file.leave_out_transforms(notes);
            }
            let out = file.update(doc, notes)?.write();
            MappingFile::parse(&out, body).map(|_| out)
        }
        _ => Err(FormatError::invalid("this file has no copy in that format")),
    }
}

/// [`write_as`] in the format `to`, and a weapon list's ITM made IT2 over `base`,
/// Episode 8's IT2 file of its name. The client reads an IT2 row as an ITM row and 32 places after it, where each body
/// holds the weapon. Each row takes the places of the base's
/// row of its index when that row names the same mesh and texture, as the client reads the names; any other row refuses
/// the whole change by name, and nothing is guessed. Read again without its
/// places, the IT2 file is the table's own ITM save byte for byte.
pub fn write_over(
    doc: &TableDocument,
    original: &[u8],
    to: &[u8],
    base: Option<&[u8]>,
    notes: &mut Vec<String>,
) -> Result<Vec<u8>> {
    if doc.schema_id != *b"ITM_" || to != b"IT2" {
        return write_as(doc, original, Some(to), notes);
    }
    let base = base.ok_or_else(|| {
        FormatError::invalid(
            "an IT2 file takes where each body holds each weapon from Episode 8's own file of this name: choose it",
        )
    })?;
    let base = MappingFile::parse(base, false)?;
    let own = write(doc, original)?;
    MappingFile::parse(&own, false)?.held_as(&base, &own)
}

/// An entry of an `.ITM` or `.MLT` file.
#[derive(Clone, Default)]
struct Entry {
    mesh: u32,
    texture: u32,
    effect: u32,
    ignored: u32,
    /// Any number but 0 is a trail.
    flag: u32,
    /// An ignored number, the colour (bytes R, G, B and an unused one), base and tip: in the file with the flag only.
    trail: [u32; 4],
    alpha: u32,
    /// Where the Episode 8 client holds the weapon on each body.
    transforms: Vec<u8>,
}

/// A `.ITM` (ITM, IT2 or pandaIT2) or `.MLT` (ML2) file.
struct MappingFile {
    signature: &'static [u8],
    /// [`NAMES`], as stored.
    names: [Vec<Vec<u8>>; 2],
    entries: Vec<Entry>,
}

impl MappingFile {
    fn body(&self) -> bool {
        self.signature == b"ML2"
    }

    /// The bytes after each row.
    fn transforms(&self) -> usize {
        match self.signature {
            b"IT2" => 32 * 32,
            b"pandaIT2" => 48 * 32,
            _ => 0,
        }
    }

    /// An Episode 8 file becomes an ITM one, whose rows are the same without [`Entry::transforms`].
    fn leave_out_transforms(&mut self, notes: &mut Vec<String>) {
        if self.transforms() == 0 {
            return;
        }
        self.signature = b"ITM";
        self.entries.iter_mut().for_each(|e| e.transforms.clear());
        notes.push(
            "Where each body holds the weapon is left out, for every row: an ITM file has no place for it"
                .to_owned(),
        );
    }

    /// The mesh and texture `e` names, as the client reads the names; `None` for none (-1).
    fn named(&self, e: &Entry) -> [Option<&[u8]>; 2] {
        let name = |list: usize, at: u32| {
            let at = usize::try_from(at as i32).ok()?;
            Some(read(&self.names[list][at]))
        };
        [name(0, e.mesh), name(1, e.texture)]
    }

    /// This ITM file as IT2, each row held where the row of its index in `base` (an IT2 file) is when that row names the
    /// same mesh and texture ([`write_over`]); `own`, this file's bytes, is what the IT2 file without its places must give.
    fn held_as(mut self, base: &Self, own: &[u8]) -> Result<Vec<u8>> {
        let text = |s: &[u8]| String::from_utf8_lossy(s).into_owned();
        if self.signature != b"ITM" {
            return Err(FormatError::invalid(format!(
                "this weapon list is {}: only an ITM weapon list is made IT2",
                text(self.signature)
            )));
        }
        if base.signature != b"IT2" {
            return Err(FormatError::invalid(format!(
                "the file chosen is {}, not an IT2 weapon list: choose Episode 8's IT2 file of this name",
                text(base.signature)
            )));
        }
        let shown = |name: Option<&[u8]>| name.map_or_else(|| "none".to_owned(), text);
        let mut places = Vec::with_capacity(self.entries.len());
        let mut unmatched = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            let [mesh, texture] = self.named(e);
            let row = base.entries.get(i);
            match row.filter(|b| base.named(b) == [mesh, texture]) {
                Some(b) => places.push(b.transforms.clone()),
                None => unmatched.push(format!("{i} ({}, {})", shown(mesh), shown(texture))),
            }
        }
        if !unmatched.is_empty() {
            return Err(FormatError::invalid(format!(
                "entries {}: Episode 8's file has no row there that names the same mesh and texture, so nothing was \
                 made. An IT2 file holds each weapon where Episode 8's own file does, and none is guessed: save it as \
                 ITM, or choose the file these rows come from",
                first_few(&unmatched)
            )));
        }
        for (e, places) in self.entries.iter_mut().zip(places) {
            e.transforms = places;
        }
        self.signature = b"IT2";
        let out = self.write();
        let mut again = Self::parse(&out, false)?;
        again.leave_out_transforms(&mut Vec::new());
        if again.write() != own {
            return Err(FormatError::invalid(
                "the IT2 file would not read back as this table, so nothing was made",
            ));
        }
        Ok(out)
    }

    fn parse(bytes: &[u8], body: bool) -> Result<Self> {
        let (mut r, signature) = if body {
            start(
                bytes,
                &[b"ML2"],
                "a body part list (an .MLT file starts with ML2)",
            )?
        } else {
            start(
                bytes,
                &[b"ITM", b"IT2", b"pandaIT2"],
                "a weapon list (an .ITM file starts with ITM, IT2 or pandaIT2)",
            )?
        };
        let mut file = Self {
            signature,
            names: Default::default(),
            entries: Vec::new(),
        };
        for (list, names) in NAMES.into_iter().zip(&mut file.names) {
            for i in 0..rows(&mut r, list, 65_536, 4)? {
                names.push(take_name(&mut r, list, i)?);
            }
        }
        for i in 0..rows(&mut r, "entries", 100_000, if body { 12 } else { 24 })? {
            let mut e = Entry {
                mesh: r.u32()?,
                texture: r.u32()?,
                // What the client gives a body part.
                effect: u32::MAX,
                ..Entry::default()
            };
            if !body {
                (e.effect, e.ignored, e.flag) = (r.u32()?, r.u32()?, r.u32()?);
                if e.flag != 0 {
                    e.trail = [r.u32()?, r.u32()?, r.u32()?, r.u32()?];
                }
            }
            e.alpha = r.u32()?;
            e.transforms = r.take(file.transforms())?.to_vec();
            let parts = [("mesh", e.mesh), ("texture", e.texture)];
            for ((field, at), names) in parts.into_iter().zip(&file.names) {
                let (at, len) = (at as i32, names.len());
                if at < -1 || usize::try_from(at).is_ok_and(|at| at >= len) {
                    return Err(FormatError::invalid(format!(
                        "entries {i}: {field} {at} is not in the file ({len} names, -1 for none)"
                    )));
                }
            }
            if body && e.alpha > 2 {
                return Err(FormatError::invalid(format!(
                    "entries {i}: {} {} is not 0 to 2",
                    title("alpha"),
                    e.alpha
                )));
            }
            readable_float(e.trail[2], || {
                format!("entries {i}: {}", title("trail_base"))
            })?;
            readable_float(e.trail[3], || {
                format!("entries {i}: {}", title("trail_tip"))
            })?;
            file.entries.push(e);
        }
        match r.remaining() {
            0 => Ok(file),
            more => Err(FormatError::invalid(format!(
                "{more} bytes after its last row: the studio does not open such a file, so that none is lost"
            ))),
        }
    }

    fn root(&self, schema: &Schema) -> Result<Table> {
        let object = object_of(schema, "MappingEntry")?;
        let mut entries = Vec::with_capacity(self.entries.len());
        for e in &self.entries {
            let mut row = new_row(schema, object)?;
            for (field, value) in [
                ("mesh", e.mesh),
                ("texture", e.texture),
                ("alpha", e.alpha),
                ("effect", e.effect),
                ("has_trail", u32::from(e.flag != 0)),
                ("trail_color", swap_color(e.trail[1])),
                ("trail_base", e.trail[2]),
                ("trail_tip", e.trail[3]),
            ] {
                set_int(schema, &mut row, field, value.into())?;
            }
            entries.push(row);
        }
        let mut root = new_row(schema, object_of(schema, "Mapping")?)?;
        for (list, names) in NAMES.into_iter().zip(&self.names) {
            set_names(schema, &mut root, list, names)?;
        }
        set(schema, &mut root, "entries", tables(entries))?;
        Ok(root)
    }

    fn update(mut self, doc: &TableDocument, notes: &mut Vec<String>) -> Result<Self> {
        let schema = &*doc.schema;
        for (list, names) in NAMES.into_iter().zip(&mut self.names) {
            let was = std::mem::take(names);
            for (i, row) in tables_of(schema, &doc.root, list)?.iter().enumerate() {
                let was = held(&was, i, row).map_or(&[][..], Vec::as_slice);
                let name = bytes_of(schema, row, "bytes")?;
                names.push(stored(name, was, || format!("{list} {i}"))?);
            }
        }
        let was = std::mem::take(&mut self.entries);
        let mut unplaced = Unplaced::default();
        let mut new = Vec::new();
        for (i, row) in tables_of(schema, &doc.root, "entries")?.iter().enumerate() {
            let known = held(&was, i, row);
            // An untouched duplicate is its source, byte for byte.
            let source = row.made_from.and_then(|at| was.get(at));
            let mut e = known.or(source).cloned().unwrap_or_default();
            // No transforms are made up. A row added after none (all were removed) takes the first row's.
            if known.is_none() && self.transforms() > 0 {
                let like = row.made_from.unwrap_or(0);
                let source = was.get(like).ok_or_else(|| {
                    FormatError::invalid(format!(
                        "entries {i} is new, and the file you opened has no row it could be held like: save a copy as \
                         ITM, or remove the new rows"
                    ))
                })?;
                e.transforms.clone_from(&source.transforms);
                new.push((i, like));
            }
            let e = match self.body() {
                true => body_part(schema, row, i, e, &mut unplaced)?,
                false => weapon(schema, row, i, e, &mut unplaced)?,
            };
            self.entries.push(e);
        }
        let (what, or) = match self.body() {
            true => ("an .MLT file", ""),
            false => ("a row without a trail", ", or switch \"Leaves a trail\" on"),
        };
        unplaced.refuse("entries", what, or)?;
        match &new[..] {
            [] => {}
            [(i, like)] => notes.push(format!(
                "Row {i} is new: it is held like row {like} of the file you opened."
            )),
            // New rows are the last ones.
            [(first, _), .., (last, _)] => {
                let alike = new.chunk_by(|a, b| a.1 == b.1).map(|rows| match rows {
                    [(i, like)] => format!("{i} like {like}"),
                    _ => format!(
                        "{} to {} like {}",
                        rows[0].0,
                        rows[rows.len() - 1].0,
                        rows[0].1
                    ),
                });
                notes.push(format!(
                    "Rows {first} to {last} are new. Each is held like a row of the file you opened: {}.",
                    first_few(&alike.collect::<Vec<_>>())
                ));
            }
        }
        Ok(self)
    }

    fn write(&self) -> Vec<u8> {
        let mut out = self.signature.to_vec();
        for names in &self.names {
            put(&mut out, &[names.len() as u32]);
            names.iter().for_each(|name| put_text(&mut out, name));
        }
        put(&mut out, &[self.entries.len() as u32]);
        for e in &self.entries {
            put(&mut out, &[e.mesh, e.texture]);
            if !self.body() {
                put(&mut out, &[e.effect, e.ignored, e.flag]);
                if e.flag != 0 {
                    put(&mut out, &e.trail);
                }
            }
            put(&mut out, &[e.alpha]);
            out.extend(&e.transforms);
        }
        out
    }
}

/// `e` with the values of row `i` of an `.MLT` file, which holds three of them.
fn body_part(
    schema: &Schema,
    row: &Table,
    i: usize,
    e: Entry,
    unplaced: &mut Unplaced,
) -> Result<Entry> {
    let value = |field| int_of(schema, row, field).map(|v| v as u32);
    // The file's rows show -1; a new row and an emptied cell have 0.
    if !matches!(value("effect")?, 0 | u32::MAX) {
        unplaced.add(i, "effect");
    }
    unplaced.look(schema, row, i, &["has_trail"])?;
    unplaced.look(schema, row, i, &TRAIL)?;
    Ok(Entry {
        mesh: value("mesh")?,
        texture: value("texture")?,
        alpha: value("alpha")?,
        ..e
    })
}

/// `e` with the values of row `i` of an `.ITM` file.
fn weapon(
    schema: &Schema,
    row: &Table,
    i: usize,
    e: Entry,
    unplaced: &mut Unplaced,
) -> Result<Entry> {
    let value = |field| int_of(schema, row, field).map(|v| v as u32);
    let [ignored, color, base, tip] = e.trail;
    let (flag, trail) = if value("has_trail")? == 0 {
        unplaced.look(schema, row, i, &TRAIL)?;
        (0, [0; 4])
    } else {
        let now = value("trail_color")?;
        if now > 0xFF_FFFF {
            return Err(FormatError::invalid(format!(
                "entries {i}: {} {now} is no colour: the highest is 16777215 (0xFFFFFF)",
                title("trail_color")
            )));
        }
        let trail = [
            ignored,
            (color & 0xFF00_0000) | swap_color(now),
            float(base, value("trail_base")?),
            float(tip, value("trail_tip")?),
        ];
        (e.flag.max(1), trail)
    };
    Ok(Entry {
        mesh: value("mesh")?,
        texture: value("texture")?,
        effect: value("effect")?,
        alpha: value("alpha")?,
        flag,
        trail,
        ..e
    })
}

#[derive(Default)]
struct Action {
    /// As stored.
    clip: Vec<u8>,
    /// End mode (the client reads its low byte), next, trail start and end, and 8 skipped bytes: in the file with a clip
    /// only.
    numbers: [u32; 6],
}

/// An `.ALT` file (AL3).
struct ActionFile {
    actions: Vec<Action>,
    /// What follows the last action: the client ignores it.
    rest: Vec<u8>,
}

impl ActionFile {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let what = "an action list (an .ALT file starts with AL3)";
        let (mut r, _) = start(bytes, &[b"AL3"], what)?;
        let mut actions = Vec::new();
        for i in 0..rows(&mut r, "actions", 4096, 4)? {
            let mut action = Action {
                clip: take_name(&mut r, "actions", i)?,
                ..Action::default()
            };
            if !read(&action.clip).is_empty() {
                for number in &mut action.numbers {
                    *number = r.u32()?;
                }
            }
            let [_, _, start, end, ..] = action.numbers;
            readable_float(start, || format!("actions {i}: {}", title("trail_start")))?;
            readable_float(end, || format!("actions {i}: {}", title("trail_end")))?;
            actions.push(action);
        }
        let rest = r.take(r.remaining())?.to_vec();
        Ok(Self { actions, rest })
    }

    fn root(&self, schema: &Schema) -> Result<Table> {
        let object = object_of(schema, "ActionEntry")?;
        let mut actions = Vec::with_capacity(self.actions.len());
        for a in &self.actions {
            let mut row = new_row(schema, object)?;
            set_bytes(schema, &mut row, "clip", read(&a.clip))?;
            let [mode, next, start, end, ..] = a.numbers;
            for (field, value) in [
                ("end_mode", mode & 255),
                ("next", next),
                ("trail_start", start),
                ("trail_end", end),
            ] {
                set_int(schema, &mut row, field, value.into())?;
            }
            actions.push(row);
        }
        let mut root = new_row(schema, object_of(schema, "ActionTable")?)?;
        set(schema, &mut root, "actions", tables(actions))?;
        Ok(root)
    }

    fn update(self, doc: &TableDocument) -> Result<Self> {
        let schema = &*doc.schema;
        let mut actions = Vec::new();
        let mut unplaced = Unplaced::default();
        for (i, row) in tables_of(schema, &doc.root, "actions")?.iter().enumerate() {
            let value = |field| int_of(schema, row, field).map(|v| v as u32);
            let new = Action::default();
            let was = held(&self.actions, i, row).unwrap_or(&new);
            let clip = bytes_of(schema, row, "clip")?;
            let clip = stored(clip, &was.clip, || format!("actions {i} clip"))?;
            let numbers = if read(&clip).is_empty() {
                let numbers = ["end_mode", "next", "trail_start", "trail_end"];
                unplaced.look(schema, row, i, &numbers)?;
                [0; 6]
            } else {
                let mode = value("end_mode")?;
                if mode > 255 {
                    return Err(FormatError::invalid(format!(
                        "actions {i}: \"{}\" {mode} is read as {}: the game reads 0 to 255",
                        title("end_mode"),
                        mode & 255
                    )));
                }
                let [was_mode, _, start, end, skipped @ ..] = was.numbers;
                [
                    (was_mode & !255) | mode,
                    value("next")?,
                    float(start, value("trail_start")?),
                    float(end, value("trail_end")?),
                    skipped[0],
                    skipped[1],
                ]
            };
            actions.push(Action { clip, numbers });
        }
        unplaced.refuse(
            "actions",
            "a row without a clip",
            ", or give the row a clip",
        )?;
        Ok(Self { actions, ..self })
    }

    fn write(&self) -> Vec<u8> {
        let mut out = b"AL3".to_vec();
        put(&mut out, &[self.actions.len() as u32]);
        for a in &self.actions {
            put_text(&mut out, &a.clip);
            if !read(&a.clip).is_empty() {
                put(&mut out, &a.numbers);
            }
        }
        out.extend(&self.rest);
        out
    }
}

/// What the file holds for row `i`, when the row came from it. These rows are added and removed at the end only, so a
/// row that came from the file is still at its place.
fn held<'a, T>(was: &'a [T], i: usize, row: &Table) -> Option<&'a T> {
    was.get(i).filter(|_| row.origin.is_some())
}

/// A reader behind the signature, and which of `known` it is.
fn start<'a>(
    bytes: &'a [u8],
    known: &[&'static [u8]],
    what: &str,
) -> Result<(ByteReader<'a>, &'static [u8])> {
    if bytes.len() > MAX_FILE {
        return Err(FormatError::invalid(
            "larger than 32 MiB: the studio does not open so large a file",
        ));
    }
    let found = known.iter().find(|s| bytes.starts_with(s));
    let signature = *found.ok_or_else(|| FormatError::invalid(format!("is not {what}")))?;
    let mut r = ByteReader::new(bytes, "a character file");
    r.take(signature.len())?;
    Ok((r, signature))
}

/// The count of a list of at most `limit` rows, each at least `width` bytes.
fn rows(r: &mut ByteReader<'_>, what: &str, limit: u32, width: usize) -> Result<usize> {
    let found = r.clone().u32()?;
    if found > limit {
        return Err(FormatError::invalid(format!(
            "{found} {what}: the game reads at most {limit}"
        )));
    }
    count(r, limit, width)
}

/// A name as stored. Where a `.MON` file's bad name is read as none, here the client refuses the whole file.
fn take_name(r: &mut ByteReader<'_>, what: &str, i: usize) -> Result<Vec<u8>> {
    let name = take_text(r)?;
    match readable(&name) {
        Some(_) => Ok(name),
        None => Err(no_file_name(&format!("{what} {i}"), &name)),
    }
}

fn readable_float(bits: u32, at: impl FnOnce() -> String) -> Result<()> {
    let value = f32::from_bits(bits);
    if value.abs() <= MAX_FLOAT {
        return Ok(());
    }
    Err(FormatError::invalid(format!(
        "{} {value} is no number the game reads: -{MAX_FLOAT} to {MAX_FLOAT}",
        at()
    )))
}

/// `now`, or the same number as the file has it: the grid does not keep the sign of a -0.
fn float(was: u32, now: u32) -> u32 {
    if f32::from_bits(was) == f32::from_bits(now) {
        was
    } else {
        now
    }
}

/// The file's colour (bytes R, G, B) as the grid's 0xRRGGBB, and back.
fn swap_color(color: u32) -> u32 {
    color.swap_bytes() >> 8
}

/// What the grid calls a column (`src/features/record/forms.ts`).
fn title(field: &'static str) -> &'static str {
    match field {
        "alpha" => "Transparency",
        "effect" => "Effect",
        "has_trail" => "Leaves a trail",
        "trail_color" => "Trail color",
        "trail_base" => "Trail starts at",
        "trail_tip" => "Trail ends at",
        "end_mode" => "At the end",
        "next" => "Next motion",
        "trail_start" => "From frame",
        "trail_end" => "To frame",
        "extended_reference" => "Effect file 5",
        "has_extended_reference" => "Has effect file 5",
        other => other,
    }
}

/// The numbers that are not 0 and that the file has no place for. One message names them all.
#[derive(Default)]
pub(super) struct Unplaced {
    rows: Vec<usize>,
    columns: Vec<&'static str>,
}

impl Unplaced {
    pub(super) fn add(&mut self, i: usize, field: &'static str) {
        if self.rows.last() != Some(&i) {
            self.rows.push(i);
        }
        if !self.columns.contains(&field) {
            self.columns.push(field);
        }
    }

    fn look(
        &mut self,
        schema: &Schema,
        row: &Table,
        i: usize,
        fields: &[&'static str],
    ) -> Result<()> {
        for field in fields {
            if is_set(schema, row, field)? {
                self.add(i, field);
            }
        }
        Ok(())
    }

    /// `what` has no place for them; `or`: what helps besides setting them to 0.
    pub(super) fn refuse(&self, list: &str, what: &str, or: &str) -> Result<()> {
        let rows: Vec<_> = self.rows.iter().map(usize::to_string).collect();
        let columns: Vec<_> = self.columns.iter().map(|c| title(c)).collect();
        let total = match rows.len() {
            0 => return Ok(()),
            all if all > NAMED => format!(" ({all} rows)"),
            _ => String::new(),
        };
        Err(FormatError::invalid(format!(
            "{list} {}{total}: {what} has no place for {}. Set these to 0{or}",
            first_few(&rows),
            columns.join(", ")
        )))
    }
}

/// How many rows a message names.
const NAMED: usize = 5;

pub(super) fn first_few(all: &[String]) -> String {
    let first = all[..all.len().min(NAMED)].join(", ");
    match all.len().saturating_sub(NAMED) {
        0 => first,
        more => format!("{first} and {more} more"),
    }
}

fn put(out: &mut Vec<u8>, numbers: &[u32]) {
    out.extend(numbers.iter().flat_map(|n| n.to_le_bytes()));
}

#[cfg(test)]
mod format_real_tests;
#[cfg(test)]
mod format_tests;
#[cfg(test)]
mod list_edit_tests;
