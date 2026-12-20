// How an effect's emitters move and where their pictures stand, as the game moves and draws them,
// in the game's own space (z is the other way round on screen). Pure: no React, no three.js.
// A number the file holds as NaN arrives as null and counts as 0.

export type V3 = [number, number, number];

/** An emitter as the file has it (`EftRecord`, eft.rs); only what moves or places a picture. */
export interface EftRecord {
  randomizeVelocity: V3;
  continueEmission: number;
  motionMode: number;
  animationLoop: number;
  meshAnimation: number;
  frameInterval: number;
  minimumRate: number;
  maximumRate: number;
  minimumLifetime: number;
  maximumLifetime: number;
  emissionDuration: number;
  angularSpeed: number;
  spawnHalfExtents: V3;
  acceleration: V3;
  position: V3;
  minimumVelocity: V3;
  maximumVelocity: V3;
  baseAxis: number;
  accelerationEnabled: number;
  attractionEnabled: number;
  attractionTarget: V3;
  attractionStrength: number;
  randomSpin: number;
  spinEnabled: number;
  spinSpeed: number;
  rotationAxis: number;
  colorKeys: { rgba: [number, number, number, number]; time: number }[];
  velocityKeys: { value: number; time: number }[];
  sizeKeys: { minimum: number; maximum: number; time: number }[];
  alternateUv: number;
  initialAngleAxis: number;
  minimumAngleDegrees: number;
  maximumAngleDegrees: number;
  textureIds: number[];
}

/** A `.3DE`: its frames in the file's order, each vertex in the game's space, and its triangles. */
export interface EffectMesh {
  frames: { key: number; positions: ArrayLike<number>; uvs: ArrayLike<number> }[];
  indices: ArrayLike<number>;
}

/** An emitter of what is played: its record, when it starts, and the mesh it names. */
export interface Part {
  record: EftRecord;
  delay: number;
  mesh: EffectMesh | null;
}

export interface Place {
  turn: Basis;
  at: V3;
}

interface Particle {
  age: number;
  lifetime: number;
  position: V3;
  velocity: V3;
  size: number;
  sizeSlope: number;
  sizeTarget: number;
  sizeCursor: number;
  velocityGrowth: number;
  velocitySlope: number;
  velocityCursor: number;
  rgba: number[];
  colorSlope: number[];
  colorCursor: number;
  spin: number;
  spinSpeed: number;
  initialAngle: number;
  meshClock: number;
}

/** The entries of what is played without those of the emitters in `hidden` (by their number in the file). */
export const playedOf = <E extends { effectId: number }>(entries: readonly E[], hidden?: ReadonlySet<number>): readonly E[] =>
  hidden?.size ? entries.filter((e) => !hidden.has(e.effectId)) : entries;

/** The size of a picture whose emitter has no size keys, in world units across. The game's own: Episode 6's `Game.exe`
 *  stores the float at 0x748344 (0.3) into a new particle when the emitter's size-key count is zero (0x5906a5 to
 *  0x5906ad; the mesh particle's twin at 0x591551), and draws a quad half of the size to each side (0x58d9b2). The
 *  other episodes' games were not read. */
export const NO_KEYS_SIZE = 0.3;
/** The picture moves in steps of this many seconds, so a time always shows the same picture. */
export const TICK = 1 / 60;
/** How long an effect that never ends is shown before it starts again. */
export const ENDLESS = 10;
/** The game's keys a second of a `.3DE` (its clock mode 5, which every effect but a cast's has). */
const KEYS = 30;
// shortcut: the game has none of these limits; they keep a damaged file from holding the studio up, at about twice what
// the effects of EP4 to EP8 need: 68 s (but for quest effects of 10,000 s, as good as endless), 436 emitters, 7,459
// pictures and 65,292 corners at once. Raise one when an effect of the game is cut.
/** The longest an effect is shown, in seconds. */
export const LONGEST = 120;
export const MOST_PARTS = 1000;
/** Pictures at once, of all emitters together. */
export const MOST_PICTURES = 15_000;
/** Corners of the pictures at once, of all emitters together. */
export const MOST_VERTICES = 150_000;
const AXES = [0, 1, 2] as const;

