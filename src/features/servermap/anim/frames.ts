// Which frame a vertex-frame model (.VANI) shows, as Episode 6's Game.exe counts it (FORMAT_SPEC.md, "`.vani` and `.ani`
// playback"), and which pose of a standing creature's clip a picture shows. Pure: the tests run it.

/** A playing model's count: the milliseconds since its last frame, and the frame it shows. */
export interface FrameClock { time: number; frame: number }

export const frameClock = (): FrameClock => ({ time: 0, frame: 0 });

/** The game's clock counts whole milliseconds, and so do its rules (maniMotion.ts, `vaniStepped`). A page's frames are not
 *  whole: on a fast screen one lasts 1.5 or 2.1 ms, and dropping the part of each made everything move up to a third too
 *  slowly (under 1 ms, not at all). So the part is owed to the next frame. */
export class WholeMs {
  private owed = 0;
  /** The whole milliseconds of a frame that lasted `ms`, with what earlier frames left over. */
  take(ms: number): number {
    this.owed += Math.max(0, ms);
    const whole = Math.trunc(this.owed);
    this.owed -= whole;
    return whole;
  }
}

/** The frames a second the game is taken to draw: it has no rate of its own in its code, and how fast a moving building
 *  or a vertex model moves depends on it (QUESTIONS.md 12; the owner's choice of 2026-12-20: 60 unless set). */
export type GameRate = 60 | 30;

/** The game's frames in the page's time. The game gives each frame's whole milliseconds to what moves,
 *  dt = ftol(g_dt * 1000) (`0x454FB7`): 16 at 60 frames a second, 33 at 30, and what moves steps once those reach its
 *  file's (`vaniStepped`, maniMotion.ts). The page's own frames are of any length (2 ms on a fast screen), so the game's
 *  are counted out of the time that passed: `take` says how many ended, and each is given `dt`. */
export class GameFrames {
  /** The whole milliseconds the game counts for one frame at this rate. */
  readonly dt: number;
  private readonly rate: GameRate;
  private passed = 0;
  private given = 0;
  constructor(rate: GameRate) {
    this.rate = rate;
    this.dt = Math.trunc(1000 / rate);
  }
  /** How many of the game's frames ended in the `ms` that passed. */
  take(ms: number): number {
    this.passed += Math.max(0, ms);
    // Counted from the time in all, not frame by frame, so no part of a frame is lost to rounding.
    const due = Math.floor((this.passed * this.rate) / 1000), frames = due - this.given;
    this.given = due;
    if (this.passed >= 1000) ((this.passed -= 1000), (this.given -= this.rate));
    return frames;
  }
}

/** One frame of the game that lasted `ms`, for a VANI of `count` frames of `milliseconds` each (update `0x5CF760`, `0x5CF5F0`):
 *  the timer grows by the whole milliseconds, and once it has reached the file's the frame goes on by one (back to 0
 *  after the last) and the timer goes to 0. One frame at most, whatever is over is dropped, nothing between two frames.
 *  True when another frame is shown. */
export function vaniStepped(c: FrameClock, ms: number, milliseconds: number, count: number): boolean {
  c.time += Math.trunc(ms);
  if (c.time < milliseconds) return false;
  c.time = 0;
  const next = c.frame + 1 >= count ? 0 : c.frame + 1;
  if (next === c.frame) return false;
  c.frame = next;
  return true;
}

/** The game plays a creature's clip at 30 frames a second (`0x439390`). */
export const CLIP_RATE = 30;
/** At most this many poses of a clip are kept for a look: of a longer clip every second, third... frame is kept. */
export const MOST_POSES = 48;

/** The poses kept of a clip: `count` of them, `step` frames from one to the next, of a clip of `frames` frames (its last
 *  frame's number). */
export interface Kept { count: number; step: number; frames: number }

/** The kept pose shown `seconds` into a standing clip, which starts again at its end as the game's does (slot 6, table
 *  `0x4396B8`): the game is at frame `seconds * 30` there, and the pose kept at or before that frame is shown. */
export function poseAt(seconds: number, kept: Kept): number {
  const frames = Math.max(1, Math.floor(kept.frames)), step = Math.max(1, Math.floor(kept.step));
  const frame = Math.floor((Math.max(0, seconds) * CLIP_RATE) % frames);
  return Math.max(0, Math.min(kept.count - 1, Math.floor(frame / step)));
}
