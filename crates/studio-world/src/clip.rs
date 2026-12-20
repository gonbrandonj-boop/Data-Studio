//! What was copied last on a map's page: the rows of both halves as the window read them, each file by its *name* and
//! each place from the copy's middle, kept in `clip.json` of the studio's own world folder so that a paste works on
//! another map and after the studio starts again. The rows themselves are the window's: here they are only kept,
//! bounded, and handed back. One clip, for every client and map: a paste checks every name against the map it goes to.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Result, kept};

const FILE: &str = "clip.json";
/// The most a clip's rows take, written out, and the largest clip file read.
const MOST_ROWS_BYTES: usize = 16 << 20;
const MOST_BYTES: u64 = 20 << 20;
/// The longest saying of where it was copied from, in characters.
const LONGEST: usize = 120;
/// The most rows said to have been left out of the copy, and the longest saying of one.
const MOST_LEFT: usize = 200;
const LONGEST_LEFT: usize = 300;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A copy as it is kept.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    /// When it was copied, in milliseconds since 1970.
    pub at: u64,
    /// The map it was copied on, in words.
    pub from: String,
    /// The rows, as the window made them: `{ "server": [...], "client": [...] }`.
    pub rows: Value,
    /// What the copy left out, in words (a row that could not be read whole).
    #[serde(default)]
    pub left: Vec<String>,
}

/// The kept copy, in the studio's world folder.
pub struct Clips {
    dir: PathBuf,
}

fn rows_of(rows: Value) -> Result<Value> {
    let lists = |key: &str| rows.get(key).is_some_and(Value::is_array);
    if !rows.is_object() || !lists("server") || !lists("client") {
        return Err("A copy is rows of the server's map and of the client's".to_owned());
    }
    let size = serde_json::to_vec(&rows).map_err(|e| e.to_string())?.len();
    if size > MOST_ROWS_BYTES {
        return Err(
            "That is too much to keep copied after the studio closes: copy less at once".to_owned(),
        );
    }
    Ok(rows)
}

impl Clips {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The copy kept; `None` when nothing was copied yet.
    pub fn get(&self) -> Result<Option<Clip>> {
        let _one = Self::lock();
        let kept: Option<Clip> = kept::read(&self.dir.join(FILE), MOST_BYTES)?;
        // A file changed by hand is not handed on as rows.
        Ok(kept.filter(|c| rows_of(c.rows.clone()).is_ok()))
    }

    /// Keeps `rows` as what was copied last, at `at`, and gives back what was written. Refused, and the copy before it
    /// kept, when they are not rows or are too many.
    pub fn set(&self, from: &str, rows: Value, left: Vec<String>, at: u64) -> Result<Clip> {
        let cut = |text: &str, most: usize| text.trim().chars().take(most).collect::<String>();
        let clip = Clip {
            at,
            from: cut(from, LONGEST),
            rows: rows_of(rows)?,
            left: (left.iter().take(MOST_LEFT))
                .map(|l| cut(l, LONGEST_LEFT))
                .collect(),
        };
        let _one = Self::lock();
        kept::write(&self.dir.join(FILE), &Some(&clip))?;
        Ok(clip)
    }
}
