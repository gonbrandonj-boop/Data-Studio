//! The view protocol, version 1: one JSON object per line. The
//! studio writes [`Request`]s to the tool's stdin; the tool writes [`Answer`]s and [`Event`]s to its stdout. The lines
//! keep the tool's own wording: `keys` always has both members, `minute` is always
//! there, whole numbers are JSON integers, and an empty path is never sent.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::ser::SerializeTuple;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

use super::data_root::StandIn;
use crate::error::{CommandError, CommandResult};

/// `{"n":<u32>,"op":"<op>",...}`: the op's fields follow `n` and `op`, in the protocol's order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub n: u32,
    #[serde(flatten)]
    pub op: Op,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Op {
    Open(OpenArgs),
    Size {
        width: u32,
        height: u32,
    },
    /// Game coordinates, y up.
    Camera {
        #[serde(serialize_with = "whole3")]
        eye: [f32; 3],
        #[serde(serialize_with = "whole3")]
        target: [f32; 3],
    },
    Look(Look),
    /// `false`: the tool draws nothing until `true`.
    Show {
        on: bool,
    },
    /// Pixels in the current size.
    Pick {
        x: u32,
        y: u32,
    },
    /// A `.png` path the studio chose.
    Save {
        path: PathBuf,
    },
    /// The monsters and NPCs to draw, at most [`MOST_ACTORS`], as list `list` (the page's own number, rising); sent
    /// only to a tool whose hello says `actors` ([`Hello::actors`]).
    Actors {
        list: u32,
        actors: Vec<Actor>,
    },
    Bye,
}

/// What the page says of a camera or start point that is not a finite f32.
pub const OUT_OF_RANGE: &str =
    "The camera is out of the range the game takes: press From above, then Start again.";

impl Op {
    /// Words for a request that is never sent: an empty path, in the tool's words for it, or a camera or start
    /// point that is not a finite f32 (a page number past f32::MAX is infinite here), which JSON would carry as `null`.
    pub fn unsendable(&self) -> Option<&'static str> {
        let finite = |values: &[f32]| values.iter().all(|v| v.is_finite());
        match self {
            Op::Open(open) if open.source.as_os_str().is_empty() => Some("source is missing"),
            Op::Open(open) if !finite(&[open.x, open.z]) => Some(OUT_OF_RANGE),
            Op::Open(open)
                if open
                    .world
                    .as_ref()
                    .is_some_and(|w| w.as_os_str().is_empty()) =>
            {
                Some("world must be a path or null")
            }
            Op::Camera { eye, target } if !finite(eye) || !finite(target) => Some(OUT_OF_RANGE),
            Op::Save { path } if path.as_os_str().is_empty() => Some("path is missing"),
            _ => None,
        }
    }

    /// Words for any request that is never sent: [`Op::unsendable`]'s, or a bad `actors` list's
    /// ([`bad_actors`]).
    pub fn refusal(&self) -> Option<String> {
        match self {
            Op::Actors { actors, .. } => bad_actors(actors),
            _ => self.unsendable().map(str::to_owned),
        }
    }
}

/// The most monsters and NPCs the game draws at once (`NearbyEntityLimit`); the tool refuses
/// more.
pub const MOST_ACTORS: usize = 1024;

/// One monster or NPC of an `actors` list. `key` is the page's number for the actor's identity, given once in a start
/// and never reused; the tool sees no row. Numbers are f32, never f64, so the line stays short.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Actor {
    pub key: u32,
    #[serde(flatten)]
    pub kind: ActorKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ActorKind {
    /// At its first point, at the file's height; a guard is type 8, which the game grounds. `heading` 0..359, the
    /// server's sent angle.
    Npc {
        #[serde(rename = "type")]
        npc_type: u8,
        id: u16,
        #[serde(serialize_with = "whole")]
        x: f32,
        #[serde(serialize_with = "whole")]
        y: f32,
        #[serde(serialize_with = "whole")]
        z: f32,
        heading: u16,
    },
    /// Standing on the ground at `x`, `z`; `id` its template; `facing` in degrees, 0 toward +z, 90 toward +x.
    Monster {
        id: u16,
        #[serde(serialize_with = "whole")]
        x: f32,
        #[serde(serialize_with = "whole")]
        z: f32,
        #[serde(serialize_with = "whole")]
        facing: f32,
    },
}

