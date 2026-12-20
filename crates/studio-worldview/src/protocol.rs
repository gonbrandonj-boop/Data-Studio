//! The view protocol, version 1, as the view reads and writes it: one JSON object per line. Requests are read field by
//! field, so a bad one is refused in plain words that name the field; the lines written keep their fields in the
//! protocol's order.

use std::path::PathBuf;

use serde_json::{Map, Value};

pub const VERSION: u32 = 1;
pub const BUILD: &str = "public";
/// The largest frame side taken.
const MOST_PIXELS: u64 = 8192;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub n: u32,
    pub op: Op,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Open(Open),
    Size {
        width: u32,
        height: u32,
    },
    Camera {
        eye: [f32; 3],
        target: [f32; 3],
    },
    Look(Look),
    Show {
        on: bool,
    },
    Pick {
        x: u32,
        y: u32,
    },
    Save {
        path: PathBuf,
    },
    /// The monsters and NPCs to draw, as list `list`.
    Actors {
        list: u32,
        actors: Vec<Actor>,
    },
    Bye,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    pub source: PathBuf,
    pub map: u16,
    pub x: f32,
    pub z: f32,
    pub revision: u64,
    pub world: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lighting {
    Original,
    Modern,
    Ultra,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub lighting: Lighting,
    /// 0..1439; `None`: the map's own time (drawn as noon).
    pub minute: Option<u16>,
    pub season: Season,
    pub snow: bool,
    /// The players' view distance and fog, from the point the camera looks at; off: the whole map.
    pub as_players: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Season {
    None,
    Before,
    Active,
    After,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            lighting: Lighting::Original,
            minute: None,
            season: Season::None,
            snow: false,
            as_players: false,
        }
    }
}

/// A line that is no request, or a request refused: the answer line to write.
pub type Refusal = String;