/** The C runtime's `rand()`, which the game draws its chances from: 0 to 32767. */
export function crtRandom(seed: number): () => number {
  let state = seed >>> 0;
  return () => (((state = (Math.imul(state, 214013) + 2531011) >>> 0) >>> 16) & 0x7fff);
}

export function meshClock(clock: number, seconds: number, last: number, loop: boolean): number {
  const next = clock + seconds * KEYS;
  return next > last ? (loop ? 0 : last) : next;
}

/** The vertices of `mesh` at `clock`, `scale` times as large (`EvaluateThreeDe`). */
export function meshAt(mesh: EffectMesh, clock: number, scale: number): { positions: number[]; uvs: number[] } {
  const { frames } = mesh;
  if (!frames.length) return { positions: [], uvs: [] };
  let at = 0;
  while (at + 1 < frames.length && !(frames[at]!.key > clock - 2)) at++;
  if (frames[at]!.key > clock && at > 0) at--;
  const from = frames[at]!;
  const still = frames.length === 1 || frames[frames.length - 1]!.key <= clock;
  const to = still ? from : frames[at + 1]!;
  const t = still ? 0 : (clock - from.key) / (to.key - from.key);
  const between = (a: ArrayLike<number>, b: ArrayLike<number>, by: number) => Array.from(a, (v, i) => (v + (b[i]! - v) * t) * by);
  return { positions: between(from.positions, to.positions, scale), uvs: between(from.uvs, to.uvs, 1) };
}

/** One emitter (`EftEmitter`). */
export class Emitter {
  readonly record: EftRecord;
  readonly mesh: EffectMesh | null;
  readonly random: () => number;
  particles: Particle[] = [];
  /** The picture of its list it shows. */
  frame = 0;
  active = true;
  /** Whether pictures were left out, as there was no room for more. */
  cut = false;
  private delay: number;
  private remaining: number;
  private fraction = 0;
  private frameTime = 0;
  private clock = 0;
  /** The mesh's last key. */
  private last: number;
  /** The mesh's last corner alone: the path of a moving mesh. */
  private readonly tip: EffectMesh | null;
  /** Whether it goes on past its emission time. */
  private readonly goesOn: boolean;

  constructor(part: Part, random: () => number) {
    this.record = part.record;
    this.mesh = part.mesh;
    this.delay = part.delay;
    this.last = part.mesh?.frames.reduce((most, f) => Math.max(most, f.key), 0) ?? 0;
    this.tip = part.mesh && { frames: part.mesh.frames.map((f) => ({ key: f.key, positions: Array.from(f.positions).slice(-3), uvs: [] })), indices: [] };
    this.random = random;
    this.goesOn = endless(part);
    this.remaining = part.record.emissionDuration;
  }

  /** `a` up to `a + |b - a|`; two alike take no chance from the row. */
  sample(a: number, b: number): number {
    return a === b ? a : a + Math.abs(b - a) * (this.random() / 32767);
  }

  private whole(a: number, b: number): number {
    return a === b ? a : a + (this.random() % (Math.abs(b - a) + 1));
  }

  /** One step on; at most `room` pictures are shown after it. */
  update(seconds: number, room = MOST_PICTURES): void {
    if (!this.active) return;
    // The step that ends the wait moves nothing either.
    if (this.delay > 0) return void (this.delay -= seconds);
    const r = this.record;
    let place: Place = NOWHERE;
    const path = this.mesh !== null && r.meshAnimation !== 0;
    if (path) {
      this.clock = meshClock(this.clock, seconds, this.last, r.animationLoop !== 0);
      const { positions } = meshAt(this.tip!, this.clock, 1);
      if (positions.length) place = { turn: WORLD, at: positions as V3 };
    }
    this.active = this.simulate(seconds, place, !path, room);
    if (!this.active) return;
    this.frameTime += seconds;
    if (this.frameTime > r.frameInterval) {
      this.frameTime = 0;
      if (this.frame + 1 < r.textureIds.length) this.frame++;
      else if (r.animationLoop !== 0) this.frame = 0;
    }
  }

