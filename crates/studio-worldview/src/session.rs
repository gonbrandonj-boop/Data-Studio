//! The request loop: each request line answered and applied, and a frame drawn after each change once a map is open,
//! the slots are made and the picture is shown. While both slots are held by the studio the frame is tried again every
//! 16 ms.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::actors::{self, Tables, Template, Who};
use crate::counters::{Pace, micros_since};
use crate::effects::{Effects, TICK};
use crate::pick::{self, Picks, corners, placed};
use crate::protocol::{self, Actor, ActorKind, Look, Op, Request};
use crate::scene::{Client, Model, Pickable, Scene, Terrain, Texture};
use crate::view::{self, V3, ray};
use crate::win::{Frame, Renderer};

/// The `list` a monster or NPC is picked from.
const ACTOR_LIST: u8 = 255;
/// The most reasons an actors event gives.
const MOST_REASONS: usize = 8;
/// A monster without a model stands as a red box, an NPC as a green one.
const MONSTER_MARKER: u32 = 0xFFE0_3030;
const NPC_MARKER: u32 = 0xFF30_C040;
/// The NPC type the game stands on the ground.
const GROUNDED_NPC: u8 = 8;

/// While effects move, a frame is drawn this often.
const MOVING: Duration = Duration::from_millis(33);
/// The most time effects catch up at once, after a pause.
const MOST_BEHIND: f32 = 0.25;

/// While a change waits for a free slot it is tried again this often.
const RETRY: Duration = Duration::from_millis(16);

struct Session {
    renderer: Renderer,
    opened: Option<(PathBuf, u16)>,
    size: Option<(u32, u32)>,
    shown: bool,
    changed: bool,
    applied: u32,
    revision: u64,
    seq: u64,
    eye: V3,
    target: V3,
    look: Look,
    /// The map's placements, in the cells a pick's ray walks.
    picks: Picks<Pickable>,
    /// The open map's client, its tables, its ground and the monster and NPC templates read so far.
    client: Option<Client>,
    tables: Tables,
    templates: HashMap<Who, Template>,
    terrain: Option<Terrain>,
    /// The drawn monsters and NPCs: key and pick sphere, and the list they came in.
    actor_picks: Picks<(u32, Pickable)>,
    actor_list: u32,
    /// Lines written after the answer.
    events: Vec<String>,
    /// The map's effects, the fog's end they fade out by, and the time they have not moved yet.
    effects: Option<Effects>,
    fog_end: f32,
    clock: Instant,
    behind: f32,
    /// The microseconds the last pick took, when the counters line is written, and the line last written (kept, so
    /// writing a frame's line asks for no memory).
    pick_us: Option<u32>,
    pace: Pace,
    line: String,
}

