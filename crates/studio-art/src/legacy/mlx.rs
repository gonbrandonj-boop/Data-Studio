//! An old client's `.MLX` set list, a set of four body parts each (its upper, lower, foot and
//! hand), read and written byte for byte. No game client reads it: game.exe has no `.MLX` reader and the client's pack
//! leaves the files out (equipment goes through the `.MLT` lists).
//! So the layout is measured from the files alone (every non-empty one of
//! Episodes 6 and 8 reads to its last byte): MLX2 is `MLX2`, a count, then each set its number, a counted name and four
//! parts, each a counted texture name, a counted mesh name and a number; MLX1 has no signature and no number. A counted
//! name is a 32-bit length, then that many bytes ending in a NUL. The part order is the body lists' the parts' files
//! are found in: of Episode 6's 15,744 parts, 15,732 name the mesh and texture of a row of that part's own list.

use serde::{Deserialize, Serialize};

use super::Cursor;
use super::looks::{Drawn, Part, Tables, body_clips};
use crate::error::{FormatError, Result};
use crate::file_name::{decode_ansi, encode_ansi};
use crate::tables::looks::{Body, ItemLook, body_parts};

/// The body list each part of a set matches (`<stem>_<part>.MLT`).
pub const PARTS: [&str; 4] = ["upper", "lower", "foot", "hand"];
const SIGNATURE: &[u8; 4] = b"MLX2";
/// What the words say of every `.MLX`.
pub const NO_READER: &str = "No game client reads .MLX files: game.exe has no .MLX reader and its pack leaves them out; \
     the game puts clothes on through the .MLT lists. The sets are shown and kept here for their \
     own sake. Which part is the upper, lower, foot or hand, and the number after each part (drawn as its alpha), are \
     inferred from the files, as no reader says: 15,732 of Episode 6's 15,744 parts name a mesh of that part's .MLT list, \
     and 15,343 of those numbers are the alpha of the .MLT row naming the same mesh and texture.";

fn refuse(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

/// A counted name as stored: its bytes after the length, its NUL included.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Name(Vec<u8>);

impl Name {
    fn text(&self) -> String {
        let end = self.0.iter().position(|&b| b == 0).unwrap_or(self.0.len());
        decode_ansi(&self.0[..end])
    }

    /// `text` as a name, kept as `old` stores it when it is the same text.
    fn typed(text: &str, old: Option<&Name>, what: &str) -> Result<Name> {
        if let Some(old) = old.filter(|o| o.text() == text) {
            return Ok(old.clone());
        }
        let mut bytes = encode_ansi(text).ok_or_else(|| {
            refuse(format!(
                "{what} \"{text}\" has a character Windows-1252 cannot hold"
            ))
        })?;
        if bytes
            .iter()
            .any(|&b| b < 32 || b == 127 || b"\\/:".contains(&b))
        {
            return Err(refuse(format!(
                "{what} \"{text}\" cannot hold \\, /, : or a control character"
            )));
        }
        bytes.push(0);
        Ok(Name(bytes))
    }
}

/// One part of a set: its texture and mesh, in `Character\<race>\DDS` and `\3DC`, and MLX2's number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPart {
    pub texture: String,
    pub mesh: String,
    /// MLX2's number after the names (0 or 1 in every file); MLX1 has none.
    pub number: Option<u32>,
}

/// A set as the page shows and gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Set {
    pub id: u32,
    pub name: String,
    pub parts: Vec<SetPart>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredPart {
    texture: Name,
    mesh: Name,
    number: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredSet {
    id: u32,
    name: Name,
    parts: Vec<StoredPart>,
}

/// A set list as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetList {
    /// MLX2 (with its signature and a number per part), else MLX1.
    pub second: bool,
    sets: Vec<StoredSet>,
}

fn name(r: &mut Cursor<'_>) -> Result<Name> {
    let size = r.u32()? as usize;
    if size > r.left() {
        return Err(refuse(format!(
            "a name at byte {} runs past the file's end",
            r.at - 4
        )));
    }
    Ok(Name(r.take(size)?.to_vec()))
}

