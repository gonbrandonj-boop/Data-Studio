// The rules of what stands at the stage's lower left and right edge (Direction D v31: the axes that follow the
// camera, the turntable, the keys that move the camera, the tools put out of sight). Nothing here touches the page:
// StageNav.tsx draws with them.

type V3 = [number, number, number];

/** Where an axis ends in the axes' 64 by 64 picture, from how the camera sees it (`[right, up, towards the eye]`):
 *  22 out from the middle; one that points away from the eye is drawn fainter. */
export const axisAt = (v: V3): { x: number; y: number; away: boolean } => ({ x: 32 + 22 * v[0], y: 32 - 22 * v[1], away: v[2] < -0.18 });

/** Which of the axes is drawn first and which last: the furthest from the eye first, so the nearest lies over the
 *  others (ties keep X, Y, Z). */
export const backToFront = (axes: V3[]): number[] => axes.map((_, i) => i).sort((a, b) => axes[a]![2] - axes[b]![2] || a - b);

/** The three axes in the order they are first drawn, each with its letter and colour (the reference's own). */
export const AXIS_MARKS: [string, string][] = [["X", "#ff8f88"], ["Y", "#90d89e"], ["Z", "#7ebaff"]];

/** The turntable's range, in degrees from where a fit puts the model, and the step it snaps to. */
export const TURN = { least: -180, most: 180, snap: 15, page: 90 } as const;
const within = (degrees: number): number => Math.min(TURN.most, Math.max(TURN.least, degrees));

/** Radians as whole degrees of the turntable, and back. */
export const degreesOf = (radians: number): number => within(Math.round((radians * 180) / Math.PI));
export const radiansOf = (degrees: number): number => (degrees * Math.PI) / 180;

/** The angle under the pointer at `x` on a scale that starts at `left` and is `width` wide: its middle is 0, its ends
 *  -180 and 180; whole degrees, or every 15th with `snap`. */
export function turnAt(x: number, left: number, width: number, snap: boolean): number {
  if (!(width > 0) || !Number.isFinite(x)) return 0;
  const step = snap ? TURN.snap : 1;
  return within(Math.round((360 * ((x - left) / width - 0.5)) / step) * step);
}

/** The angle a key of the turntable's scale leads to from `now`: the arrows a degree (15 with `snap`), Home back to
 *  0, Page Up and Page Down a quarter turn; null: not one of its keys. */
export function turnKey(key: string, snap: boolean, now: number): number | null {
  const step = snap ? TURN.snap : 1;
  switch (key) {
    case "ArrowRight": case "ArrowUp": return within(now + step);
    case "ArrowLeft": case "ArrowDown": return within(now - step);
    case "Home": return 0;
    case "PageUp": return within(now + TURN.page);
    case "PageDown": return within(now - TURN.page);
    default: return null;
  }
}

/** The scale's marks: one every 5 degrees, longer every 15, and a number at each quarter turn. `at`: how far along
 *  the scale, 0 to 1. */
export const TURN_MARKS: { at: number; long: boolean; says: string | null }[] = Array.from({ length: 73 }, (_, i) => {
  const degrees = TURN.least + i * 5;
  return { at: i / 72, long: degrees % 15 === 0, says: degrees % 90 === 0 ? String(degrees) : null };
});

/** What a key does to the camera or the tools while the stage itself has the keyboard, beside the stage's own keys
 *  (stageDisplay.ts `stageKey`): the arrows go round the model (as a drag does: right turns it to the right, up
 *  lowers the camera), with Shift they slide the picture; R opens the turntable and H puts the tools out of sight. */
export type NavKey = { kind: "nudge"; yaw: number; pitch: number; pan: boolean } | { kind: "turntable" } | { kind: "hide" } | { kind: "tool"; tool: StageTool };
/** The inspection tools that take the stage's presses, one at a time, and their keys. */
export type StageTool = "lens" | "probe" | "ruler";
const TOOL_KEYS: Record<string, StageTool> = { z: "lens", p: "probe", m: "ruler" };
const ROUND = 0.15, SLIDE = 0.04;
export function navKey(key: string, shift: boolean): NavKey | null {
  const by = shift ? SLIDE : ROUND;
  switch (key) {
    case "ArrowRight": return { kind: "nudge", yaw: by, pitch: 0, pan: shift };
    case "ArrowLeft": return { kind: "nudge", yaw: -by, pitch: 0, pan: shift };
    case "ArrowUp": return { kind: "nudge", yaw: 0, pitch: -by, pan: shift };
    case "ArrowDown": return { kind: "nudge", yaw: 0, pitch: by, pan: shift };
    default: break;
  }
  if (shift) return null; // the letters are plain keys
  const letter = key.toLowerCase();
  const tool = Object.hasOwn(TOOL_KEYS, letter) ? TOOL_KEYS[letter] : undefined;
  return letter === "r" ? { kind: "turntable" } : letter === "h" ? { kind: "hide" } : tool ? { kind: "tool", tool } : null;
}
