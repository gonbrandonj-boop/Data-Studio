//! The map's effects (its `.wld` effect rows, portals among them) as the game moves them: each row plays one sequence
//! of the map's `.EFT`, placed by the row, and starts again once it is over. Emitters move as the studio's effect page
//! moves them (`src/features/effectMath.ts`), and every particle is a picture facing the camera.
//! An emitter with a `.3DE` mesh draws the mesh on each particle, or moves its birth place along the mesh's last
//! corner (the portal swirls are meshes).
//!
//! shortcut: a mesh's depth write (EF3) and the ground projection are not drawn; add them when an effect needs them.

use crate::view::V3;

/// The picture moves in steps of this many seconds.
pub const TICK: f32 = 1.0 / 60.0;
/// Pictures at once, of all effects together.
pub const MOST_PICTURES: usize = 15_000;
/// The most picture corners one frame uploads; the corner buffer is this long.
pub const MOST_CORNERS: usize = 150_000;
/// A row's emitters, at most.
const MOST_PARTS: usize = 1000;
/// Births of one emitter in one step, at most (the game's limit).
const MOST_BIRTHS: usize = 200;
/// A finished play waits this long before it starts again. The studio's own, so a row stays seen: the game deletes a
/// placed system once its emitters have all ended and never plays it again (Episode 6 `Game.exe` 0x45dd29 to
/// 0x45ddfa); only an emitter that goes on (`continue_emission`) is endless there.
const AGAIN: f32 = 0.5;
/// The size of a picture whose emitter has no size keys. The game's own: Episode 6's `Game.exe` stores the float at
/// 0x748344 (0.3) into a new particle when the emitter's size-key count is zero (0x5906a5 to 0x5906ad), and draws a
/// quad half of the size to each side (0x58d9b2). The other episodes' games were not read.
const NO_KEYS_SIZE: f32 = 0.3;

/// What an emitter is, as the file holds it (`EftRecord`), and what draws it.
#[derive(Clone)]
pub struct Record {
    pub eft: studio_formats::effect::eft::EftRecord,
    /// The scene's texture for each flipbook picture (`None`: white).
    pub frames: Vec<Option<usize>>,
    /// The blend's two D3D11 factors (1 to 11), or `None` when the game draws nothing.
    pub blend: Option<[u8; 2]>,
    /// Its `.3DE`, when it names one that reads.
    pub mesh: Option<Mesh>,
}

/// A `.3DE` as the effect draws it: its keyed frames (x, y, z and u, v per corner) and its triangles.
#[derive(Clone)]
pub struct Mesh {
    pub frames: Vec<(f32, Vec<f32>, Vec<f32>)>,
    pub indices: Vec<u16>,
}

/// The game's keys a second of a `.3DE`.
const KEYS: f32 = 30.0;

impl Mesh {
    fn last(&self) -> f32 {
        self.frames.iter().map(|f| f.0).fold(0.0, f32::max)
    }

    /// Its corners at `clock`, `scale` times as large, and their uvs (`EvaluateThreeDe`).
    fn at(&self, clock: f32, scale: f32) -> (Vec<f32>, Vec<f32>) {
        let frames = &self.frames;
        let Some(first) = frames.first() else {
            return (Vec::new(), Vec::new());
        };
        let mut at = 0;
        while at + 1 < frames.len() && frames[at].0 <= clock - 2.0 {
            at += 1;
        }
        if frames[at].0 > clock && at > 0 {
            at -= 1;
        }
        let from = frames.get(at).unwrap_or(first);
        let still = frames.len() == 1 || frames.last().is_some_and(|f| f.0 <= clock);
        let to = if still {
            from
        } else {
            frames.get(at + 1).unwrap_or(from)
        };
        let t = if still {
            0.0
        } else {
            (clock - from.0) / (to.0 - from.0)
        };
        let between = |a: &[f32], b: &[f32], by: f32| -> Vec<f32> {
            a.iter()
                .zip(b)
                .map(|(v, w)| (v + (w - v) * t) * by)
                .collect()
        };
        (between(&from.1, &to.1, scale), between(&from.2, &to.2, 1.0))
    }
}