impl SetList {
    /// `bytes` read; `None` for a file of 0 bytes, which holds no set (ten of Episode 8's).
    pub fn read(bytes: &[u8]) -> Result<Option<SetList>> {
        if bytes.is_empty() {
            return Ok(None);
        }
        let second = bytes.starts_with(SIGNATURE);
        let mut r = Cursor::new(bytes, |at| {
            format!("The .MLX file ends early, at byte {at}")
        });
        if second {
            r.take(4)?;
        }
        let count = r.u32()? as usize;
        // Each set takes at least its number, its name's length and four parts of two lengths.
        if count > r.left() / 40 {
            return Err(refuse(format!("{count} sets do not fit the file")));
        }
        let mut sets = Vec::with_capacity(count);
        for _ in 0..count {
            let id = r.u32()?;
            let set_name = name(&mut r)?;
            let mut parts = Vec::with_capacity(4);
            for _ in 0..4 {
                let texture = name(&mut r)?;
                let mesh = name(&mut r)?;
                let number = if second { Some(r.u32()?) } else { None };
                parts.push(StoredPart {
                    texture,
                    mesh,
                    number,
                });
            }
            sets.push(StoredSet {
                id,
                name: set_name,
                parts,
            });
        }
        if r.left() > 0 {
            return Err(refuse(format!(
                "{} bytes follow the last set: this is no .MLX layout the studio knows",
                r.left()
            )));
        }
        Ok(Some(SetList { second, sets }))
    }

    /// The file again.
    pub fn write(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if self.second {
            out.extend_from_slice(SIGNATURE);
        }
        let counted = |out: &mut Vec<u8>, n: &Name| {
            out.extend_from_slice(&(n.0.len() as u32).to_le_bytes());
            out.extend_from_slice(&n.0);
        };
        out.extend_from_slice(&(self.sets.len() as u32).to_le_bytes());
        for set in &self.sets {
            out.extend_from_slice(&set.id.to_le_bytes());
            counted(&mut out, &set.name);
            for part in &set.parts {
                counted(&mut out, &part.texture);
                counted(&mut out, &part.mesh);
                if let Some(n) = part.number {
                    out.extend_from_slice(&n.to_le_bytes());
                }
            }
        }
        out
    }

    /// The form in words.
    pub fn form(&self) -> String {
        let form = match self.second {
            true => "MLX2 set list (a number after each part)",
            false => "MLX1 set list",
        };
        format!("{form} · {} sets", self.sets.len())
    }

    /// The parts naming `name` (any case) as their mesh (`texture` false) or texture: each set's number and the part's
    /// place in it ([`PARTS`]).
    pub fn naming(&self, texture: bool, name: &str) -> Vec<(u32, usize)> {
        let mut out = Vec::new();
        for set in &self.sets {
            for (p, part) in set.parts.iter().enumerate() {
                let named = if texture { &part.texture } else { &part.mesh };
                if named.text().eq_ignore_ascii_case(name) {
                    out.push((set.id, p));
                }
            }
        }
        out
    }

    /// The sets as the page shows them.
    pub fn sets(&self) -> Vec<Set> {
        (self.sets.iter())
            .map(|s| Set {
                id: s.id,
                name: s.name.text(),
                parts: (s.parts.iter())
                    .map(|p| SetPart {
                        texture: p.texture.text(),
                        mesh: p.mesh.text(),
                        number: p.number,
                    })
                    .collect(),
            })
            .collect()
    }

    /// The list with `sets` in its place: every set it has, changed or not, then any new ones after them. What is the
    /// same text as before keeps its stored bytes. Refused, in words: a set left out or renumbered, a part missing, or a
    /// number in an MLX1 file (which has no place for one) or missing in an MLX2 file.
    pub fn with(&self, sets: &[Set]) -> Result<SetList> {
        if sets.len() < self.sets.len() {
            return Err(refuse(
                "A set is added or changed here, never taken out: every set the file has must stay",
            ));
        }
        let mut out = Vec::with_capacity(sets.len());
        for (i, set) in sets.iter().enumerate() {
            let old = self.sets.get(i);
            let id = old.map_or(i as u32, |o| o.id);
            if set.id != id {
                return Err(refuse(format!(
                    "Set {i} is number {id}: a set keeps its number"
                )));
            }
            if set.parts.len() != 4 {
                return Err(refuse(format!(
                    "Set {id} has {} parts: a set has four",
                    set.parts.len()
                )));
            }
            let mut parts = Vec::with_capacity(4);
            for (p, part) in set.parts.iter().enumerate() {
                let was = old.map(|o| &o.parts[p]);
                if part.number.is_some() != self.second {
                    return Err(refuse(match self.second {
                        true => format!(
                            "Set {id}'s {} has no number: an MLX2 part has one",
                            PARTS[p]
                        ),
                        false => format!(
                            "Set {id}'s {} has a number: an MLX1 file has no place for one",
                            PARTS[p]
                        ),
                    }));
                }
                let what = |kind: &str| format!("Set {id}'s {} {kind}", PARTS[p]);
                parts.push(StoredPart {
                    texture: Name::typed(&part.texture, was.map(|w| &w.texture), &what("texture"))?,
                    mesh: Name::typed(&part.mesh, was.map(|w| &w.mesh), &what("mesh"))?,
                    number: part.number,
                });
            }
            let name = Name::typed(&set.name, old.map(|o| &o.name), &format!("Set {id}'s name"))?;
            out.push(StoredSet { id, name, parts });
        }
        Ok(SetList {
            second: self.second,
            sets: out,
        })
    }
}

