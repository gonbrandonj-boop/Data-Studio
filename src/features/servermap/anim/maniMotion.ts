// How Episode 6's Game.exe moves a building that has a MANI row: the state it keeps, the step it takes and the matrix it
// draws with, written from its code (FORMAT_SPEC.md, "`.mani` motion"). The other episodes' games were not read. Pure: no
// imports but types, so the tests run it.

import type { ManiDoc } from "../../world/mapModel";
import { placed, type Placement } from "../clientModels.ts";

/** What a `.mani` file says, as its reader names it. */
export type ManiRule = Omit<ManiDoc, "kind" | "unused11c">;

type Vec = [number, number, number];

/** What the game keeps for one moving building between its steps. Every number it stores is a 32-bit float or an int. */
export interface ManiState {
  /** Milliseconds since the last step. */
  timer: number;
  swingAngle: number;
  /** What the swing's angle changes by each step. */
  swingStep: number;
  /** The swing goes down. */
  swingBack: boolean;
  /** Milliseconds the swing still waits at its end. */
  swingPause: number;
  orbitAngle: number;
  spinAngle: number;
  /** Where the move is, from the row's position. */
  at: Vec;
  /** The end the move comes from, and the one it goes to. */
  from: Vec;
  to: Vec;
  speed: number;
  movePause: number;
}

const f = Math.fround;

/** The state a moving building starts with (`0x5CC690`): the move's speed and the swing's step are the file's, the move
 *  goes from the row's position to `direction * distance` (the direction as stored, not made a unit one), all else 0. */
export function started(m: ManiRule): ManiState {
  const d = m.moveDirection;
  return {
    timer: 0,
    swingAngle: 0,
    swingStep: f(m.swingStep),
    swingBack: false,
    swingPause: 0,
    orbitAngle: 0,
    spinAngle: 0,
    at: [0, 0, 0],
    from: [0, 0, 0],
    to: [f(d.x * m.moveDistance), f(d.y * m.moveDistance), f(d.z * m.moveDistance)],
    speed: f(m.moveSpeed),
    movePause: 0,
  };
}

const lengthOf = (a: Vec, b: Vec) => f(Math.sqrt(f((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2 + (b[2] - a[2]) ** 2)));

/** One frame of the game that lasted `ms` (`0x5CCF80`): the timer grows by the whole milliseconds, and once it has
 *  reached the file's interval exactly one step is taken and the timer goes back to 0 (what is over is dropped). So the
 *  motion's speed depends on the frame rate. True when a step was taken. */
export function stepped(m: ManiRule, s: ManiState, ms: number): boolean {
  const dt = Math.trunc(ms);
  s.timer += dt;
  if (s.timer < m.interval) return false;
  if (m.swing !== 0) {
    if (s.swingPause > 0) s.swingPause -= dt;
    else {
      s.swingAngle = f(s.swingBack ? s.swingAngle - s.swingStep : s.swingStep + s.swingAngle);
      // 0x5CD023: it turns back once the limit is at or under the angle's size.
      if (m.swingLimit <= Math.abs(s.swingAngle)) {
        s.swingBack = !s.swingBack;
        s.swingStep = f(m.swingStep);
        s.swingPause = m.swingPause;
      }
    }
  }
  // 0x5CD073, 0x5CD0A9: back to 0 once the angle reaches 360.0, although it is used as radians.
  if (m.orbit !== 0) {
    s.orbitAngle = f(m.orbitStep + s.orbitAngle);
    if (s.orbitAngle >= 360) s.orbitAngle = 0;
  }
  if (m.spin !== 0) {
    s.spinAngle = f(m.spinStep + s.spinAngle);
    if (s.spinAngle >= 360) s.spinAngle = 0;
  }
  if (m.move !== 0) {
    if (s.movePause > 0) s.movePause -= dt;
    else {
      // 0x5C6AA0: the way from one end to the other, divided by its length without a check (ends that are the same
      // place give no number, and the building is not drawn from then on).
      const long = lengthOf(s.from, s.to);
      for (let k = 0; k < 3; k++) s.at[k] = f(s.at[k]! + f(f((s.to[k]! - s.from[k]!) / long) * s.speed));
      s.speed = f(m.moveAcceleration * s.speed);
      // 0x5CD1A9: past the far end it is put on it, the ends change places, and it waits.
      if (lengthOf(s.from, s.at) > long) {
        s.at = [...s.to];
        [s.from, s.to] = [s.to, s.from];
        s.speed = f(m.moveSpeed);
        s.movePause = m.movePause;
      }
    }
  }
  s.timer = 0;
  return true;
}

/** The game's rotation by `angle` about `axis` as nine numbers, row after row: the quaternion (axis * sin(angle / 2),
 *  cos(angle / 2)) (`0x5FD0E0`, the axis not made a unit one) turned into a matrix by `0x5FCFD0`. The game multiplies a
 *  row vector by it. */
export function turned(axis: { x: number; y: number; z: number }, angle: number): number[] {
  const half = f(angle * 0.5), sin = f(Math.sin(half)), w = f(Math.cos(half));
  const x = f(axis.x * sin), y = f(axis.y * sin), z = f(axis.z * sin);
  const x2 = f(2 * x), y2 = f(2 * y), z2 = f(2 * z);
  const wx = f(w * x2), wy = f(w * y2), wz = f(w * z2), xx = f(x * x2), xy = f(x * y2), xz = f(x * z2), yy = f(y * y2), yz = f(y * z2), zz = f(z * z2);
  return [1 - (yy + zz), xy - wz, xz + wy, xy + wz, 1 - (xx + zz), yz - wx, xz - wy, yz + wx, 1 - (xx + yy)].map(f);
}

/** a x b, three by three, row after row (`0x578620`). */
const times = (a: number[], b: number[]) => {
  const out = new Array<number>(9);
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) out[i * 3 + j] = f(a[i * 3]! * b[j]! + a[i * 3 + 1]! * b[3 + j]! + a[i * 3 + 2]! * b[6 + j]!);
  return out;
};