fn mesh_clock(clock: f32, seconds: f32, last: f32, looping: bool) -> f32 {
    let next = clock + seconds * KEYS;
    match (next > last, looping) {
        (true, true) => 0.0,
        (true, false) => last,
        (false, _) => next,
    }
}

/// An emitter of a sequence: which record, and when it starts.
#[derive(Clone, Copy)]
pub struct PartOf {
    pub record: usize,
    pub delay: f32,
}

/// One effect row: where it stands and what it plays.
pub struct Row {
    /// Right, up, forward and position, as a placement's instance.
    pub basis: [f32; 12],
    pub parts: Vec<PartOf>,
    play: Vec<Emitter>,
    rest: f32,
    seed: u32,
}

/// The map's effects.
pub struct Effects {
    pub records: Vec<Record>,
    pub rows: Vec<Row>,
    /// The map's water, when its `.wtr` reads.
    pub water: Option<Water>,
    /// Seconds played.
    pub clock: f32,
}

/// A `.wtr` as the Episode 6 game draws it (`Game.exe` sha256 59837bdf...3d3f): one quad at height 0, a constant
/// (0x5d9d34), from -2048 (0x5d6fcc) to three times the map's size (0x451880) on x and z, its uv 0 at the near corner
/// and `3 * size / tile` at the far one (0x5d706f), its frames shown in turn every `interval / 2` ms (0x5d71e7,
/// 0x456bd8), its colour each corner's diffuse (0x5d70e2).
pub struct Water {
    pub frames: Vec<Option<usize>>,
    /// ARGB.
    pub colour: u32,
    pub interval: i32,
    pub tile: f32,
    /// The far corner on x and z: three times the map's size.
    pub to: f32,
}

const WATER_FROM: f32 = -2048.0;
/// The far corner is this many times the map's size.
pub const WATER_SIZES: f32 = 3.0;

impl Water {
    fn picture(&self, clock: f32) -> Picture {
        let step = (self.interval.max(1) as f32 / 2.0) / 1000.0;
        let frame = (clock / step) as usize % self.frames.len().max(1);
        let uv = self.to / self.tile;
        let (a, b) = (WATER_FROM, self.to);
        let corner = |x: f32, z: f32, u: f32, v: f32| ([x, 0.0, z], [u, v]);
        let [blue, green, red, alpha] = self.colour.to_le_bytes();
        Picture {
            corners: vec![
                corner(a, b, 0.0, 0.0),
                corner(b, b, uv, 0.0),
                corner(a, a, 0.0, uv),
                corner(a, a, 0.0, uv),
                corner(b, b, uv, 0.0),
                corner(b, a, uv, uv),
            ],
            rgba: [red, green, blue, alpha],
            texture: self.frames.get(frame).copied().flatten(),
            // SRCALPHA, INVSRCALPHA.
            blend: [5, 6],
            mirror: false,
        }
    }
}

#[derive(Clone)]
struct Particle {
    age: f32,
    lifetime: f32,
    position: V3,
    velocity: V3,
    size: f32,
    size_slope: f32,
    size_target: f32,
    size_cursor: usize,
    velocity_growth: f32,
    velocity_slope: f32,
    velocity_cursor: usize,
    rgba: [f32; 4],
    colour_slope: [f32; 4],
    colour_cursor: usize,
    spin: f32,
    spin_speed: f32,
    initial_angle: f32,
    mesh_clock: f32,
}

/// One emitter (`EftEmitter`).
struct Emitter {
    record: usize,
    particles: Vec<Particle>,
    frame: usize,
    active: bool,
    delay: f32,
    remaining: f32,
    fraction: f32,
    frame_time: f32,
    goes_on: bool,
    random: u32,
    /// The clock of a mesh it moves along.
    clock: f32,
}

