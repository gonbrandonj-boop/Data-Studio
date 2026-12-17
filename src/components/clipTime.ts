// The times of a clip that plays (ClipBar.tsx). Pure: no React, no Tauri.

/** One frame of a clip: the client plays 30 a second. */
export const FRAME = 1 / 30;
export const SPEEDS = [0.25, 0.5, 0.75, 1, 1.5, 2];

/** Closer than this to a frame is on it: a float never lands exactly. */
const ON = 1e-3;

/** `at` moved `by` frames of `frame` seconds, onto a frame; past either end it goes on from the other. The slider's end is
 *  past the last frame, so one on from there is the first. */
export function stepped(at: number, by: 1 | -1, length: number, frame = FRAME): number {
  const count = Math.round(length / frame);
  if (!(count > 1)) return 0;
  const next = by > 0 ? Math.min(Math.floor(at / frame + ON), count - 1) + 1 : Math.ceil(at / frame - ON) - 1;
  return (((next % count) + count) % count) * frame;
}

/** The seconds from one drawn frame to the next, both in ms: after a sleep of the window a clip goes on where it was. */
export const elapsedOf = (last: number, time: number): number => Math.min(Math.max(0, time - last) / 1000, 0.25);

/** Where a clip at `at` is after `elapsed` seconds at `speed`: it starts again at its end. */
export const played = (at: number, elapsed: number, speed: number, length: number): number => (length > 0 ? (at + elapsed * speed) % length : 0);

/** The frame shown at `at`, of `count` frames of `frame` seconds each, none between two. */
export const frameAt = (at: number, count: number, frame: number): number => Math.max(0, Math.min(count - 1, Math.floor(at / frame + ON)));
