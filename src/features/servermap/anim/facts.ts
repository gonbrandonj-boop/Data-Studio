// What of the map page's playing pictures Episode 6's game code proves (each with where), and what is the studio's own
// approximation; and the words for what moves on a map. Pure: the tests run it. The rules themselves are in
// FORMAT_SPEC.md ("`.mani` motion", "`.vani` and `.ani` playback").

import type { Fact } from "../../effectInspect/inspect.ts";
import { MOST_POSES } from "./frames.ts";

export const MOTION_FACTS: { verified: Fact[]; approximate: Fact[] } = {
  verified: [
    { what: "A moving building's motion file, value by value, from Entity\\MAni", by: "the game's loader, 0x5D3030; its folder is the text data/entity/mani in Game.exe" },
    { what: "How a motion starts: the move's speed and the swing's step are the file's, every angle and wait is 0", by: "0x5CC690" },
    { what: "One step once the frames' milliseconds reach the file's interval; what is over is dropped", by: "0x5CCF80" },
    { what: "A swing turns back at its limit and waits; a spin and an orbit begin again at 360; a move goes to and fro, faster by its factor", by: "0x5CD023, 0x5CD073, 0x5CD0A9, 0x5CD1A9" },
    { what: "The turn: swing, then spin, about the model's own origin; the orbit and the move shift where it stands", by: "0x5CC800, with the rotation of 0x5FD0E0 and 0x5FCFD0" },
    { what: "A vertex model (lists 4 and 5) goes on one frame once the milliseconds reach its file's; nothing is shown between two frames", by: "0x5CF760 and 0x5CF5F0; the file's loader, 0x5D4E70" },
    { what: "A standing monster or NPC plays its standing clip (slot 6) again and again, 30 frames a second", by: "0x43AC3A, the table at 0x4396B8, 0x439390" },
    { what: "A step is taken on a drawn frame, which counts its whole milliseconds: 16 at 60 frames a second, 33 at 30. So a 33 ms motion steps 20 times a second at 60 frames and 30 times at 30", by: "0x454FB7 to 0x454FD3" },
  ],
  approximate: [
    { what: "The frames a second the game draws", by: "no frame cap was found in the game's code: chosen beside the switch, 60 unless set, and counted out of the page's own time" },
    { what: "Every copy of a vertex model shows the same frame", by: "the game counts each copy alone, and only the ones it finds near the camera (0x5CDE30)" },
    { what: "All who share a look stand in the same pose, with no blend into the clip and no other clip now and then", by: "the game keeps each creature's own time, blends for a sixth of a second (0x438760), and after 5 seconds standing plays slot 8 half the time (0x4395FB)" },
    { what: "A creature's turns between two keys are blended on a sphere", by: "the game's sampler is 0x584D80: its moves go straight from key to key (read), its blend of turns was not read" },
    { what: `A standing clip of more than ${MOST_POSES} frames shows every second or third frame`, by: `the studio keeps at most ${MOST_POSES} poses of a look` },
    { what: "Standing clips play at 30 frames a second for everyone", by: "the game plays 15 to 45 by a byte of the creature whose source was not found" },
    { what: "A vertex model and a creature are picked by their first frame", by: "the studio's own; a moving building is picked where it is now" },
    { what: "The Game picture draws no moving buildings and stands its monsters and NPCs in one pose", by: "the studio's own renderer does not play them yet" },
    { what: "Episodes 4, 5 and 8", by: "only Episode 6's game was read; the other clients' files are played by the same rules" },
  ],
};

/** What moves on a map now: the MANI rows the picture draws (of all the map has: the others are hidden, or name no
 *  building or motion that reads, or are given no place by their motion), the vertex-frame files that play,
 *  the looks whose standing clip is kept, and the looks left still because a map keeps only so many poses. */
export interface MotionSaid {
  buildings: number;
  named: number;
  /** Of those not drawn, the rows whose motion or building is being read now. */
  reading: number;
  vertex: number;
  clips: number;
  left: number;
  /** The standing clips that did not read, each with why (crowd.ts). */
  failed: readonly string[];
}

const count = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** Whether what moves is played now: the switch, and the picture. The game's own picture plays none of it yet, whatever
 *  the switch says (useMapMotion.ts), and the words must not say it plays. */
export const motionState = (on: boolean, game: boolean): string => (game ? "Not played in the Game picture" : on ? "Playing" : "Standing still");

/** "2 being read, 1 not drawn": the MANI rows the picture does not hold, those still being read told apart. */
function notDrawn(m: MotionSaid): string {
  const reading = Math.min(m.reading, m.named - m.buildings), rest = m.named - m.buildings - reading, n = (k: number) => k.toLocaleString("en-US");
  return [reading > 0 && `${n(reading)} being read`, rest > 0 && `${n(rest)} not drawn`].filter(Boolean).join(", ");
}

/** "3 moving buildings, 2 vertex models, 14 standing clips"; "nothing on this map moves" for none. */
export function motionWords(m: MotionSaid): string {
  const parts = [
    m.named > 0 && (m.buildings === m.named ? count(m.buildings, "moving building") : `${m.buildings.toLocaleString("en-US")} of ${count(m.named, "moving building")} (${notDrawn(m)})`),
    m.vertex > 0 && count(m.vertex, "vertex model"),
    m.clips > 0 && count(m.clips, "standing clip"),
    m.left > 0 && `${count(m.left, "look")} left still`,
    m.failed.length > 0 && `${count(m.failed.length, "standing clip")} not read`,
  ].filter(Boolean);
  return parts.length ? parts.join(", ") : "nothing on this map moves";
}