/// One picture: its triangles' corners (x, y, z and u, v, three a triangle), its texture and blend, and its colour
/// bytes.
pub struct Picture {
    pub corners: Vec<(V3, [f32; 2])>,
    pub rgba: [u8; 4],
    pub texture: Option<usize>,
    pub blend: [u8; 2],
    /// Its uvs past 0..1 mirror (an emitter's alternate uv) rather than repeat.
    pub mirror: bool,
}

impl Row {
    pub fn new(basis: [f32; 12], parts: Vec<PartOf>, seed: u32) -> Self {
        let mut parts = parts;
        parts.truncate(MOST_PARTS);
        Self {
            basis,
            parts,
            play: Vec::new(),
            rest: 0.0,
            seed,
        }
    }
}

impl Row {
    fn near(&self, eye: V3, far: f32) -> bool {
        let b = &self.basis;
        let away = [b[9] - eye[0], b[10] - eye[1], b[11] - eye[2]];
        away.iter().map(|v| v * v).sum::<f32>() <= far * far
    }
}

impl Effects {
    /// Whether anything moves in sight: some row stands within `far` of `eye`.
    pub fn moving(&self, eye: V3, far: f32) -> bool {
        self.water.as_ref().is_some_and(|w| w.frames.len() > 1)
            || self.rows.iter().any(|r| r.near(eye, far))
    }

    /// One step of every row within `far` of `eye` (the others wait); a finished row starts again after a pause.
    pub fn step(&mut self, eye: V3, far: f32) {
        self.clock += TICK;
        let mut shown: usize = (self.rows.iter())
            .flat_map(|r| &r.play)
            .map(|e| e.particles.len())
            .sum();
        for row in self.rows.iter_mut().filter(|r| r.near(eye, far)) {
            if row.play.is_empty() {
                row.rest -= TICK;
                if row.rest > 0.0 {
                    continue;
                }
                row.seed = row.seed.wrapping_add(1);
                row.play = (row.parts.iter().enumerate())
                    .filter_map(|(k, part)| {
                        let record = self.records.get(part.record)?;
                        Some(Emitter::new(
                            part,
                            record,
                            row.seed.wrapping_mul(1000) + k as u32 + 1,
                        ))
                    })
                    .collect();
            }
            for emitter in &mut row.play {
                let before = emitter.particles.len();
                if let Some(record) = self.records.get(emitter.record) {
                    emitter.update(record, TICK, MOST_PICTURES.saturating_sub(shown) + before);
                }
                shown = shown + emitter.particles.len() - before;
            }
            row.play.retain(|e| e.active);
            if row.play.is_empty() {
                row.rest = AGAIN;
            }
        }
    }

    /// Every picture now, seen by a camera with axes `camera` (right, up, forward) from `eye`, out to `far`.
    pub fn pictures(&self, camera: [V3; 3], eye: V3, far: f32) -> Vec<Picture> {
        let mut out: Vec<Picture> = self.water.iter().map(|w| w.picture(self.clock)).collect();
        // Corners are what the upload is sized by, so the budget counts corners, not pictures.
        let mut corners = out.iter().map(|p| p.corners.len()).sum::<usize>();
        for row in &self.rows {
            let b = &row.basis;
            let place = |p: V3| -> V3 {
                [
                    b[9] + b[0] * p[0] + b[3] * p[1] + b[6] * p[2],
                    b[10] + b[1] * p[0] + b[4] * p[1] + b[7] * p[2],
                    b[11] + b[2] * p[0] + b[5] * p[1] + b[8] * p[2],
                ]
            };
            if !row.near(eye, far) {
                continue;
            }
            for emitter in &row.play {
                let Some(record) = self.records.get(emitter.record) else {
                    continue;
                };
                let Some(blend) = record.blend else {
                    continue;
                };
                emitter.pictures(record, camera, &place, blend, &mut out, &mut corners);
            }
        }
        out
    }
}

