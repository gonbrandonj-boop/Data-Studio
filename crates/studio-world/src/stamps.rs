//! Stamps: rows of both halves of a map saved as one piece, to be put down on any map of the same client. They are kept
//! in `stamps.json` of the client's own folder, beside its maps' folders. A stamp keeps its last versions, so a copy
//! linked to it ([`crate::linked`]) can tell its own changes from the stamp's. The rows themselves are the window's:
//! here they are only kept, bounded, and handed back.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Result, kept};

const FILE: &str = "stamps.json";
/// The longest name, in characters.
const LONGEST: usize = 80;
/// The longest kind (a village, a camp, a forest cluster: what the stamp is, to find it by), in characters.
const LONGEST_KIND: usize = 40;
/// The most stamps of one client.
const MOST: usize = 500;
/// The versions of a stamp kept: a copy linked to an older one is cut.
const VERSIONS: usize = 20;
/// The most a version's rows take, written out.
const MOST_ROWS_BYTES: usize = 2 << 20;
/// The most a picture takes, as its data URL.
const MOST_PICTURE: usize = 512 << 10;
/// The largest stamps file read or written.
const MOST_BYTES: u64 = 128 << 20;
const PICTURES: [&str; 2] = ["data:image/png;base64,", "data:image/jpeg;base64,"];

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// One saved state of a stamp's rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub version: u32,
    /// Milliseconds since 1970.
    pub at: u64,
    /// The rows, as the window made them: `{ "server": [...], "client": [...] }`.
    pub rows: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    pub id: u64,
    pub name: String,
    /// Milliseconds since 1970.
    pub made: u64,
    /// The newest version's number.
    pub version: u32,
    /// A small picture of it, as a data URL.
    pub picture: Option<String>,
    /// What it is (a village, a camp, a forest cluster), to find it by; none: not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Oldest first; the last is `version`.
    pub versions: Vec<Version>,
}

/// The stamps of one client, in its folder.
pub struct Stamps {
    dir: PathBuf,
}

fn name_of(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the stamp a name first".to_owned());
    }
    if name.chars().count() > LONGEST {
        return Err(format!("A stamp's name is at most {LONGEST} characters"));
    }
    Ok(name.to_owned())
}

/// A kind as kept: trimmed; nothing left is no kind.
fn kind_of(kind: &str) -> Result<Option<String>> {
    let kind = kind.trim();
    if kind.chars().count() > LONGEST_KIND {
        return Err(format!(
            "A stamp's kind is at most {LONGEST_KIND} characters"
        ));
    }
    Ok((!kind.is_empty()).then(|| kind.to_owned()))
}

fn picture_of(picture: Option<String>) -> Result<Option<String>> {
    match picture {
        Some(p) if p.len() > MOST_PICTURE => Err("The stamp's picture is too large".to_owned()),
        Some(p) if !PICTURES.iter().any(|s| p.starts_with(s)) => {
            Err("The stamp's picture is not a PNG or JPEG".to_owned())
        }
        p => Ok(p),
    }
}

/// Refuses rows that are not `{ "server": [...], "client": [...] }` with something in them, or are too large.
fn rows_of(rows: Value) -> Result<Value> {
    let list = |key: &str| rows.get(key).and_then(Value::as_array).map(Vec::len);
    match (list("server"), list("client")) {
        (Some(s), Some(c)) if s + c > 0 => {}
        (Some(_), Some(_)) => return Err("A stamp holds at least one row".to_owned()),
        _ => return Err("The stamp's rows are not in the form the studio keeps".to_owned()),
    }
    let size = serde_json::to_vec(&rows).map_err(|e| e.to_string())?.len();
    if size > MOST_ROWS_BYTES {
        return Err("The stamp holds too many rows: mark a smaller box".to_owned());
    }
    Ok(rows)
}

impl Stamps {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn read(&self) -> Result<Vec<Stamp>> {
        kept::read(&self.dir.join(FILE), MOST_BYTES)
    }

    fn write(&self, stamps: Vec<Stamp>) -> Result<Vec<Stamp>> {
        let size = serde_json::to_vec(&stamps)
            .map_err(|e| e.to_string())?
            .len();
        if size as u64 > MOST_BYTES {
            return Err("The client's stamps are too many to keep: take some out first".to_owned());
        }
        kept::write(&self.dir.join(FILE), &stamps)?;
        Ok(stamps)
    }

    /// Every stamp, oldest first.
    pub fn list(&self) -> Result<Vec<Stamp>> {
        let _one = Self::lock();
        self.read()
    }

    /// A new stamp of `rows`, or with `id` a new version of that stamp (its name and picture as given).
    pub fn save(
        &self,
        id: Option<u64>,
        name: &str,
        picture: Option<String>,
        rows: Value,
        at: u64,
    ) -> Result<Vec<Stamp>> {
        self.save_of_kind(id, name, None, picture, rows, at)
    }

    /// [`Self::save`], and what the stamp is: `kind` none leaves a stamp's kind as it is (a new one has none), an
    /// empty one takes it away.
    pub fn save_of_kind(
        &self,
        id: Option<u64>,
        name: &str,
        kind: Option<&str>,
        picture: Option<String>,
        rows: Value,
        at: u64,
    ) -> Result<Vec<Stamp>> {
        let (name, picture, rows) = (name_of(name)?, picture_of(picture)?, rows_of(rows)?);
        let kind = kind.map(kind_of).transpose()?;
        let _one = Self::lock();
        let mut stamps = self.read()?;
        match id {
            Some(id) => {
                let stamp = stamps
                    .iter_mut()
                    .find(|s| s.id == id)
                    .ok_or("That stamp is not there any more")?;
                let version = stamp
                    .version
                    .checked_add(1)
                    .ok_or("The stamp cannot take another version")?;
                stamp.versions.push(Version { version, at, rows });
                let over = stamp.versions.len().saturating_sub(VERSIONS);
                stamp.versions.drain(..over);
                (stamp.version, stamp.name, stamp.picture) = (version, name, picture);
                if let Some(kind) = kind {
                    stamp.kind = kind;
                }
            }
            None => {
                if stamps.len() >= MOST {
                    return Err(format!(
                        "This client has {MOST} stamps: take some out first"
                    ));
                }
                let id = (stamps.iter().map(|s| s.id).max().unwrap_or(0))
                    .checked_add(1)
                    .ok_or("The client's stamps cannot take another")?;
                stamps.push(Stamp {
                    id,
                    name,
                    made: at,
                    version: 1,
                    picture,
                    kind: kind.flatten(),
                    versions: vec![Version {
                        version: 1,
                        at,
                        rows,
                    }],
                });
            }
        }
        self.write(stamps)
    }

    /// Renames stamp `id`, or takes it out.
    pub fn set(&self, id: u64, name: Option<&str>, remove: bool) -> Result<Vec<Stamp>> {
        let name = name.map(name_of).transpose()?;
        let _one = Self::lock();
        let mut stamps = self.read()?;
        let at = stamps
            .iter()
            .position(|s| s.id == id)
            .ok_or("That stamp is not there any more")?;
        if remove {
            stamps.remove(at);
        } else if let Some(name) = name {
            stamps[at].name = name;
        }
        self.write(stamps)
    }
}

#[cfg(test)]
#[path = "stamps_tests.rs"]
mod tests;