/// Why an `actors` list is never sent, in the tool's own words for its first bad actor (`ReadActors`:
/// fields in order, then the key).
pub fn bad_actors(actors: &[Actor]) -> Option<String> {
    if actors.len() > MOST_ACTORS {
        return Some(format!(
            "actors holds {}; the game draws at most {MOST_ACTORS} at once",
            actors.len()
        ));
    }
    let mut keys = std::collections::HashMap::with_capacity(actors.len());
    for (at, actor) in actors.iter().enumerate() {
        let words = |what: String| Some(format!("actor {at}: {what}"));
        let (numbers, heading, facing) = match &actor.kind {
            ActorKind::Npc {
                x, y, z, heading, ..
            } => (vec![("x", *x), ("y", *y), ("z", *z)], Some(*heading), None),
            ActorKind::Monster { x, z, facing, .. } => {
                (vec![("x", *x), ("z", *z)], None, Some(*facing))
            }
        };
        if let Some((name, _)) = numbers.iter().find(|(_, n)| !n.is_finite()) {
            return words(format!("{name} must be a number"));
        }
        if heading.is_some_and(|h| h > 359) {
            return words("heading must be 0 to 359".to_owned());
        }
        if facing.is_some_and(|f| !f.is_finite()) {
            return words("facing must be a number".to_owned());
        }
        if let Some(first) = keys.insert(actor.key, at) {
            keys.insert(actor.key, first);
            return words(format!("key {} is already actor {first}'s", actor.key));
        }
    }
    None
}

/// `open`: the map in `source` (a `data.sah`, `data.saf`, or a folder).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenArgs {
    pub source: PathBuf,
    pub keys: Keys,
    pub map: u16,
    #[serde(serialize_with = "whole")]
    pub x: f32,
    #[serde(serialize_with = "whole")]
    pub z: f32,
    pub revision: u64,
    /// The edited `world\<map>.wld` in the temporary folder, drawn in place of the client's own; sent only
    /// to a tool whose hello says `world` ([`Hello::world`]), after `revision`, and never as `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<PathBuf>,
    /// The stand-in pair `source` names for an old client under `data\` ([`super::data_root`]); never sent.
    #[serde(skip)]
    pub stand_in: Option<Arc<StandIn>>,
}

impl OpenArgs {
    /// The source the tool holds while it shows the map: the client a stand-in pair stands for, else `source`.
    pub fn shown(&self) -> &Path {
        self.stand_in
            .as_ref()
            .map_or(&self.source, |pair| pair.client())
    }
}

/// The protocol's `keys`, which an original client never has: both members are always sent, as `null`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Keys {
    pub pack: Option<()>,
    pub content: Option<()>,
}

/// The picture's settings (`look`); also the page's argument of `game_view_look`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub lighting: Lighting,
    /// 0..1439, or `None` (sent as `null`) for the map's own time.
    pub minute: Option<u16>,
    pub season: Season,
    pub snow: bool,
    pub as_players: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lighting {
    Original,
    Modern,
    Ultra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Season {
    None,
    Before,
    Active,
    After,
}

/// `{"n":<u32>,"ok":true,...}` or `{"n":<u32>,"ok":false,"error":"<plain words>"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub n: u32,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The op's answer fields (`map`, `side`; `pid`, `handles`; `hit`).
    #[serde(flatten)]
    pub fields: Map<String, Value>,
}

impl Answer {
    /// The answer field `name`; a missing one reads as `null`.
    pub fn field<T: serde::de::DeserializeOwned>(&self, name: &str) -> CommandResult<T> {
        let value = self.fields.get(name).cloned().unwrap_or(Value::Null);
        serde_json::from_value(value).map_err(|e| {
            CommandError::new(
                "invalid_data",
                format!("the view tool's answer has no right {name}: {e}"),
            )
        })
    }
}

/// What the tool says unasked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Event {
    Hello(Hello),
    Frame(Frame),
    /// An `actors` list is installed.
    Actors(ActorsDone),
    /// What the tool measured of its last frame.
    Counters(Counters),
}

