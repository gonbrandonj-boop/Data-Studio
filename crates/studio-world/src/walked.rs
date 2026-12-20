//! "Walked since edit": a map is red after a save that changed what decides where players and monsters go (its walls,
//! areas, portals or ground) until someone says they walked it. Kept in `walked.json` beside the map's history.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::{Entry, Half, Result, kept};

const FILE: &str = "walked.json";
/// The largest mark file read.
const MOST_BYTES: u64 = 64 << 10;
/// The most map folders looked at for the Maps page.
const MOST_MAPS: usize = 5_000;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The lists whose changes matter, by half, with their names.
const SERVER: [(&str, &str); 5] = [
    ("walls", "walls"),
    ("monster_areas", "monster areas"),
    ("respawn_areas", "respawn areas"),
    ("named_areas", "named areas"),
    ("portals", "portals"),
];
const CLIENT: [(&str, &str); 3] = [
    ("ground", "ground"),
    ("portals", "the client's portals"),
    ("namedBoxes", "the client's named boxes"),
];

/// One map's mark: when an edit that matters was last saved and what it changed, and when it was last walked
/// (milliseconds since 1970).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub edited: Option<u64>,
    pub what: Vec<String>,
    pub walked: Option<u64>,
}

impl Mark {
    /// Edited after it was last walked.
    pub fn red(&self) -> bool {
        self.edited
            .is_some_and(|e| self.walked.is_none_or(|w| w < e))
    }
}

/// The names of what matters that record `entry` changed; none for the first look at a half.
pub fn matters(entry: &Entry) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for half in Half::BOTH {
        let Some(save) = entry.half(half).filter(|s| !s.first) else {
            continue;
        };
        let names: &[(&str, &str)] = match half {
            Half::Server => &SERVER,
            Half::Client => &CLIENT,
        };
        for change in &save.changes {
            // A half whose rows could not be compared may have changed anything.
            let name = match change.list.as_str() {
                "" => Some(half.name()),
                list => names.iter().find(|(k, _)| *k == list).map(|(_, n)| *n),
            };
            if let Some(name) = name.filter(|n| !out.iter().any(|o| o == n)) {
                out.push(name.to_owned());
            }
        }
    }
    out
}

/// The walked mark of one map, in its history folder.
pub struct Walked {
    dir: PathBuf,
}

impl Walked {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn mark(&self) -> Result<Mark> {
        let _one = Self::lock();
        kept::read(&self.dir.join(FILE), MOST_BYTES)
    }

    /// Marks the map red when record `entry`, made at `at`, changed what matters; the mark as it is after.
    pub fn saved(&self, at: u64, entry: &Entry) -> Result<Mark> {
        let what = matters(entry);
        let _one = Self::lock();
        let mut mark: Mark = kept::read(&self.dir.join(FILE), MOST_BYTES)?;
        if what.is_empty() {
            return Ok(mark);
        }
        // What an earlier edit changed is still not walked: it stays named.
        if !mark.red() {
            mark.what.clear();
        }
        for w in what {
            if !mark.what.contains(&w) {
                mark.what.push(w);
            }
        }
        mark.edited = Some(at);
        kept::write(&self.dir.join(FILE), &mark)?;
        Ok(mark)
    }

    /// [`Walked::saved`] over a mark that cannot be read (spoiled or too large): written anew, red from `at`, since
    /// whether the map was walked is not known any more.
    pub fn saved_anew(&self, at: u64, entry: &Entry) -> Result<Mark> {
        let mut what = matters(entry);
        if what.is_empty() {
            what.push("the map (its walked mark could not be read)".to_owned());
        }
        let _one = Self::lock();
        let mark = Mark {
            edited: Some(at),
            what,
            walked: None,
        };
        kept::write(&self.dir.join(FILE), &mark)?;
        Ok(mark)
    }

    /// Someone walked the map at `at`.
    pub fn walked(&self, at: u64) -> Result<Mark> {
        let _one = Self::lock();
        let mut mark: Mark = kept::read(&self.dir.join(FILE), MOST_BYTES)?;
        mark.walked = Some(at.max(mark.edited.unwrap_or(0)));
        kept::write(&self.dir.join(FILE), &mark)?;
        Ok(mark)
    }
}

/// The mark of each map kept under `root` (the folders `map-<n>`), by number; a map without one is left out, and one
/// that cannot be read is said so.
pub fn marks_under(root: &Path) -> Vec<(u32, Result<Mark>)> {
    let Ok(dirs) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dir in dirs.flatten().take(MOST_MAPS) {
        let name = dir.file_name();
        let Some(number) = name
            .to_str()
            .and_then(|n| n.strip_prefix("map-"))
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        if dir.path().join(FILE).exists() {
            out.push((number, Walked::new(dir.path()).mark()));
        }
    }
    out.sort_by_key(|(n, _)| *n);
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{Change, HalfSave};

    fn entry(server: &[&str], first: bool) -> Entry {
        let changes = server
            .iter()
            .map(|l| Change {
                list: (*l).to_owned(),
                row: Some(0),
                words: String::new(),
            })
            .collect();
        Entry {
            id: 2,
            at: 0,
            server: Some(HalfSave {
                sha: String::new(),
                first,
                changes,
                more: 0,
            }),
            client: None,
            name: String::new(),
            before: crate::store::Before::default(),
        }
    }

    #[test]
    fn only_walls_areas_portals_and_ground_matter() {
        assert!(matters(&entry(&["npcs", "objects"], false)).is_empty());
        assert!(matters(&entry(&["walls"], true)).is_empty());
        assert_eq!(
            matters(&entry(&["portals", "walls", "portals"], false)),
            ["portals", "walls"]
        );
        assert_eq!(matters(&entry(&[""], false)), ["the server map"]);
    }

    #[test]
    fn a_map_is_red_from_an_edit_that_matters_until_it_is_walked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("client");
        let walked = Walked::new(root.join("map-7"));
        assert!(!walked.mark().unwrap().red());
        assert!(!walked.saved(10, &entry(&["npcs"], false)).unwrap().red());
        let red = walked.saved(20, &entry(&["walls"], false)).unwrap();
        assert!(red.red());
        let still = walked.saved(30, &entry(&["portals"], false)).unwrap();
        assert_eq!(still.what, ["walls", "portals"]);
        assert!(!walked.walked(25).unwrap().red());
        let again = walked.saved(40, &entry(&["monster_areas"], false)).unwrap();
        assert_eq!(again.what, ["monster areas"]);
        let marks = marks_under(&root);
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].0, 7);
        assert!(marks[0].1.as_ref().unwrap().red());
    }
}
