// The 3D map page's clock: while "Play animations" is on and the page is seen, each drawn frame's milliseconds are given to
// what moves on the map (the moving buildings and vertex models of the client's map, the standing clips of the monsters
// and NPCs), which step by the game's rules (maniMotion.ts, frames.ts). A picture is drawn only when one of them changed.

import { useEffect, useState, type RefObject } from "react";
import type { Crowd, CrowdMotion } from "../crowd";
import type { ClientMap } from "../legacyGround";
import type { StageHandle } from "../MapStage";
import type { MotionSaid } from "./facts";
import { GameFrames, WholeMs, type GameRate } from "./frames";

/** A frame is never counted longer than this: the game counts a frame of over a second as a tenth (0x40CA8E), and a page
 *  that slept goes on where it was. */
const LONGEST_FRAME = 100;
/** How often what moves is counted for the page's words, in milliseconds. */
const SAID_EVERY = 500;

const NO_CROWD: CrowdMotion = { playing: 0, left: 0, failed: [] };
const same = (a: MotionSaid | null, b: MotionSaid) => !!a && a.buildings === b.buildings && a.named === b.named && a.reading === b.reading && a.vertex === b.vertex && a.clips === b.clips && a.left === b.left && a.failed === b.failed;

/** Plays what moves on `map` while `on`; gives what moves, for the page's words (null without a map). Off, or when the map
 *  goes: everything stands as the game starts it. */
export function useMapMotion(handle: RefObject<StageHandle | null>, map: ClientMap | null, crowd: RefObject<Crowd | null>, on: boolean, rate: GameRate = 60): MotionSaid | null {
  const [said, setSaid] = useState<MotionSaid | null>(null);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map) return void setSaid(null);
    let last: MotionSaid | null = null;
    const count = () => {
      const m = map.moving(), c = crowd.current?.moving() ?? NO_CROWD, now = { buildings: m.buildings, named: m.named, reading: m.reading, vertex: m.vertex, clips: c.playing, left: c.left, failed: c.failed };
      if (!same(last, now)) setSaid((last = now));
    };
    count();
    if (!on) {
      // The motions are read whether they play or not: what moves is counted until the map is all there.
      const timer = window.setInterval(count, SAID_EVERY);
      return () => window.clearInterval(timer);
    }
    let frame = 0, before = 0, counted = 0;
    const clock = new WholeMs(), game = new GameFrames(rate);
    const tick = (now: number) => {
      frame = requestAnimationFrame(tick);
      const real = before ? Math.min(LONGEST_FRAME, now - before) : 0, ms = clock.take(real), frames = game.take(real);
      before = now;
      if (now - counted >= SAID_EVERY) ((counted = now), count());
      // Not while the page is hidden, and not under the game's own picture, which draws the map itself.
      if ((ms <= 0 && frames <= 0) || document.hidden || stage.mode !== "studio") return;
      // The buildings and the vertex models step on the game's frames, each given the milliseconds the game counts for
      // one (frames.ts `GameFrames`); the standing clips go by the time itself, as the game's do (0x439390).
      let moved = false;
      for (let k = frames; k > 0; k--) moved = map.animate(game.dt) || moved;
      const stood = ms > 0 ? (crowd.current?.animate(ms) ?? false) : false;
      if (moved || stood) stage.draw();
    };
    frame = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(frame);
      map.rest();
      if (crowd.current?.rest()) stage.draw();
    };
  }, [handle, map, crowd, on, rate]);
  return said;
}