/// The C runtime's `rand()`: 0 to 32767.
fn crt(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
    (*state >> 16) & 0x7fff
}

impl Emitter {
    fn new(part: &PartOf, record: &Record, seed: u32) -> Self {
        Self {
            record: part.record,
            particles: Vec::new(),
            frame: 0,
            active: true,
            delay: part.delay,
            remaining: record.eft.emission_duration,
            fraction: 0.0,
            frame_time: 0.0,
            goes_on: record.eft.continue_emission != 0,
            random: seed,
            clock: 0.0,
        }
    }

    /// `a` up to `a + |b - a|`; two alike take no chance.
    fn sample(&mut self, a: f32, b: f32) -> f32 {
        if a == b {
            a
        } else {
            a + (b - a).abs() * (crt(&mut self.random) as f32 / 32767.0)
        }
    }

    fn whole(&mut self, a: i32, b: i32) -> i32 {
        if a == b {
            a
        } else {
            let span = (i64::from(b) - i64::from(a)).unsigned_abs() + 1;
            a.saturating_add((u64::from(crt(&mut self.random)) % span) as i32)
        }
    }

    fn update(&mut self, record: &Record, seconds: f32, room: usize) {
        if !self.active {
            return;
        }
        if self.delay > 0.0 {
            self.delay -= seconds;
            return;
        }
        // A mesh it moves along carries its birth place on its last corner.
        let r = &record.eft;
        let mut from = [0.0; 3];
        let path = record.mesh.as_ref().filter(|_| r.mesh_animation != 0);
        if let Some(mesh) = path {
            self.clock = mesh_clock(self.clock, seconds, mesh.last(), r.animation_loop != 0);
            let (corners, _) = mesh.at(self.clock, 1.0);
            if let [.., x, y, z] = corners[..] {
                from = [x, y, z];
            }
        }
        self.active = self.simulate(record, seconds, room, from);
        if !self.active {
            return;
        }
        let r = &record.eft;
        self.frame_time += seconds;
        if self.frame_time > r.frame_interval {
            self.frame_time = 0.0;
            if self.frame + 1 < r.texture_ids.len() {
                self.frame += 1;
            } else if r.animation_loop != 0 {
                self.frame = 0;
            }
        }
    }

    fn simulate(&mut self, record: &Record, seconds: f32, room: usize, from: V3) -> bool {
        let r = &record.eft;
        let mut particles = std::mem::take(&mut self.particles);
        particles.retain_mut(|p| {
            if p.lifetime > 0.0 {
                p.age += seconds;
                if p.age > p.lifetime {
                    return false;
                }
            }
            self.moved(r, p, seconds);
            if let Some(mesh) = record.mesh.as_ref().filter(|_| r.mesh_animation == 0) {
                p.mesh_clock =
                    mesh_clock(p.mesh_clock, seconds, mesh.last(), r.animation_loop != 0);
            }
            true
        });
        self.particles = particles;
        if !self.goes_on && self.remaining <= 0.0 {
            return !self.particles.is_empty();
        }
        self.remaining -= seconds;
        let births = if r.minimum_rate == 1.0 && r.maximum_rate == 1.0 {
            usize::from(self.remaining <= 0.0)
        } else {
            let expected = self.sample(r.minimum_rate, r.maximum_rate) * seconds;
            let mut births = expected.trunc();
            self.fraction += expected - births;
            if self.fraction > 1.0 {
                let carry = self.fraction.trunc();
                births += carry;
                self.fraction -= carry;
            }
            match !self.goes_on && self.remaining <= 0.0 {
                true => 0,
                false => (births.max(0.0) as usize).min(MOST_BIRTHS),
            }
        };
        let fit = births.min(room.saturating_sub(self.particles.len()));
        for _ in 0..fit {
            let mut born = self.born(r);
            (0..3).for_each(|a| born.position[a] += from[a]);
            self.particles.push(born);
        }
        true
    }

