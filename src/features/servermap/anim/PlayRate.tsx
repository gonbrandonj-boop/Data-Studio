// Beside "Play animations" in the map page's list: the frames a second the game is taken to draw. A moving building and
// a vertex model step on a drawn frame, in the game as here, so how fast they move depends on it (frames.ts
// `GameFrames`); the standing clips of monsters and NPCs go by the time itself and are the same at either.

import type { GameRate } from "./frames";

const WHY = "A moving building or a vertex model takes one step on a drawn frame, once the frames' whole milliseconds reach its file's. At 60 frames a second a 33 ms motion steps 20 times a second; at 30 it steps 30 times. The game has no frame rate of its own: choose the one the players see";

export function PlayRate({ rate, set }: { rate: GameRate; set: (rate: GameRate) => void }) {
  return (
    <label className="flex items-center gap-2 px-2 pb-1 text-2xs text-text-2" title={WHY}>
      <span className="shrink-0">Played</span>
      <select aria-label="Played at: the frames a second of the animations" className="h-6 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-2 px-1.5 text-2xs text-text-0 focus:border-gold/70 focus:outline-none" value={rate} onChange={(e) => set(e.target.value === "30" ? 30 : 60)}>
        <option value={60}>As the game at 60 frames a second</option>
        <option value={30}>As at 30 frames a second</option>
      </select>
    </label>
  );
}