/// The most monsters and NPCs the game draws at once.
pub const MOST_ACTORS: usize = 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Actor {
    pub key: u32,
    pub kind: ActorKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActorKind {
    /// At x, y, z (type 8 on the ground); `heading` 0..359 as the server sends it.
    Npc {
        npc_type: u8,
        id: u16,
        x: f32,
        y: f32,
        z: f32,
        heading: u16,
    },
    /// On the ground at x, z; `facing` in degrees, 0 toward +z, 90 toward +x.
    Monster {
        id: u16,
        x: f32,
        z: f32,
        facing: f32,
    },
}

/// `{"build":"public","version":1,"world":true}`.
pub fn about() -> String {
    format!(r#"{{"build":"{BUILD}","version":{VERSION},"world":true}}"#)
}

/// The first line after `--hardware` or `--warp`.
pub fn hello(luid: u64, adapter: &str, warp: bool) -> String {
    format!(
        r#"{{"hello":{{"version":{VERSION},"build":"{BUILD}","luid":"0x{luid:016x}","adapter":{},"warp":{warp},"world":true,"actors":true}}}}"#,
        Value::from(adapter)
    )
}

pub fn frame(line: &mut String, slot: u8, seq: u64, n: u32, revision: u64) {
    use std::fmt::Write;
    line.clear();
    let _ = write!(
        line,
        r#"{{"frame":{{"slot":{slot},"seq":{seq},"n":{n},"revision":{revision}}}}}"#
    );
}

/// `{"n":n,"ok":true,...fields}`, the fields in the order given.
pub fn answer(n: u32, fields: &[(&str, Value)]) -> String {
    let mut line = format!(r#"{{"n":{n},"ok":true"#);
    for (name, value) in fields {
        line.push_str(&format!(",{}:{value}", Value::from(*name)));
    }
    line.push('}');
    line
}

/// `{"n":n,"ok":false,"error":"<words>"}`.
pub fn refuse(n: u32, words: &str) -> String {
    format!(r#"{{"n":{n},"ok":false,"error":{}}}"#, Value::from(words))
}

/// One request line, or the answer refusing it (`n` 0 when the line names none).
pub fn parse(line: &str) -> Result<Request, Refusal> {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let not_one = || refuse(0, "not a request");
    let Ok(Value::Object(body)) = serde_json::from_str::<Value>(line) else {
        return Err(not_one());
    };
    let n = whole(&body, "n", u64::from(u32::MAX)).ok_or_else(not_one)? as u32;
    let Some(op) = body.get("op").and_then(Value::as_str) else {
        return Err(refuse(n, "not a request"));
    };
    let op = match op {
        "open" => read_open(&body).map(Op::Open),
        "size" => read_size(&body),
        "camera" => read_camera(&body),
        "look" => read_look(&body).map(Op::Look),
        "show" => flag(&body, "on")
            .map(|on| Op::Show { on })
            .ok_or("on must be true or false".to_owned()),
        "pick" => read_pick(&body),
        "save" => path(&body, "path")
            .map(|path| Op::Save { path })
            .ok_or("path is missing".to_owned()),
        "actors" => read_actors(&body),
        "bye" => Ok(Op::Bye),
        other => Err(format!("unknown op {other}")),
    };
    op.map(|op| Request { n, op })
        .map_err(|words| refuse(n, &words))
}

fn whole(body: &Map<String, Value>, name: &str, most: u64) -> Option<u64> {
    body.get(name)?.as_u64().filter(|&v| v <= most)
}

/// A finite number that an f32 holds.
fn number(value: &Value) -> Option<f32> {
    let v = value.as_f64()?;
    (v.is_finite() && v.abs() <= f64::from(f32::MAX)).then_some(v as f32)
}

fn flag(body: &Map<String, Value>, name: &str) -> Option<bool> {
    body.get(name)?.as_bool()
}

fn path(body: &Map<String, Value>, name: &str) -> Option<PathBuf> {
    let text = body.get(name)?.as_str()?;
    (!text.is_empty()).then(|| PathBuf::from(text))
}

fn three(body: &Map<String, Value>, name: &str) -> Option<[f32; 3]> {
    match body.get(name)?.as_array()?.as_slice() {
        [x, y, z] => Some([number(x)?, number(y)?, number(z)?]),
        _ => None,
    }
}

fn read_open(body: &Map<String, Value>) -> Result<Open, String> {
    let source = path(body, "source").ok_or("source is missing")?;
    let no_keys = body
        .get("keys")
        .and_then(Value::as_object)
        .is_some_and(|keys| {
            keys.len() == 2
                && keys.get("pack").is_some_and(Value::is_null)
                && keys.get("content").is_some_and(Value::is_null)
        });
    if !no_keys {
        return Err(
            "keys must be {\"pack\":null,\"content\":null}: this view reads original clients only"
                .into(),
        );
    }
    let map = whole(body, "map", u64::from(u16::MAX)).ok_or("map must be 0 to 65535")? as u16;
    let x = body.get("x").and_then(number).ok_or("x must be a number")?;
    let z = body.get("z").and_then(number).ok_or("z must be a number")?;
    let revision = whole(body, "revision", u64::MAX).ok_or("revision must be a whole number")?;
    let world = match body.get("world") {
        None | Some(Value::Null) => None,
        Some(_) => Some(path(body, "world").ok_or("world must be a path or null")?),
    };
    Ok(Open {
        source,
        map,
        x,
        z,
        revision,
        world,
    })
}

fn read_size(body: &Map<String, Value>) -> Result<Op, String> {
    let side = |name| whole(body, name, MOST_PIXELS).filter(|&v| v > 0);
    let width = side("width").ok_or("width must be 1 to 8192")? as u32;
    let height = side("height").ok_or("height must be 1 to 8192")? as u32;
    Ok(Op::Size { width, height })
}

fn read_camera(body: &Map<String, Value>) -> Result<Op, String> {
    let eye = three(body, "eye").ok_or("eye must be three numbers")?;
    let target = three(body, "target").ok_or("target must be three numbers")?;
    Ok(Op::Camera { eye, target })
}

fn word(body: &Map<String, Value>, name: &str, words: &[&str]) -> Option<usize> {
    let text = body.get(name)?.as_str()?;
    words.iter().position(|w| *w == text)
}

fn read_look(body: &Map<String, Value>) -> Result<Look, String> {
    let lighting = match word(body, "lighting", &["original", "modern", "ultra"]) {
        Some(0) => Lighting::Original,
        Some(1) => Lighting::Modern,
        Some(_) => Lighting::Ultra,
        None => return Err("lighting must be original, modern or ultra".into()),
    };
    let minute = match body.get("minute") {
        Some(Value::Null) => None,
        Some(_) => Some(whole(body, "minute", 1439).ok_or("minute must be 0 to 1439")? as u16),
        None => return Err("minute must be 0 to 1439".into()),
    };
    let season = match word(body, "season", &["none", "before", "active", "after"]) {
        Some(0) => Season::None,
        Some(1) => Season::Before,
        Some(2) => Season::Active,
        Some(_) => Season::After,
        None => return Err("season must be none, before, active or after".into()),
    };
    let snow = flag(body, "snow").ok_or("snow must be true or false")?;
    let as_players = flag(body, "as_players").ok_or("as_players must be true or false")?;
    Ok(Look {
        lighting,
        minute,
        season,
        snow,
        as_players,
    })
}

fn read_actors(body: &Map<String, Value>) -> Result<Op, String> {
    let list =
        whole(body, "list", u64::from(u32::MAX)).ok_or("list must be 0 to 4294967295")? as u32;
    let rows = body
        .get("actors")
        .and_then(Value::as_array)
        .ok_or("actors must be a list")?;
    if rows.len() > MOST_ACTORS {
        return Err(format!(
            "actors holds {}; the game draws at most {MOST_ACTORS} at once",
            rows.len()
        ));
    }
    let mut keys = std::collections::HashMap::with_capacity(rows.len());
    let mut actors = Vec::with_capacity(rows.len());
    for (at, row) in rows.iter().enumerate() {
        let actor = read_actor(row).map_err(|what| format!("actor {at}: {what}"))?;
        if let Some(first) = keys.insert(actor.key, at) {
            return Err(format!(
                "actor {at}: key {} is already actor {first}'s",
                actor.key
            ));
        }
        actors.push(actor);
    }
    Ok(Op::Actors { list, actors })
}

/// One actor, its fields read in the protocol's order.
fn read_actor(row: &Value) -> Result<Actor, String> {
    let body = row.as_object().ok_or("must be an object")?;
    let key = whole(body, "key", u64::from(u32::MAX)).ok_or("key must be 0 to 4294967295")? as u32;
    let float = |name: &str| {
        body.get(name)
            .and_then(number)
            .ok_or(format!("{name} must be a number"))
    };
    let kind = match body.get("kind").and_then(Value::as_str) {
        Some("npc") => {
            let npc_type = whole(body, "type", 255).ok_or("type must be 0 to 255")? as u8;
            let id = whole(body, "id", 65535).ok_or("id must be 0 to 65535")? as u16;
            let (x, y, z) = (float("x")?, float("y")?, float("z")?);
            let heading = whole(body, "heading", 359).ok_or("heading must be 0 to 359")? as u16;
            ActorKind::Npc {
                npc_type,
                id,
                x,
                y,
                z,
                heading,
            }
        }
        Some("monster") => {
            let id = whole(body, "id", 65535).ok_or("id must be 0 to 65535")? as u16;
            let (x, z) = (float("x")?, float("z")?);
            let facing = float("facing")?;
            ActorKind::Monster { id, x, z, facing }
        }
        _ => return Err("kind must be npc or monster".into()),
    };
    Ok(Actor { key, kind })
}

fn read_pick(body: &Map<String, Value>) -> Result<Op, String> {
    let most = u64::from(u32::MAX);
    let x = whole(body, "x", most).ok_or("x must be 0 to 4294967295")? as u32;
    let y = whole(body, "y", most).ok_or("y must be 0 to 4294967295")? as u32;
    Ok(Op::Pick { x, y })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn refused(line: &str) -> String {
        parse(line).unwrap_err()
    }

    #[test]
    fn about_and_hello_say_public_world_and_actors() {
        assert_eq!(about(), r#"{"build":"public","version":1,"world":true}"#);
        let line = hello(0x0000_0001_0000_abcd, "Card \"X\"", true);
        assert_eq!(
            line,
            r#"{"hello":{"version":1,"build":"public","luid":"0x000000010000abcd","adapter":"Card \"X\"","warp":true,"world":true,"actors":true}}"#
        );
        assert!(line.contains(r#""actors":true"#));
    }

    #[test]
    fn answers_keep_their_fields_in_order() {
        assert_eq!(
            answer(7, &[("map", 3.into()), ("side", 2048.into())]),
            r#"{"n":7,"ok":true,"map":3,"side":2048}"#
        );
        assert_eq!(refuse(2, "no"), r#"{"n":2,"ok":false,"error":"no"}"#);
        // A frame's line is written in place of what the string held.
        let mut line = String::from("the line before");
        frame(&mut line, 1, 4, 9, 2);
        assert_eq!(line, r#"{"frame":{"slot":1,"seq":4,"n":9,"revision":2}}"#);
    }

    #[test]
    fn every_op_reads() {
        let open = parse(
            r#"{"n":1,"op":"open","source":"C:\\c\\data.sah","keys":{"pack":null,"content":null},"map":3,"x":10,"z":-2.5,"revision":4,"world":"C:\\t\\3.wld"}"#,
        )
        .unwrap();
        assert_eq!(
            open.op,
            Op::Open(Open {
                source: "C:\\c\\data.sah".into(),
                map: 3,
                x: 10.0,
                z: -2.5,
                revision: 4,
                world: Some("C:\\t\\3.wld".into()),
            })
        );
        let ops = [
            (
                r#"{"n":2,"op":"size","width":64,"height":48}"#,
                Op::Size {
                    width: 64,
                    height: 48,
                },
            ),
            (
                r#"{"n":3,"op":"camera","eye":[1,2,3],"target":[4,5,6.5]}"#,
                Op::Camera {
                    eye: [1.0, 2.0, 3.0],
                    target: [4.0, 5.0, 6.5],
                },
            ),
            (r#"{"n":4,"op":"show","on":false}"#, Op::Show { on: false }),
            (
                r#"{"n":5,"op":"pick","x":3,"y":4}"#,
                Op::Pick { x: 3, y: 4 },
            ),
            (
                r#"{"n":6,"op":"save","path":"a.png"}"#,
                Op::Save {
                    path: "a.png".into(),
                },
            ),
            (r#"{"n":7,"op":"bye"}"#, Op::Bye),
            (
                r#"{"n":8,"op":"actors","list":1,"actors":[]}"#,
                Op::Actors {
                    list: 1,
                    actors: Vec::new(),
                },
            ),
            (
                r#"{"n":9,"op":"look","lighting":"ultra","minute":600,"season":"after","snow":true,"as_players":false}"#,
                Op::Look(Look {
                    lighting: Lighting::Ultra,
                    minute: Some(600),
                    season: Season::After,
                    snow: true,
                    as_players: false,
                }),
            ),
        ];
        for (line, op) in ops {
            assert_eq!(parse(&format!("{line}\r")).unwrap().op, op, "{line}");
        }
    }

    #[test]
    fn bad_lines_are_refused_in_words() {
        let actor = r#"{"key":1,"kind":"monster","id":5,"x":1,"z":2,"facing":90}"#;
        assert_eq!(
            refused(&format!(
                r#"{{"n":1,"op":"actors","list":2,"actors":[{actor},{actor}]}}"#
            )),
            refuse(1, "actor 1: key 1 is already actor 0's")
        );
        assert_eq!(
            refused(
                r#"{"n":1,"op":"actors","list":2,"actors":[{"key":1,"kind":"npc","type":1,"id":2,"x":0,"y":null,"z":0,"heading":0}]}"#
            ),
            refuse(1, "actor 0: y must be a number")
        );
        assert_eq!(
            refused(
                r#"{"n":1,"op":"actors","list":2,"actors":[{"key":1,"kind":"npc","type":1,"id":2,"x":0,"y":0,"z":0,"heading":360}]}"#
            ),
            refuse(1, "actor 0: heading must be 0 to 359")
        );
        let many = vec![actor; MOST_ACTORS + 1].join(",");
        assert_eq!(
            refused(&format!(
                r#"{{"n":1,"op":"actors","list":2,"actors":[{many}]}}"#
            )),
            refuse(1, "actors holds 1025; the game draws at most 1024 at once")
        );
        assert_eq!(
            refused("nope"),
            r#"{"n":0,"ok":false,"error":"not a request"}"#
        );
        assert_eq!(
            refused(r#"{"op":"bye"}"#),
            r#"{"n":0,"ok":false,"error":"not a request"}"#
        );
        assert_eq!(
            refused(r#"{"n":3}"#),
            r#"{"n":3,"ok":false,"error":"not a request"}"#
        );
        assert_eq!(
            refused(r#"{"n":3,"op":"fly"}"#),
            r#"{"n":3,"ok":false,"error":"unknown op fly"}"#
        );
        let cases = [
            (
                r#"{"n":1,"op":"size","width":0,"height":4}"#,
                "width must be 1 to 8192",
            ),
            (
                r#"{"n":1,"op":"size","width":4,"height":9000}"#,
                "height must be 1 to 8192",
            ),
            (
                r#"{"n":1,"op":"camera","eye":[1,2],"target":[1,2,3]}"#,
                "eye must be three numbers",
            ),
            (r#"{"n":1,"op":"show","on":1}"#, "on must be true or false"),
            (r#"{"n":1,"op":"save","path":""}"#, "path is missing"),
            (
                r#"{"n":1,"op":"pick","x":-1,"y":0}"#,
                "x must be 0 to 4294967295",
            ),
            (
                r#"{"n":1,"op":"look","lighting":"dim","minute":null,"season":"none","snow":false,"as_players":false}"#,
                "lighting must be original, modern or ultra",
            ),
            (
                r#"{"n":1,"op":"look","lighting":"modern","minute":1440,"season":"none","snow":false,"as_players":false}"#,
                "minute must be 0 to 1439",
            ),
            (
                r#"{"n":1,"op":"open","source":"a.sah","keys":{"pack":"k","content":null},"map":1,"x":0,"z":0,"revision":1}"#,
                "keys must be {\"pack\":null,\"content\":null}: this view reads original clients only",
            ),
            (
                r#"{"n":1,"op":"open","source":"a.sah","keys":{"pack":null},"map":1,"x":0,"z":0,"revision":1}"#,
                "keys must be {\"pack\":null,\"content\":null}: this view reads original clients only",
            ),
            (
                r#"{"n":1,"op":"open","source":"a.sah","keys":{"pack":null,"content":null},"map":70000,"x":0,"z":0,"revision":1}"#,
                "map must be 0 to 65535",
            ),
            (
                r#"{"n":1,"op":"open","source":"","keys":{"pack":null,"content":null},"map":1,"x":0,"z":0,"revision":1}"#,
                "source is missing",
            ),
        ];
        for (line, words) in cases {
            assert_eq!(refused(line), refuse(1, words), "{line}");
        }
    }
}