/// `{"counters":{...}}`: what the tool measured of the frame `seq`, written after a frame at most twice a second. A
/// value the tool did not measure is not in the line, and stays out of what the page hears: never 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counters {
    pub seq: u64,
    /// Microseconds the tool's process spent drawing the frame.
    pub frame_us: u32,
    /// Microseconds the graphics card spent on a frame, by its own clock; absent until one is read, and when the card
    /// has no such clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_us: Option<u32>,
    pub draw_calls: u32,
    /// Placements drawn in the frame, and those the map and its monsters and NPCs have.
    pub instances_drawn: u32,
    pub instances: u32,
    pub triangles_drawn: u64,
    /// Textures on the graphics card and their bytes; the bytes of its vertex, index and placement buffers.
    pub textures: u32,
    pub texture_bytes: u64,
    pub mesh_bytes: u64,
    /// Microseconds the last pick took; absent before the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick_us: Option<u32>,
}

/// `{"actors":{...}}`: list `list` is installed: `drawn` actors, `skipped` others, the first skip reasons in words, and
/// each monster template drawn as the tool read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActorsDone {
    pub list: u32,
    pub drawn: u32,
    pub skipped: u32,
    #[serde(default)]
    pub why: Vec<String>,
    #[serde(default)]
    pub looks: Vec<Looks>,
}

/// A monster template as the tool read it from the client it opened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Looks {
    pub id: u16,
    pub name: String,
    pub level: u32,
}

/// The tool's first line after `--hardware|--warp`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub version: u32,
    /// The tool's build name (`public` for the one that ships).
    pub build: String,
    /// `0x<16 hex>`: the adapter its device was made on, `HighPart` above `LowPart`.
    pub luid: String,
    pub adapter: String,
    pub warp: bool,
    /// The tool draws an `open`'s `world`. An older tool says nothing: `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub world: bool,
    /// The tool draws `actors` lists. An older tool says nothing: `false`, and is sent none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub actors: bool,
}

impl Hello {
    pub fn luid(&self) -> Option<u64> {
        u64::from_str_radix(self.luid.strip_prefix("0x")?, 16).ok()
    }
}

/// A drawn slot: `n` is the last request applied, `revision` the world revision it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    pub slot: u8,
    pub seq: u64,
    pub n: u32,
    pub revision: u64,
}

/// `--about`: `{"build":"public","version":1}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct About {
    pub build: String,
}

/// A client placement under the mouse (`pick`); or a monster or NPC: `list` 255, `row` 0, with its `key` and the
/// number of the `actors` list it was drawn from, which the page resolves to a row itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    pub list: u8,
    pub kind: String,
    pub row: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actors: Option<u32>,
    pub model: String,
    pub center: [f32; 3],
    pub radius: f32,
    /// Its model's box as placed (bit 0 of the index: high x, bit 1: high y, bit 2: high z), for the outline; an older
    /// tool sends none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corners: Option<[[f32; 3]; 8]>,
}

/// A `pick`'s answer: the hit, and the tool's words when no monster or NPC can be picked there (looking
/// straight down). An older tool sends no `note`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Picked {
    pub hit: Option<Hit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Answer {
    /// The `pick` answer's hit and note.
    pub fn picked(&self) -> CommandResult<Picked> {
        Ok(Picked {
            hit: self.field("hit")?,
            note: self.field("note")?,
        })
    }
}

/// A whole value is written as an integer (`[1,2,-3]`, as the protocol's test vectors and the tool print it).
fn whole<S: Serializer>(value: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    // Every f32 under 1e15 that has no fraction is an i64 exactly.
    if value.fract() == 0.0 && value.abs() < 1e15 {
        serializer.serialize_i64(*value as i64)
    } else {
        serializer.serialize_f32(*value)
    }
}

fn whole3<S: Serializer>(values: &[f32; 3], serializer: S) -> Result<S::Ok, S::Error> {
    struct Whole(f32);
    impl Serialize for Whole {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            whole(&self.0, serializer)
        }
    }
    let mut tuple = serializer.serialize_tuple(3)?;
    for value in values {
        tuple.serialize_element(&Whole(*value))?;
    }
    tuple.end()
}
