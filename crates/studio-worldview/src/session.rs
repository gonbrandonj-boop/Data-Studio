//! The request loop: each request line answered and applied, and a frame drawn after each change once a map is open,
//! the slots are made and the picture is shown. While both slots are held by the studio the frame is tried again every
//! 16 ms.

use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use serde_json::{Value, json};

use crate::protocol::{self, Look, Op, Request};
use crate::scene::{Pickable, Scene};
use crate::view::{self, V3, hit_sphere, ray};
use crate::win::{Frame, Renderer};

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
    picks: Vec<Pickable>,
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
        picks: Vec::new(),
    };
    if write(out, &hello).is_err() {
        return 0;
    }
    loop {
        let live = s.shown && s.opened.is_some() && s.size.is_some();
        let line = match live && s.changed {
            true => match lines.recv_timeout(RETRY) {
                Ok(line) => Some(line),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return 0,
            },
            false => match lines.recv() {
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
        }
        let live = s.shown && s.opened.is_some() && s.size.is_some();
        if live && s.changed {
            let frame = Frame {
                eye: s.eye,
                target: s.target,
                light: view::light(&s.look),
            };
            match s.renderer.draw(&frame) {
                Ok(Some(slot)) => {
                    s.seq += 1;
                    s.changed = false;
                    if write(out, &protocol::frame(slot, s.seq, s.applied, s.revision)).is_err() {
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
            Op::Pick { x, y } => return protocol::answer(n, &[("hit", self.pick(x, y))]),
            Op::Save { path } => {
                return match self.renderer.save(&path) {
                    Ok(()) => protocol::answer(n, &[]),
                    Err(e) => protocol::refuse(n, &e.0),
                };
            }
            Op::Actors => return protocol::refuse(n, "not drawn"),
            Op::Bye => return protocol::answer(n, &[]),
        };
        // Shown again or not, every applied change asks for a fresh frame (drawn only while shown).
        self.changed = true;
        self.applied = n;
        protocol::answer(n, &fields)
    }

    fn open(&mut self, open: &protocol::Open) -> Result<Vec<(&'static str, Value)>, String> {
        let scene: Scene = crate::scene::load(open)?;
        self.renderer.load(&scene).map_err(|e| e.0)?;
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
        self.opened = Some(place);
        self.picks = scene.picks;
        Ok(vec![
            ("map", Value::from(scene.map)),
            ("side", Value::from(scene.side)),
        ])
    }

    /// The nearest placement whose bounding sphere the pixel's ray meets.
    fn pick(&self, x: u32, y: u32) -> Value {
        let Some((width, height)) = self.size.filter(|&(w, h)| x < w && y < h) else {
            return Value::Null;
        };
        let (origin, direction) = ray(self.eye, self.target, width, height, x, y);
        let nearest = (self.picks.iter())
            .filter_map(|p| hit_sphere(origin, direction, p.center, p.radius).map(|t| (t, p)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match nearest {
            Some((_, p)) => json!({
                "list": p.list,
                "kind": p.kind,
                "row": p.row,
                "model": p.model,
                "center": p.center,
                "radius": p.radius,
            }),
            None => Value::Null,
        }
    }
}