  private simulate(seconds: number, from: Place, meshClocks: boolean, room: number): boolean {
    const r = this.record;
    this.particles = this.particles.filter((p) => {
      if (p.lifetime > 0 && (p.age += seconds) > p.lifetime) return false;
      this.move(p, seconds, meshClocks);
      return true;
    });
    if (!this.goesOn && this.remaining <= 0) return this.particles.length > 0;
    this.remaining -= seconds;
    let births = 0;
    if (r.minimumRate === 1 && r.maximumRate === 1) births = this.remaining <= 0 ? 1 : 0;
    else {
      const expected = this.sample(r.minimumRate, r.maximumRate) * seconds;
      births = Math.trunc(expected);
      this.fraction += expected - births;
      if (this.fraction > 1) {
        const carry = Math.trunc(this.fraction);
        births += carry;
        this.fraction -= carry;
      }
      births = !this.goesOn && this.remaining <= 0 ? 0 : Math.min(births, 200);
    }
    const fit = Math.max(0, Math.min(births, room - this.particles.length));
    if (fit < births) this.cut = true;
    for (let i = 0; i < fit; i++) this.particles.push(this.born(from));
    return true;
  }

  private born(from: Place): Particle {
    const r = this.record;
    const lifetime = this.sample(r.minimumLifetime, r.maximumLifetime);
    const velocity = AXES.map((a) => this.sample(r.minimumVelocity[a], r.maximumVelocity[a])) as V3;
    const position = AXES.map((a) => r.position[a] + this.sample(-r.spawnHalfExtents[a], r.spawnHalfExtents[a])) as V3;
    const first = r.sizeKeys[0];
    const size = first ? this.sample(first.minimum, first.maximum) : NO_KEYS_SIZE;
    const spinSpeed = r.randomSpin !== 0 ? this.sample(0, r.spinSpeed) : r.spinSpeed;
    let [lower, upper] = [r.minimumAngleDegrees, r.maximumAngleDegrees];
    if (lower > upper) {
      if (this.whole(0, 1) !== 0) upper = 360;
      else lower = 0;
    }
    const initialAngle = (this.whole(lower, upper) * Math.PI) / 180;
    // Without colours it starts black and unseen, and brightens over its life.
    const slope = r.colorKeys.length ? 0 : 1 / lifetime;
    return {
      ...{ age: 0, lifetime, position: placed(position, from), velocity, size, sizeSlope: 0, sizeTarget: 0, sizeCursor: 0 },
      ...{ velocityGrowth: 0, velocitySlope: 0, velocityCursor: 0, rgba: [0, 0, 0, 0], colorSlope: [slope, slope, slope, slope] },
      ...{ colorCursor: 0, spin: 0, spinSpeed, initialAngle, meshClock: 0 },
    };
  }

  private move(p: Particle, seconds: number, meshClocks: boolean): void {
    const r = this.record;
    const chance = (a: 0 | 1 | 2) => this.sample(r.minimumVelocity[a], r.maximumVelocity[a]);
    for (const a of AXES) if (r.randomizeVelocity[a] !== 0) p.velocity[a] = chance(a);
    if (r.motionMode === 0) for (const a of AXES) p.position[a] += p.velocity[a] * seconds;
    else if (r.motionMode >= 1 && r.motionMode <= 3) {
      const [one, two] = ([[0, 2], [1, 0], [2, 1]] as const)[r.motionMode - 1]!;
      const [cos, sin] = [Math.cos(r.angularSpeed * seconds), Math.sin(r.angularSpeed * seconds)];
      const [x, y] = [p.velocity[one], p.velocity[two]];
      p.velocity[one] = cos * x - sin * y;
      p.velocity[two] = cos * y + sin * x;
      for (const a of AXES) p.velocity[a] += chance(a) * seconds;
    }

    const size = r.sizeKeys[p.sizeCursor];
    if (size && p.age >= size.time) {
      const next = r.sizeKeys[++p.sizeCursor];
      if (next) {
        p.sizeTarget = this.sample(next.minimum, next.maximum);
        p.sizeSlope = (p.sizeTarget - p.size) / (next.time - size.time);
      } else {
        p.size = p.sizeTarget = this.sample(size.minimum, size.maximum);
        p.sizeSlope = 0;
      }
    }
    p.size += p.sizeSlope * seconds;
    if ((p.sizeSlope > 0 && p.size > p.sizeTarget) || (p.sizeSlope < 0 && p.size < p.sizeTarget)) p.size = p.sizeTarget;

    const speed = r.velocityKeys[p.velocityCursor];
    if (speed && p.age >= speed.time) {
      const next = r.velocityKeys[++p.velocityCursor];
      if (next) {
        p.velocityGrowth = speed.value;
        p.velocitySlope = (next.value - speed.value) / (next.time - speed.time);
      }
    }
    p.velocityGrowth += p.velocitySlope * seconds;
    for (const a of AXES) p.velocity[a] += p.velocity[a] * seconds * p.velocityGrowth;

    if (r.attractionEnabled !== 0) {
      const toward = AXES.map((a) => r.attractionTarget[a] - p.position[a]);
      const length = Math.hypot(...toward);
      if (length > 0) for (const a of AXES) p.velocity[a] += (toward[a]! / length) * r.attractionStrength * seconds;
    }
    if (r.accelerationEnabled !== 0) for (const a of AXES) p.velocity[a] += r.acceleration[a] * seconds;

    // One key a step; past the last one the colour goes on as it was going.
    const colour = r.colorKeys[p.colorCursor];
    if (colour && p.age >= colour.time) {
      const next = r.colorKeys[++p.colorCursor];
      if (next) {
        p.rgba = [...colour.rgba];
        p.colorSlope = colour.rgba.map((c, i) => (next.rgba[i]! - c) / (next.time - colour.time));
      }
    }
    p.rgba = p.rgba.map((c, i) => c + p.colorSlope[i]! * seconds);
    if (r.spinEnabled !== 0) p.spin += p.spinSpeed * seconds;
    if (meshClocks && this.mesh) p.meshClock = meshClock(p.meshClock, seconds, this.last, r.animationLoop !== 0);
  }
}