/// The bodies whose profile is the `.MLX` at `path` (`Character\<race>\<stem>.MLX`): those of the classes their race
/// has, by the profile the client gives each.
pub fn bodies_of(path: &str) -> Vec<Body> {
    let path = super::looks::in_client(path);
    let mut bodies = Vec::new();
    for race in 0..4 {
        for job in 0..6 {
            for sex in 0..2 {
                let body = Body { race, job, sex };
                let Ok((folder, stem)) = body.profile() else {
                    continue;
                };
                let file = format!(r"Character\{folder}\{stem}.MLX");
                if body.may_wear(u8::MAX, &[true; 6], 0) && file.eq_ignore_ascii_case(path) {
                    bodies.push(body);
                }
            }
        }
    }
    bodies
}

/// Set `set` on `body`, as the page draws it: the body bare (row 0 of each of its lists, face 0, hair 0, no helmet,
/// [`body_parts`]) with the set's four parts in place of its upper, lower, foot and hand, each from
/// `Character\<race>\3DC` and `\DDS`, moved by the body's actions. Every part is one the client may lack: it is left
/// out then. A part's alpha byte is MLX2's number (MLX1: 0).
pub fn on_body(
    list: &SetList,
    set: usize,
    body: &Body,
    tables: &mut Tables<'_>,
) -> std::result::Result<Drawn, String> {
    let set = list
        .sets
        .get(set)
        .ok_or_else(|| format!("the file has no set {set}"))?;
    let (race, stem) = body.profile()?;
    let folder = format!(r"Character\{race}");
    let mut docs = Vec::new();
    for name in crate::tables::looks::PARTS.iter().chain(&["hair"]) {
        docs.push(tables(&format!(r"{folder}\{stem}_{name}.MLT"))?);
    }
    let lists: Vec<_> = (docs.iter())
        .map(|d| d.as_deref().map(|d| (&*d.schema, &d.root)))
        .collect();
    let bare = ItemLook::Record {
        archive_id: 0,
        entry: 0,
        model: 0,
    };
    let found = body_parts(&bare, None, (&folder, stem), &lists).map_err(|e| e.to_string())??;
    let mut drawn = Drawn {
        worn: true,
        ..Drawn::default()
    };
    let push = |drawn: &mut Drawn, mesh: String, texture: Option<String>, alpha: u8| {
        let reader = super::reader_of(&mesh)
            .ok_or_else(|| format!("{mesh} is no mesh an old client reads"))?;
        drawn.optional.push(drawn.parts.len());
        drawn.parts.push(Part {
            mesh,
            reader,
            texture,
            alpha,
            hold: None,
        });
        Ok::<_, String>(())
    };
    for part in found.into_iter().filter(|p| !PARTS.contains(&p.name)) {
        push(
            &mut drawn,
            part.files.mesh,
            part.files.texture,
            part.files.alpha,
        )?;
    }
    for part in &set.parts {
        let texture = Some(part.texture.text())
            .filter(|t| !t.is_empty())
            .map(|t| format!(r"{folder}\DDS\{t}"));
        let alpha = part.number.map_or(0, |n| u8::try_from(n).unwrap_or(1));
        push(
            &mut drawn,
            format!(r"{folder}\3DC\{}", part.mesh.text()),
            texture,
            alpha,
        )?;
    }
    let (clips, note) = body_clips(&format!(r"{folder}\{stem}_action.alt"), tables)?;
    drawn.clips = clips;
    drawn.notes.extend(note);
    Ok(drawn)
}

#[cfg(test)]
#[path = "mlx_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "mlx_tests.rs"]
mod tests;