    fn born(&mut self, r: &studio_formats::effect::eft::EftRecord) -> Particle {
        let lifetime = self.sample(r.minimum_lifetime, r.maximum_lifetime);
        let mut velocity = [0.0; 3];
        let mut position = [0.0; 3];
        for a in 0..3 {
            velocity[a] = self.sample(r.minimum_velocity[a], r.maximum_velocity[a]);
        }
        for a in 0..3 {
            position[a] =
                r.position[a] + self.sample(-r.spawn_half_extents[a], r.spawn_half_extents[a]);
        }
        let size = match r.size_keys.first() {
            Some(first) => self.sample(first.minimum, first.maximum),
            None => NO_KEYS_SIZE,
        };
        let spin_speed = match r.random_spin != 0 {
            true => self.sample(0.0, r.spin_speed),
            false => r.spin_speed,
        };
        let (mut lower, mut upper) = (r.minimum_angle_degrees, r.maximum_angle_degrees);
        if lower > upper {
            if self.whole(0, 1) != 0 {
                upper = 360;
            } else {
                lower = 0;
            }
        }
        let initial_angle = (self.whole(lower, upper) as f32).to_radians();
        // Without colours it starts black and unseen, and brightens over its life.
        let slope = if r.color_keys.is_empty() {
            1.0 / lifetime
        } else {
            0.0
        };
        Particle {
            age: 0.0,
            lifetime,
            position,
            velocity,
            size,
            size_slope: 0.0,
            size_target: 0.0,
            size_cursor: 0,
            velocity_growth: 0.0,
            velocity_slope: 0.0,
            velocity_cursor: 0,
            rgba: [0.0; 4],
            colour_slope: [slope; 4],
            colour_cursor: 0,
            spin: 0.0,
            spin_speed,
            initial_angle,
            mesh_clock: 0.0,
        }
    }

    fn moved(
        &mut self,
        r: &studio_formats::effect::eft::EftRecord,
        p: &mut Particle,
        seconds: f32,
    ) {
        for a in 0..3 {
            if r.randomize_velocity[a] != 0 {
                p.velocity[a] = self.sample(r.minimum_velocity[a], r.maximum_velocity[a]);
            }
        }
        match r.motion_mode {
            0 => (0..3).for_each(|a| p.position[a] += p.velocity[a] * seconds),
            1..=3 => {
                let (one, two) = [(0, 2), (1, 0), (2, 1)][(r.motion_mode - 1) as usize];
                let (cos, sin) = (
                    (r.angular_speed * seconds).cos(),
                    (r.angular_speed * seconds).sin(),
                );
                let (x, y) = (p.velocity[one], p.velocity[two]);
                p.velocity[one] = cos * x - sin * y;
                p.velocity[two] = cos * y + sin * x;
                for a in 0..3 {
                    p.velocity[a] +=
                        self.sample(r.minimum_velocity[a], r.maximum_velocity[a]) * seconds;
                }
            }
            _ => {}
        }
        if let Some(size) = r.size_keys.get(p.size_cursor)
            && p.age >= size.time
        {
            p.size_cursor += 1;
            match r.size_keys.get(p.size_cursor) {
                Some(next) => {
                    p.size_target = self.sample(next.minimum, next.maximum);
                    p.size_slope = (p.size_target - p.size) / (next.time - size.time);
                }
                None => {
                    p.size = self.sample(size.minimum, size.maximum);
                    p.size_target = p.size;
                    p.size_slope = 0.0;
                }
            }
        }
        p.size += p.size_slope * seconds;
        if (p.size_slope > 0.0 && p.size > p.size_target)
            || (p.size_slope < 0.0 && p.size < p.size_target)
        {
            p.size = p.size_target;
        }
        if let Some(speed) = r.velocity_keys.get(p.velocity_cursor)
            && p.age >= speed.time
        {
            p.velocity_cursor += 1;
            if let Some(next) = r.velocity_keys.get(p.velocity_cursor) {
                p.velocity_growth = speed.value;
                p.velocity_slope = (next.value - speed.value) / (next.time - speed.time);
            }
        }
        p.velocity_growth += p.velocity_slope * seconds;
        for a in 0..3 {
            p.velocity[a] += p.velocity[a] * seconds * p.velocity_growth;
        }
        if r.attraction_enabled != 0 {
            let toward: V3 = std::array::from_fn(|a| r.attraction_target[a] - p.position[a]);
            let length = toward.iter().map(|v| v * v).sum::<f32>().sqrt();
            if length > 0.0 {
                for a in 0..3 {
                    p.velocity[a] += toward[a] / length * r.attraction_strength * seconds;
                }
            }
        }
        if r.acceleration_enabled != 0 {
            for a in 0..3 {
                p.velocity[a] += r.acceleration[a] * seconds;
            }
        }
        // One key a step; past the last one the colour goes on as it was going.
        if let Some(colour) = r.color_keys.get(p.colour_cursor)
            && p.age >= colour.time
        {
            p.colour_cursor += 1;
            if let Some(next) = r.color_keys.get(p.colour_cursor) {
                p.rgba = colour.rgba;
                p.colour_slope = std::array::from_fn(|i| {
                    (next.rgba[i] - colour.rgba[i]) / (next.time - colour.time)
                });
            }
        }
        for i in 0..4 {
            p.rgba[i] += p.colour_slope[i] * seconds;
        }
        if r.spin_enabled != 0 {
            p.spin += p.spin_speed * seconds;
        }
    }