/// Serves requests from `lines` until `bye` or their end, writing to `out`; the exit code.
pub fn serve(warp: bool, lines: Receiver<String>, out: &mut dyn Write) -> i32 {
    let renderer = match Renderer::new(warp) {
        Ok(renderer) => renderer,
        Err(e) => {
            eprintln!("world view: no Direct3D 11 device: {}", e.0);
            return 1;
        }
    };
    let hello = protocol::hello(renderer.luid(), renderer.adapter(), warp);
    let mut s = Session {
        renderer,
        opened: None,
        size: None,
        shown: true,
        changed: false,
        applied: 0,
        revision: 0,
        seq: 0,
        eye: [0.0, 100.0, -100.0],
        target: [0.0, 0.0, 0.0],
        look: Look::default(),
        picks: Picks::default(),
        client: None,
        tables: Tables::new(),
        templates: HashMap::new(),
        terrain: None,
        actor_picks: Picks::default(),
        actor_list: 0,
        events: Vec::new(),
        effects: None,
        fog_end: 0.0,
        clock: Instant::now(),
        behind: 0.0,
        pick_us: None,
        pace: Pace::default(),
        line: String::new(),
    };
    if write(out, &hello).is_err() {
        return 0;
    }
    loop {
        let live = s.shown && s.opened.is_some() && s.size.is_some();
        let far = s.far();
        let moving = live && s.effects.as_ref().is_some_and(|e| e.moving(s.eye, far));
        let wait = match (s.changed, moving) {
            (true, _) => Some(RETRY),
            (false, true) => Some(MOVING),
            (false, false) => None,
        };
        // A counters line that is owed wakes the loop when it is due.
        let wait = match (wait, s.pace.wait(Instant::now())) {
            (Some(wait), Some(owed)) => Some(wait.min(owed)),
            (wait, owed) => wait.or(owed),
        };
        let line = match wait {
            Some(wait) => match lines.recv_timeout(wait) {
                Ok(line) => Some(line),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return 0,
            },
            None => match lines.recv() {
                Ok(line) => Some(line),
                Err(_) => return 0,
            },
        };
        if let Some(line) = line {
            let answer = match protocol::parse(&line) {
                Err(refused) => refused,
                Ok(Request { n, op: Op::Bye }) => {
                    let _ = write(out, &protocol::answer(n, &[]));
                    return 0;
                }
                Ok(request) => s.apply(request),
            };
            if write(out, &answer).is_err() {
                return 0;
            }
            for event in std::mem::take(&mut s.events) {
                if write(out, &event).is_err() {
                    return 0;
                }
            }
        }
        let live = s.shown && s.opened.is_some() && s.size.is_some();
        s.advance(live);
        if live && s.changed {
            let light = view::light(&s.look);
            let pictures = s.pictures();
            let frame = Frame {
                eye: s.eye,
                target: s.target,
                light,
                pictures,
            };
            match s.renderer.draw(&frame) {
                Ok(Some(slot)) => {
                    s.seq += 1;
                    s.changed = false;
                    s.pace.owe();
                    protocol::frame(&mut s.line, slot, s.seq, s.applied, s.revision);
                    if write(out, &s.line).is_err() {
                        return 0;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    eprintln!("world view: a frame was not drawn: {}", e.0);
                    s.changed = false;
                }
            }
        }
        // What the view measured of its last frame, at most twice a second.
        let now = Instant::now();
        if s.pace.due(now) {
            let (mut counters, waiting) = s.renderer.counters();
            (counters.seq, counters.pick_us) = (s.seq, s.pick_us);
            counters.line_into(&mut s.line);
            if write(out, &s.line).is_err() {
                return 0;
            }
            s.pace.written(now, waiting);
        }
    }
}

fn write(out: &mut dyn Write, line: &str) -> std::io::Result<()> {
    out.write_all(line.as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()
}

impl Session {
    fn apply(&mut self, Request { n, op }: Request) -> String {
        let fields = match op {
            Op::Open(open) => match self.open(&open) {
                Ok(fields) => {
                    self.revision = open.revision;
                    fields
                }
                Err(words) => return protocol::refuse(n, &words),
            },
            Op::Size { width, height } => match self.renderer.resize(width, height) {
                Ok(handles) => {
                    self.size = Some((width, height));
                    vec![
                        ("pid", Value::from(std::process::id())),
                        ("handles", json!(handles)),
                    ]
                }
                Err(e) => {
                    self.size = None;
                    return protocol::refuse(n, &e.0);
                }
            },
            Op::Camera { eye, target } => {
                (self.eye, self.target) = (eye, target);
                Vec::new()
            }
            Op::Look(look) => {
                self.look = look;
                Vec::new()
            }
            Op::Show { on } => {
                self.shown = on;
                Vec::new()
            }
            Op::Pick { x, y } => {
                let began = Instant::now();
                let hit = self.pick(x, y);
                self.pick_us = Some(micros_since(began));
                // The counters are of a frame: before the first there is no line to write the pick's time in.
                if self.seq > 0 {
                    self.pace.owe();
                }
                return protocol::answer(n, &[("hit", hit)]);
            }
            Op::Save { path } => {
                return match self.renderer.save(&path) {
                    Ok(()) => protocol::answer(n, &[]),
                    Err(e) => protocol::refuse(n, &e.0),
                };
            }
            Op::Actors { list, actors } => match self.actors(list, &actors) {
                Ok(()) => vec![("list", Value::from(list))],
                Err(words) => return protocol::refuse(n, &words),
            },
            Op::Bye => return protocol::answer(n, &[]),
        };
        // Shown again or not, every applied change asks for a fresh frame (drawn only while shown).
        self.changed = true;
        self.applied = n;
        protocol::answer(n, &fields)
    }

    /// Opens the map `open` names. The answer's fields: `map`, `side` (0 for a dungeon), and `skipped`, the `models`
    /// and `textures` the map names that the client lacks or that do not read: the map is open without them.
    fn open(&mut self, open: &protocol::Open) -> Result<Vec<(&'static str, Value)>, String> {
        let (mut scene, client): (Scene, Client) = crate::scene::load(open)?;
        self.renderer.load(&scene).map_err(|e| e.0)?;
        // What the map names and the picture does not draw, for the answer: a missing file leaves the map open.
        let skipped = json!({"models": scene.skipped_models, "textures": scene.skipped_textures});
        if scene.skipped_models + scene.skipped_textures > 0 {
            eprintln!(
                "world view: map {}: {} models and {} textures skipped (missing or unread)",
                open.map, scene.skipped_models, scene.skipped_textures
            );
        }
        // The same map again (an edited world) keeps its camera; another starts at x, z.
        let place = (open.source.clone(), open.map);
        if self.opened.as_ref() != Some(&place) {
            let ground = scene.ground(open.x, open.z);
            self.target = [open.x, ground, open.z];
            self.eye = [open.x, ground + 120.0, open.z - 160.0];
        }
        if self.opened.as_ref().map(|o| &o.0) != Some(&open.source) {
            (self.tables, self.templates) = (Tables::new(), HashMap::new());
        }
        // A new map draws no monsters or NPCs until the studio sends them.
        self.renderer.load_actors(&[], &[]).map_err(|e| e.0)?;
        self.actor_picks = Picks::default();
        self.opened = Some(place);
        self.picks = Picks::new(std::mem::take(&mut scene.picks), |p| (p.center, p.radius));
        self.terrain = scene.terrain.take();
        self.effects = scene.effects.take();
        self.fog_end = scene.fog[1];
        self.behind = 0.0;
        self.client = Some(client);
        Ok(vec![
            ("map", Value::from(scene.map)),
            ("side", Value::from(scene.side)),
            ("skipped", skipped),
        ])
    }

    /// The nearest placement the pixel's ray meets, of those in the cells under the ray: its sphere as a cull, then its
    /// own triangles. The answer carries its box as placed (`corners`, pick.rs), for the page's outline.
    fn pick(&self, x: u32, y: u32) -> Value {
        let Some((width, height)) = self.size.filter(|&(w, h)| x < w && y < h) else {
            return Value::Null;
        };
        let (origin, direction) = ray(self.eye, self.target, width, height, x, y);
        let placed = self.picks.along(origin, direction).map(|p| (None, p));
        let actors = (self.actor_picks.along(origin, direction)).map(|(key, p)| (Some(*key), p));
        let nearest = pick::nearest(origin, direction, placed.chain(actors), |(_, p)| {
            (p.center, p.radius, &p.instance, &p.shape)
        });
        match nearest {
            Some((_, (None, p))) => json!({
                "list": p.list,
                "kind": p.kind,
                "row": p.row,
                "model": p.model,
                "center": p.center,
                "radius": p.radius,
                "corners": corners(&p.instance, &p.shape),
            }),
            Some((_, (Some(key), p))) => json!({
                "list": p.list,
                "kind": p.kind,
                "row": p.row,
                "key": key,
                "actors": self.actor_list,
                "model": p.model,
                "center": p.center,
                "radius": p.radius,
                "corners": corners(&p.instance, &p.shape),
            }),
            None => Value::Null,
        }
    }

    /// Moves the effects on by the time gone since the last call, while they are shown; a step asks for a frame.
    fn advance(&mut self, live: bool) {
        let gone = self.clock.elapsed().as_secs_f32();
        self.clock = Instant::now();
        let (eye, far) = (self.eye, self.far());
        let Some(effects) = (self.effects.as_mut()).filter(|e| live && e.moving(eye, far)) else {
            return;
        };
        self.behind = (self.behind + gone).min(MOST_BEHIND);
        while self.behind >= TICK {
            effects.step(eye, far);
            self.behind -= TICK;
            self.changed = true;
        }
    }

    /// How far effects are seen: to where the fog hides them.
    fn far(&self) -> f32 {
        let side = self.terrain.as_ref().map_or(0.0, |t| t.side as f32 * 2.0);
        let fog = view::fog(&view::light(&self.look), [0.0, self.fog_end], side);
        // shortcut: effects farther than this are not moved or drawn (tiny on screen); raise it if they are missed.
        fog[1].clamp(300.0, 600.0)
    }

    /// The effects' pictures as the camera sees them.
    fn pictures(&self) -> Vec<crate::effects::Picture> {
        let Some(effects) = &self.effects else {
            return Vec::new();
        };
        let (right, up, forward) = view::axes(self.eye, self.target);
        effects.pictures([right, up, forward], self.eye, self.far())
    }

    /// Draws `actors` in place of those drawn, and queues the event that says what was drawn.
    fn actors(&mut self, list: u32, actors: &[Actor]) -> Result<(), String> {
        let Some(client) = &self.client else {
            return Err("no map is open".into());
        };
        let side = self.terrain.as_ref().map_or(0, |t| t.side) as f32 * 2.0;
        let mut drawn: Vec<(Who, [f32; 12], u32)> = Vec::with_capacity(actors.len());
        let mut why = Vec::new();
        let mut skipped = 0u32;
        for actor in actors {
            let (who, x, z, y, facing) = match actor.kind {
                ActorKind::Monster { id, x, z, facing } => (Who::Monster(id), x, z, None, facing),
                ActorKind::Npc {
                    npc_type,
                    id,
                    x,
                    y,
                    z,
                    heading,
                } => {
                    let y = (npc_type != GROUNDED_NPC).then_some(y);
                    // The server's heading is the file's angle turned the other way, in degrees.
                    (Who::Npc(npc_type, id), x, z, y, -f32::from(heading))
                }
            };
            if side > 0.0 && !(0.0..=side).contains(&x) || side > 0.0 && !(0.0..=side).contains(&z)
            {
                skipped += 1;
                why.push(format!(
                    "{} (key {}): outside the map",
                    who.key(),
                    actor.key
                ));
                continue;
            }
            let ground = self.terrain.as_ref().map_or(0.0, |t| t.height_at(x, z));
            let template = self
                .templates
                .entry(who)
                .or_insert_with(|| actors::template(client, &mut self.tables, who));
            if let Some(reason) = &template.why {
                why.push(format!("{}: {reason}", who.key()));
            }
            drawn.push((
                who,
                actors::standing([x, y.unwrap_or(ground), z], facing),
                actor.key,
            ));
        }
        why.dedup();
        why.truncate(MOST_REASONS);
        self.upload_actors(&drawn)?;
        self.actor_list = list;
        let mut looks: Vec<Value> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (who, _, _) in &drawn {
            if let (Who::Monster(id), true) = (who, seen.insert(*who)) {
                let t = &self.templates[who];
                looks.push(json!({"id": id, "name": t.name, "level": t.level}));
            }
        }
        self.events.push(
            json!({"actors": {
                "list": list,
                "drawn": drawn.len(),
                "skipped": skipped,
                "why": why,
                "looks": looks,
            }})
            .to_string(),
        );
        Ok(())
    }

    /// Uploads the actors `drawn` (template, instance, key), one model per template, and keeps their pick spheres.
    fn upload_actors(&mut self, drawn: &[(Who, [f32; 12], u32)]) -> Result<(), String> {
        let mut models: Vec<Model> = Vec::new();
        let mut textures: Vec<Texture> = Vec::new();
        let mut model_of: HashMap<Who, usize> = HashMap::new();
        let mut picks = Vec::with_capacity(drawn.len());
        for &(who, instance, key) in drawn {
            let at = *model_of.entry(who).or_insert_with(|| {
                let template = &self.templates[&who];
                let model = match &template.model {
                    Some((model, own)) => {
                        let first = textures.len();
                        textures.extend(own.iter().cloned());
                        let mut model = model.clone();
                        for mesh in &mut model.meshes {
                            mesh.texture = mesh.texture.map(|t| t + first);
                        }
                        model
                    }
                    None => actors::marker(match who {
                        Who::Monster(_) => MONSTER_MARKER,
                        Who::Npc(..) => NPC_MARKER,
                    }),
                };
                models.push(model);
                models.len() - 1
            });
            let model = &mut models[at];
            model.instances.push(instance);
            let center = placed(&instance, model.center);
            let template = &self.templates[&who];
            picks.push((
                key,
                Pickable {
                    list: ACTOR_LIST,
                    kind: match who {
                        Who::Monster(_) => "monster",
                        Who::Npc(..) => "npc",
                    }
                    .to_owned(),
                    row: 0,
                    model: if template.name.is_empty() {
                        template.file.clone()
                    } else {
                        template.name.clone()
                    },
                    center,
                    radius: model.radius,
                    instance,
                    shape: model.shape.clone(),
                },
            ));
        }
        self.renderer
            .load_actors(&models, &textures)
            .map_err(|e| e.0)?;
        self.actor_picks = Picks::new(picks, |(_, p)| (p.center, p.radius));
        Ok(())
    }
}