/** The emitters of `parts` from their start; the same time always gives the same picture. */
export class Play {
  readonly parts: Part[];
  emitters: Emitter[] = [];
  private ticks = 0;

  constructor(parts: Part[]) {
    this.parts = parts;
    this.restart();
  }

  private restart() {
    this.ticks = 0;
    this.emitters = this.parts.map((part, i) => new Emitter(part, crtRandom(i + 1)));
  }

  /** Goes to `seconds`, at most `steps` steps in this call; whether it is there. */
  to(seconds: number, steps = Infinity): boolean {
    const want = Math.round(Math.min(Math.max(0, seconds) || 0, LONGEST) / TICK);
    if (want < this.ticks) this.restart();
    let shown = this.emitters.reduce((n, e) => n + e.particles.length, 0);
    for (let i = 0; i < steps && this.ticks < want; i++, this.ticks++)
      for (const e of this.emitters) {
        const before = e.particles.length;
        e.update(TICK, MOST_PICTURES - shown + before);
        shown += e.particles.length - before;
      }
    return this.ticks >= want;
  }

  /** Whether pictures were left out on the way here. */
  get cut(): boolean {
    return this.emitters.some((e) => e.cut);
  }
}

const endless = (part: Part): boolean => part.record.continueEmission !== 0;

/** [`lengthOf`] without its limit. */
function wholeLength(parts: Part[]): number {
  let length = 0;
  for (const part of parts) {
    const { record: r, delay } = part;
    const life = r.minimumLifetime + Math.abs(r.maximumLifetime - r.minimumLifetime);
    const goesOn = endless(part);
    const emits = goesOn || r.emissionDuration > 0;
    if (!emits) continue;
    const ends = [delay, r.emissionDuration, life].reduce((sum, v) => sum + (Math.max(0, v) || 0), 0);
    length = Math.max(length, ends, goesOn || r.minimumLifetime <= 0 ? ENDLESS : 0);
  }
  return length;
}

/** When the last picture of `parts` is gone, in seconds; at least [`ENDLESS`] when one of them never stops, and
 *  [`LONGEST`] at most. */
export const lengthOf = (parts: Part[]): number => Math.min(wholeLength(parts), LONGEST);
export const isLong = (parts: Part[]): boolean => wholeLength(parts) > LONGEST;

/** Whether a number of `record` is none (the file's NaN and infinity, null by the time they are here). */
export const broken = (record: EftRecord): boolean => JSON.stringify(record).includes("null");

/** Three rows: where a picture's x, y and z point. */
export type Basis = [V3, V3, V3];
const WORLD: Basis = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
const NOWHERE: Place = { turn: WORLD, at: [0, 0, 0] };
const GROUND: Basis = [[1, 0, 0], [0, 0, 1], [0, -1, 0]];