    /// Its pictures, placed by `place`, into `out`.
    fn pictures(
        &self,
        record: &Record,
        camera: [V3; 3],
        place: &dyn Fn(V3) -> V3,
        blend: [u8; 2],
        out: &mut Vec<Picture>,
        used: &mut usize,
    ) {
        let r = &record.eft;
        let basis = basis_of(r.base_axis, camera);
        let axis = |n: i32| (1..=3).contains(&n);
        let spins = r.spin_enabled != 0 && axis(r.rotation_axis);
        let (left, low) = if r.alternate_uv != 0 {
            (-1.0, 2.0)
        } else {
            (0.0, 1.0)
        };
        let texture = record.frames.get(self.frame).copied().flatten();
        let each = record.mesh.as_ref().filter(|_| r.mesh_animation == 0);
        const QUAD: [u16; 6] = [0, 1, 2, 2, 1, 3];
        for p in &self.particles {
            let finite = (p.position.iter().chain(&p.velocity))
                .chain([&p.size, &p.spin])
                .all(|v| v.is_finite());
            if !finite || out.len() >= MOST_PICTURES {
                continue;
            }
            let moving = if r.motion_mode != 0 { 1.0 } else { 0.0 };
            let centre = place(std::array::from_fn(|a| {
                p.position[a] + p.velocity[a] * moving
            }));
            let spin = spins.then(|| {
                turn(
                    r.rotation_axis,
                    if each.is_some() { p.spin } else { -p.spin },
                )
            });
            // On a mesh the spin takes the place of the first angle.
            let angle = (p.initial_angle != 0.0
                && axis(r.initial_angle_axis)
                && !(each.is_some() && spin.is_some()))
            .then(|| turn(r.initial_angle_axis, p.initial_angle));
            let h = p.size / 2.0;
            let (positions, uvs) = match each {
                Some(mesh) => mesh.at(p.mesh_clock, p.size),
                None => (
                    vec![-h, h, 0.0, h, h, 0.0, -h, -h, 0.0, h, -h, 0.0],
                    vec![left, 0.0, 1.0, 0.0, left, low, 1.0, low],
                ),
            };
            let placed = |k: usize| -> Option<(V3, [f32; 2])> {
                let mut v: V3 = [
                    *positions.get(k * 3)?,
                    *positions.get(k * 3 + 1)?,
                    *positions.get(k * 3 + 2)?,
                ];
                if let Some(m) = &spin {
                    v = through(v, m);
                }
                if let Some(m) = &angle {
                    v = through(v, m);
                }
                let v = through(v, &basis);
                let uv = [
                    uvs.get(k * 2).copied().unwrap_or(0.0),
                    uvs.get(k * 2 + 1).copied().unwrap_or(0.0),
                ];
                Some(([v[0] + centre[0], v[1] + centre[1], v[2] + centre[2]], uv))
            };
            let indices = each.map_or(&QUAD[..], |m| &m.indices[..]);
            if *used + indices.len() > MOST_CORNERS {
                continue;
            }
            let corners: Option<Vec<_>> = indices.iter().map(|&i| placed(usize::from(i))).collect();
            let Some(corners) = corners else {
                continue;
            };
            *used += corners.len();
            out.push(Picture {
                mirror: r.alternate_uv != 0,
                corners,
                rgba: p.rgba.map(|v| {
                    if v > 1.0 {
                        255
                    } else if v > 0.0 {
                        (v * 255.0 + 0.5) as u8
                    } else {
                        0
                    }
                }),
                texture,
                blend,
            });
        }
    }
}