/** How the game draws the building in state `s` (`0x5CC800`): `turn`, the rotation of the model about its own origin
 *  (swing, then spin; nine numbers, row after row, for a row vector), and `offset`, what is added to the row's position
 *  before its placement is built (the orbit's (0, 0, 1) turned and stretched to its radius, plus the move). */
export function posed(m: ManiRule, s: ManiState): { turn: number[]; offset: Vec } {
  let turn = [1, 0, 0, 0, 1, 0, 0, 0, 1];
  if (m.swing !== 0) turn = turned(m.swingAxis, s.swingAngle);
  if (m.spin !== 0) {
    const spin = turned(m.spinAxis, s.spinAngle);
    turn = m.swing !== 0 ? times(turn, spin) : spin;
  }
  const offset: Vec = [0, 0, 0];
  if (m.orbit !== 0) {
    // 0x5C8960: (0, 0, 1) as a row vector times the orbit's rotation is that rotation's last row.
    const o = turned(m.orbitAxis, s.orbitAngle), r = f(m.orbitRadius);
    for (let k = 0; k < 3; k++) offset[k] = f(o[6 + k]! * r);
  }
  if (m.move !== 0) for (let k = 0; k < 3; k++) offset[k] = f(offset[k]! + s.at[k]!);
  return { turn, offset };
}

/** three.js's matrix (column after column, as `placed` gives a still model's) of the building of a MANI row at `p` in state
 *  `s`: the game's world matrix is `turn` times the placement of position + offset. null when it gives no direction or no
 *  place: nothing is drawn then. */
export function maniMatrix(m: ManiRule, s: ManiState, p: Placement): number[] | null {
  const { turn, offset } = posed(m, s);
  const at = placed({ position: { x: p.position.x + offset[0], y: p.position.y + offset[1], z: p.position.z + offset[2] }, forward: p.forward, up: p.up });
  if (!at || !turn.every(Number.isFinite)) return null;
  // The scene's space and a model's are the game's with z negated, so the rotation is taken as a column matrix (its
  // rows become columns) with the signs of what crosses z changed.
  const sign = [1, 1, -1], out = [...at];
  for (let col = 0; col < 3; col++)
    for (let row = 0; row < 3; row++) {
      let sum = 0;
      for (let k = 0; k < 3; k++) sum += at[k * 4 + row]! * sign[k]! * sign[col]! * turn[col * 3 + k]!;
      out[col * 4 + row] = sum;
    }
  return out;
}

/** What a motion does, in a few words: "spins, moves to and fro"; "stands still" for none. */
export function maniWords(m: ManiRule): string {
  const does = [m.swing !== 0 && "swings", m.spin !== 0 && "spins", m.orbit !== 0 && "goes round", m.move !== 0 && "moves to and fro"].filter(Boolean);
  return does.length ? does.join(", ") : "stands still";
}