/** Which way a picture of `record` stands, seen by a camera with these axes (right, up, forward). */
export function basisOf(record: EftRecord, camera: Basis, world = WORLD): Basis {
  if (record.baseAxis === 1) return GROUND;
  if (record.baseAxis === 3) return world;
  if (record.baseAxis !== 2) return camera;
  const heading = Math.atan2(camera[2][0], camera[2][2]);
  return turn(2, heading);
}

/** A turn by `angle` about x, y or z (1, 2 or 3), as rows. */
export function turn(axis: number, angle: number): Basis {
  const [c, s] = [Math.cos(angle), Math.sin(angle)];
  if (axis === 1) return [[1, 0, 0], [0, c, s], [0, -s, c]];
  if (axis === 2) return [[c, 0, -s], [0, 1, 0], [s, 0, c]];
  return [[c, s, 0], [-s, c, 0], [0, 0, 1]];
}

const through = (p: ArrayLike<number>, m: Basis): V3 => AXES.map((a) => p[0]! * m[0][a] + p[1]! * m[1][a] + p[2]! * m[2][a]) as V3;

const placed = (p: V3, { turn, at }: Place): V3 => through(p, turn).map((v, a) => v + at[a]!) as V3;

/** Colour bytes of a picture, as the game clamps and rounds them. */
export const bytesOf = (rgba: number[]): number[] => rgba.map((v) => (v > 1 ? 255 : v > 0 ? Math.trunc(v * 255 + 0.5) : 0));

export interface Shape {
  positions: number[];
  uvs: number[];
  colors: number[];
  indices: number[];
  /** The corners it took of the room, and whether pictures were left out for want of it. */
  cost: number;
  cut: boolean;
}

/** Every picture of `emitter` now, in `room` corners: two triangles a particle, or its mesh when the record draws one on
 *  each. */
export function shapeOf({ record: r, particles, mesh }: Emitter, camera: Basis, room = MOST_VERTICES): Shape {
  const out: Shape = { positions: [], uvs: [], colors: [], indices: [], cost: 0, cut: false };
  const basis = basisOf(r, camera, NOWHERE.turn);
  const axis = (n: number) => n >= 1 && n <= 3;
  const spins = r.spinEnabled !== 0 && axis(r.rotationAxis);
  const each = mesh && r.meshAnimation === 0 ? mesh : null;
  const cost = each ? Math.max((each.frames[0]?.positions.length ?? 0) / 3, each.indices.length / 3) : 4;
  const [left, low] = r.alternateUv !== 0 ? [-1, 2] : [0, 1];
  for (const p of particles) {
    // A key pair at one time divides by nothing: the game's number is no place either.
    if (![...p.position, ...p.velocity, p.size, p.spin].every(Number.isFinite)) continue;
    if (out.cost + cost > room) {
      out.cut = true;
      break;
    }
    out.cost += cost;
    const centre = placed(AXES.map((a) => p.position[a] + (r.motionMode !== 0 ? p.velocity[a] : 0)) as V3, NOWHERE);
    const spin = spins ? turn(r.rotationAxis, each ? p.spin : -p.spin) : null;
    const angle = p.initialAngle !== 0 && axis(r.initialAngleAxis) ? turn(r.initialAngleAxis, p.initialAngle) : null;
    const h = p.size / 2;
    const at = each ? meshAt(each, p.meshClock, p.size) : { positions: [-h, h, 0, h, h, 0, -h, -h, 0, h, -h, 0], uvs: [left, 0, 1, 0, left, low, 1, low] };
    const first = out.positions.length / 3;
    const colour = bytesOf(p.rgba);
    for (let i = 0; i < at.positions.length; i += 3) {
      let v: V3 = [at.positions[i]!, at.positions[i + 1]!, at.positions[i + 2]!];
      if (spin) v = through(v, spin);
      // On a mesh the spin takes the place of the first angle.
      if (angle && !(each && spin)) v = through(v, angle);
      v = through(v, basis);
      out.positions.push(v[0] + centre[0], v[1] + centre[1], v[2] + centre[2]);
      out.colors.push(...colour);
    }
    for (const uv of at.uvs) out.uvs.push(uv);
    for (const i of each ? Array.from(each.indices) : [0, 1, 2, 2, 1, 3]) out.indices.push(first + i);
  }
  return out;
}