/// Which way a picture stands: facing the camera, flat on the ground, upright and turned toward the camera, or as the
/// world's axes.
fn basis_of(base_axis: i32, camera: [V3; 3]) -> [V3; 3] {
    match base_axis {
        1 => [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
        3 => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        2 => turn(2, camera[2][0].atan2(camera[2][2])),
        _ => camera,
    }
}

/// A turn by `angle` about x, y or z (1, 2 or 3), as rows.
fn turn(axis: i32, angle: f32) -> [V3; 3] {
    let (c, s) = (angle.cos(), angle.sin());
    match axis {
        1 => [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]],
        2 => [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]],
        _ => [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]],
    }
}

fn through(p: V3, m: &[V3; 3]) -> V3 {
    std::array::from_fn(|a| p[0] * m[0][a] + p[1] * m[1][a] + p[2] * m[2][a])
}

/// The D3D11 factor (1 to 11) of a blend name the game draws with.
pub fn factor(name: &str) -> Option<u8> {
    let at = studio_formats::effect::eft::BLEND_NAMES
        .iter()
        .position(|n| *n == name)?;
    u8::try_from(at + 1).ok().filter(|f| *f <= 11)
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_formats::effect::eft::{EftColorKey, EftRecord, EftSizeKey};

    fn record() -> EftRecord {
        EftRecord {
            name: Vec::new(),
            randomize_velocity: [0; 3],
            continue_emission: 1,
            destination_blend: 1,
            motion_mode: 0,
            source_blend: 4,
            animation_loop: 1,
            mesh_index: -1,
            mesh_animation: 0,
            frame_interval: 0.1,
            maximum_rate: 20.0,
            maximum_lifetime: 1.0,
            minimum_rate: 20.0,
            minimum_lifetime: 1.0,
            emission_duration: 1.0,
            angular_speed: 0.0,
            unknown44: 0.0,
            spawn_half_extents: [0.0; 3],
            acceleration: [0.0; 3],
            position: [0.0; 3],
            minimum_velocity: [0.0, 1.0, 0.0],
            maximum_velocity: [0.0, 1.0, 0.0],
            base_axis: 0,
            acceleration_enabled: 0,
            attraction_enabled: 0,
            attraction_target: [0.0; 3],
            attraction_strength: 0.0,
            random_spin: 0,
            spin_enabled: 0,
            spin_speed: 0.0,
            rotation_axis: 0,
            ef3_render_fields: [0; 2],
            color_keys: vec![
                EftColorKey {
                    rgba: [1.0; 4],
                    time: 0.0,
                },
                EftColorKey {
                    rgba: [1.0, 1.0, 1.0, 0.0],
                    time: 1.0,
                },
            ],
            velocity_keys: Vec::new(),
            size_keys: vec![EftSizeKey {
                minimum: 2.0,
                maximum: 2.0,
                time: 0.0,
            }],
            alternate_uv: 0,
            initial_angle_axis: 0,
            minimum_angle_degrees: 0,
            maximum_angle_degrees: 0,
            texture_ids: vec![0],
        }
    }

    #[test]
    fn an_endless_emitter_keeps_rising_pictures_at_its_row() {
        let mut effects = Effects {
            records: vec![Record {
                eft: record(),
                frames: vec![Some(3)],
                blend: Some([factor("SRCALPHA").unwrap_or(0), factor("ONE").unwrap_or(0)]),
                mesh: None,
            }],
            water: None,
            clock: 0.0,
            rows: vec![Row::new(
                [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 10.0, 0.0, 10.0],
                vec![PartOf {
                    record: 0,
                    delay: 0.0,
                }],
                1,
            )],
        };
        assert_eq!(effects.records[0].blend, Some([5, 2]));
        for _ in 0..120 {
            effects.step([10.0, 0.0, 0.0], 100.0);
        }
        assert!(effects.moving([10.0, 0.0, 0.0], 100.0));
        assert!(!effects.moving([500.0, 0.0, 0.0], 100.0));
        let camera = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let shown = effects.pictures(camera, [10.0, 0.0, 0.0], 100.0);
        // 20 a second living 1 s: about 20 at once, each 2 wide, above the row and fading.
        assert!((15..=25).contains(&shown.len()), "{}", shown.len());
        let p = &shown[0];
        assert_eq!((p.texture, p.blend), (Some(3), [5, 2]));
        assert!((p.corners[1].0[0] - p.corners[0].0[0] - 2.0).abs() < 1e-4);
        assert!(
            shown
                .iter()
                .all(|p| p.corners[0].0[1] > 0.0 && p.corners[0].0[2] == 10.0)
        );
        assert!(
            effects
                .pictures(camera, [500.0, 0.0, 0.0], 100.0)
                .is_empty()
        );
    }

    /// Episode 6's `Game.exe` gives a particle the float at 0x748344 (0.3) when its emitter has no size keys
    /// (0x5906a5), and draws the quad half of that to each side (0x58d9b2).
    #[test]
    fn a_picture_of_an_emitter_without_size_keys_is_0_3_across_as_the_game_draws_it() {
        let mut eft = record();
        eft.size_keys.clear();
        let mut effects = Effects {
            records: vec![Record {
                eft,
                frames: vec![Some(3)],
                blend: Some([5, 2]),
                mesh: None,
            }],
            water: None,
            clock: 0.0,
            rows: vec![Row::new(
                [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 10.0, 0.0, 10.0],
                vec![PartOf {
                    record: 0,
                    delay: 0.0,
                }],
                1,
            )],
        };
        for _ in 0..60 {
            effects.step([10.0, 0.0, 0.0], 100.0);
        }
        let camera = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let shown = effects.pictures(camera, [10.0, 0.0, 0.0], 100.0);
        assert!(!shown.is_empty());
        for p in &shown {
            let xs: Vec<f32> = p.corners.iter().map(|c| c.0[0]).collect();
            let high = xs.iter().fold(f32::MIN, |a, &b| a.max(b));
            let wide = high - xs.iter().fold(f32::MAX, |a, &b| a.min(b));
            assert!((wide - NO_KEYS_SIZE).abs() < 1e-5, "{wide}");
        }
        assert_eq!(NO_KEYS_SIZE.to_le_bytes(), [0x9A, 0x99, 0x99, 0x3E]);
    }
}
