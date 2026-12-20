// The game view's page side, what can be said without a page: the game's camera, the 3D box in device pixels, why Game
// cannot run, which events are of the start shown, calls that never queue up, the order the tool hears them in after a
// start, the game's look at first, the names of what the pointer is on, when the map page's edits go to the game, how a
// reload shows, and the words of Settings and of a picture not saved.

import { isCommandError, type GameViewCounters, type GameViewEdits, type GameViewFileView, type GameViewHit, type GameViewLook, type GameViewRect, type GameViewState } from "../../lib/api.ts";
import { ACTOR_LIST } from "./actorPick.ts";

type V3 = { x: number; y: number; z: number };
type Triple = [number, number, number];

/** The largest picture the view tool makes (view protocol `size`). */
const LARGEST = 8192;

/** The studio's camera as the game takes it: z turned back (MapStage) and a point 10 steps ahead to look at; null for a
 *  place or way that is not finite, which is never sent. */
/** The vertical field of view of the game's picture (studio-worldview `FOV_Y`), in degrees: the studio's overlays use it too, so
 *  they lie on the picture. */
export const VIEW_FOV = 60;

export function toGameCamera(position: V3, direction: V3): { eye: Triple; target: Triple } | null {
  const eye: Triple = [position.x, position.y, -position.z];
  const camera = { eye, target: [eye[0] + 10 * direction.x, eye[1] + 10 * direction.y, eye[2] - 10 * direction.z] as Triple };
  return [...camera.eye, ...camera.target].every(Number.isFinite) ? camera : null;
}

/** Where a start opens: where the camera's view meets the ground (y 0), else the camera's own x and z when it looks
 *  level or up, each kept in [0, side] (the game refuses a centre outside the field). */
export function startPoint(camera: { eye: Triple; target: Triple }, side: number): [number, number] {
  const [ex, ey, ez] = camera.eye, [dx, dy, dz] = camera.target.map((v, i) => v - camera.eye[i]!) as Triple;
  const t = ey > 0 && dy < 0 ? -ey / dy : 0;
  const inside = (v: number) => Math.min(side, Math.max(0, v));
  return [inside(ex + t * dx), inside(ez + t * dz)];
}

/** The box's place and size in whole device pixels; null under one pixel wide or high, so a size of 0 is never sent. */
export function deviceRect(r: { left: number; top: number; width: number; height: number }, dpr: number): GameViewRect | null {
  if (!(r.width * dpr >= 1 && r.height * dpr >= 1)) return null;
  const size = (n: number) => Math.min(LARGEST, Math.round(n * dpr));
  return { x: Math.round(r.left * dpr), y: Math.round(r.top * dpr), width: size(r.width), height: size(r.height) };
}

/** Why Game cannot run here; null: it can. `build`: the studio's own 3D view's, null when it did not answer. */
export const gameViewBlocked = (build: string | null): string | null => (build === null ? "The 3D view did not start on this PC: the Output panel says why." : null);

/** What `game_view_file` answered the old-client page: the file's map and note, or why the game draws none of it; null
 *  while it is asked. */
export type GameFileAnswer = GameViewFileView | { why: string } | null;

/** Why Game cannot run on an old client's world file: the file's own reason first (`game_view_file`'s
 *  words), then the tool's; null: it can, or it is not known yet (the start then refuses in words itself). */
export const fileBlocked = (file: GameFileAnswer, tool: string | null): string | null => (file && "why" in file ? file.why : tool);

/** What the page says beside the game's picture once the start answered (`draws`; null: Game off or not
 *  answered), in the backend's words: the game draws the client as it holds it, not the change list's copies;
 *  beside a tool that draws the page's edits, the change list's other changes, which it does not. */
export const fileNote = (file: GameFileAnswer, draws: boolean | null): string | null =>
  draws === null || !file || !("map" in file) ? null : draws ? file.drawn : file.note;

/** No edits, so the game draws the file as the studio reads it now (the change list's copy, else the
 *  client's own). */
export const NO_EDITS: GameViewEdits = { base: null, ops: [] };

/** The tab's edit list as the game is sent it: as the 3D view's moves send it to Save's check (useMove3D); none once it
 *  began on another reading than `read`, or when it holds none. */
export const gameEdits = (d: GameViewEdits, read: string): GameViewEdits =>
  d.ops.length && (d.base ?? read) === read ? { base: d.base ?? read, ops: d.ops } : NO_EDITS;

/** How long the page's edits wait with no newer change before they go to the game. */
export const EDITS_SETTLE = 400;

/** What decides whether the page's edits go: Game; the page's start once answered (`tool`) and the newest start of any
 *  page answered (`newest`); whether its tool draws edits; its first frame came and it did not stop (`framed`); the edits,
 *  and those the tool was sent (JSON). */
export interface EditsNow { game: boolean; tool: number | null; newest: number; draws: boolean | null; framed: boolean; edits: GameViewEdits | undefined; sent: string }

/** Whether the page's edits go to the tool now: Game on, the page's start answered by a tool that draws them and
 *  still the tool's, its first frame there and not stopped (a save of the client stops it first), and edits other
 *  than those it was sent. A reload before the start's first frame would make the tool skip it, and its `ready` would never
 *  come. */
export const sendsEdits = (s: EditsNow): s is EditsNow & { edits: GameViewEdits } =>
  s.game && s.tool !== null && s.tool === s.newest && s.draws === true && s.framed && s.edits !== undefined && JSON.stringify(s.edits) !== s.sent;

/** Whether a reload that waited for the one before it still goes: Game on, and the page's start is still the tool's (a gone
 *  page's is null). */
export const queuedGoes = (n: { game: boolean; tool: number | null }, start: number): boolean => n.game && n.tool === start;

/** `go` with the page's edits `EDITS_SETTLE` after the last call, if `sendsEdits` says so then. */
export function editsAfter(now: () => EditsNow, go: (edits: GameViewEdits) => void): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const s = now();
      if (sendsEdits(s)) go(s.edits);
    }, EDITS_SETTLE);
  };
}

/** Why the game does not show the page's edits: its start's refusal or a reload's, in words. */
export interface EditsRefused { at: "start" | "reload"; words: string }

/** The backend's words for an older view tool (game_view/service.rs `OLD_TOOL`). */
export const OLD_TOOL = "This view tool draws the client as saved, without your edits: update the view tool to see them.";

/** What the page says of its edits in the game once the start answered (`draws`): why the game shows the map as saved
 *  or before the last edits; that an older tool draws none of the `ops` edits. */
export function editsNote(draws: boolean | null, ops: number, refused: EditsRefused | null): string | null {
  if (draws === null) return null;
  if (refused?.words === OLD_TOOL) return OLD_TOOL;
  if (refused) return `The game shows the map ${refused.at === "start" ? "as saved, without your edits" : "before your last edits"}: ${refused.words}`;
  return draws || !ops ? null : OLD_TOOL;
}

/** Whether a reload of the page's map is under way after the event `e`: from its `updating` to its first frame
 *  (`ready`). `reload`: the revision of the page's last one sent; null when none, or it was refused. */
export const reloadHeard = (updating: boolean, reload: number | null, e: GameViewState): boolean =>
  reload !== null && e.revision === reload ? e.state === "updating" : updating;

/** `seen` as the box shows it during a reload: the studio's picture, with "Updating the game view…" (GameViewWords). */
export const withReload = (seen: Seen | null, updating: boolean): Seen | null =>
  seen && updating && seen.state === "ready" ? { ...seen, state: "updating" } : seen;

/** How long to wait before asking the file's answer again: its client was being saved ("conflict"), which ends; null for an answer that stays. */
export const askAgainIn = (e: unknown): number | null => (isCommandError(e) && e.code === "conflict" ? 2000 : null);

/** A press that moves further than this, in pixels, is no click (useDrag's, also the old-client page's). */
export const STILL = 4;
/** A click at `up` after a press at `down` that did not drag. */
export const still = (down: { x: number; y: number }, up: { clientX: number; clientY: number }): boolean =>
  Math.hypot(up.clientX - down.x, up.clientY - down.y) <= STILL;

/** Why [Save picture] is greyed until the game's picture is shown. */
export const NOT_SHOWN = "The game's picture is not shown yet";

/** A map problem of the studio's own covers the 3D box only while Studio is chosen. With Game chosen it is a notice: the
 *  game's picture shows through the page, and once the tool stopped, its alert with Start again and Studio view
 *  shows. */
export const problemCovers = (seen: Seen | null): boolean => seen === null;

/** With no map of the studio's own, the field the game view shows, `side` steps wide (the page's own size of the map), in
 *  three.js's space (z turned): what From above and the first look frame. null for no size. */
export function fieldBounds(side: number): { min: Triple; max: Triple } | null {
  return side > 0 && Number.isFinite(side) ? { min: [0, 0, -side], max: [side, 0, 0] } : null;
}

/** A picture not saved: said once, where to when the path is known, and why. */
export const notSaved = (path: string | null, why: string): string => `The picture was not saved${path ? ` to ${path}` : ""}: ${why}`;

/** What the box says of the game view: the start it shows (`revision`, the page's own count of starts), whether that start
 *  has answered, and how it is; and what the tool last measured of that start's picture (`counters`; absent until it
 *  says so, and once it stopped). */
export interface Seen { revision: number; answered: boolean; state: GameViewState["state"]; reason: string | null; counters?: GameViewCounters }

/** `seen` after the event `e`. `starting`, `ready` and `updating` name their start's revision: another's is not this one's. A
 *  `stopped` names none, so it counts only once this start has answered: a tool that ended before it may say so late,
 *  and this start's own failure is its answer. Only a new start leaves `stopped`, and its first reason stays;
 *  but a `starting` of this start's revision after it is the retry of a start whose world the tool refused (edits::start),
 *  whose first tool's `stopped` came after the answer (Tauri does not order the two). */
export function heard(seen: Seen, e: GameViewState): Seen {
  // The tool's counters are no news of a start: they are kept beside this start's state when they are of its picture,
  // and change nothing else. A tool that stopped draws nothing, so its last counters go with it.
  if (e.counters) return e.counters.start === seen.revision && seen.state !== "stopped" ? { ...seen, counters: e.counters } : seen;
  if (seen.state === "stopped") return e.state === "starting" && e.revision === seen.revision ? { ...seen, state: "starting", reason: null } : seen;
  if (e.state === "stopped") return seen.answered ? { revision: seen.revision, answered: seen.answered, state: "stopped", reason: e.reason ?? null } : seen;
  return e.revision === seen.revision ? { ...seen, state: e.state, reason: null } : seen;
}

/** `send` with at most one call under way: values given meanwhile wait, and only the newest of them goes when it returns. A
 *  slow tool (its calls wait for each other, an `open` up to 30 s) so never has a queue. `send` reports its own failures.
 *  Each value's promise settles once its call, or the newer one sent in its place, returned. */
export function newest<T>(send: (value: T) => Promise<unknown>): (value: T) => Promise<void> {
  let busy = false, waiting: { value: T; done: (() => void)[] } | null = null;
  const go = (value: T, done: (() => void)[]) => {
    busy = true;
    void Promise.resolve()
      .then(() => send(value))
      .catch(() => undefined)
      .finally(() => {
        busy = false;
        done.forEach((f) => f());
        const next = waiting;
        waiting = null;
        if (next) go(next.value, next.done);
      });
  };
  return (value) =>
    new Promise<void>((done) => {
      if (busy) waiting = { value, done: [...(waiting?.done ?? []), done] };
      else go(value, [done]);
    });
}

/** After a start answered, and on Game on again over a running tool: the camera, then the look, each answered, then
 *  `show` and the box's place (whose `size` brings a start's first frames), so the hole never opens on a picture away from
 *  the studio camera. */
export async function follow(to: { camera: () => Promise<unknown>; look: () => Promise<unknown>; show: () => void; place: () => void }): Promise<void> {
  await to.camera();
  await to.look();
  to.show();
  to.place();
}

/** `f` at most once in `ms`: the first call at once, the last of those that came within the window at its end. */
export function throttle<T>(ms: number, f: (t: T) => void): (t: T) => void {
  let last = -Infinity, timer: ReturnType<typeof setTimeout> | null = null, latest: T;
  return (t) => {
    latest = t;
    if (timer !== null) return;
    const wait = last + ms - Date.now();
    if (wait <= 0) {
      last = Date.now();
      return f(t);
    }
    timer = setTimeout(() => {
      timer = null;
      last = Date.now();
      f(latest);
    }, wait);
  };
}

/** The game's look when Game is turned on: its own light, the whole map in view. */
export const DEFAULT_LOOK: GameViewLook = { lighting: "original", minute: null, season: "none", snow: false, as_players: false };

/** The row of a map's environment objects, which no list row placed (`NoRow`). */
export const NO_ROW = 0xffffffff;

/** "building" -> "Building". */
export const kindName = (kind: string) => kind.charAt(0).toUpperCase() + kind.slice(1);

/** "Building 12: house_02.SMOD": what the pointer is on in the game's picture; "" for nothing. A monster or NPC (list
 *  255) with its row `at` when the newest list knows it ("NPC row 3", "Monster 2 of monster area 4"). */
export function hoverLabel(hit: GameViewHit | null, at?: { row: number; k: number } | null): string {
  if (!hit) return "";
  if (hit.list === ACTOR_LIST) {
    const npc = hit.kind === "npc", what = npc ? "NPC" : kindName(hit.kind);
    return `${!at ? what : npc ? `NPC row ${at.row}` : `${what} ${at.k} of monster area ${at.row}`}: ${hit.model}`;
  }
  return `${kindName(hit.kind)}${hit.row === NO_ROW ? "" : ` ${hit.row}`}: ${hit.model}`;
}

/** The pixel of the picture (placed at `rect`, device pixels) a pointer at `clientX`, `clientY` (CSS pixels) is on; null
 *  outside it. */
export function picturePixel(rect: GameViewRect, clientX: number, clientY: number, dpr: number): { x: number; y: number } | null {
  const x = Math.floor(clientX * dpr) - rect.x, y = Math.floor(clientY * dpr) - rect.y;
  return x >= 0 && y >= 0 && x < rect.width && y < rect.height ? { x, y } : null;
}

/** How long the pointer rests on a placement before its outline shows, in ms: a pointer passing by draws nothing. */
export const OUTLINE_REST = 120;

/** Whether the game's picture may name and outline what is under the pointer: not while a button is down or a gesture
 *  (a drag, a move, turn or size handle, a drawing tool) holds the pointer, and not over a server thing or a client place,
 *  whose own picks win there. */
export const gameHovers = (s: { buttons: number; gesture: boolean; studio: boolean }): boolean => s.buttons === 0 && !s.gesture && !s.studio;

/** The edges of a box given by its 8 corners (bit 0: high x, bit 1: high y, bit 2: high z): each pair one bit apart. */
export const BOX_EDGES: [number, number][] = [0, 1, 2, 3, 4, 5, 6, 7].flatMap((i) => [1, 2, 4].filter((bit) => !(i & bit)).map((bit): [number, number] => [i, i | bit]));

/** The hovered placement's outline, as line ends in three.js's space (z turned, as MapStage): its own box as placed, once
 *  the pointer `rested`; none from a tool that sends no box or a box that is not 8 finite corners. */
export function outlineOf(hit: GameViewHit | null, rested: boolean): number[] | null {
  const c = rested ? hit?.corners : undefined;
  if (!c || c.length !== 8 || !c.every((p) => Array.isArray(p) && p.length === 3 && p.every(Number.isFinite))) return null;
  return BOX_EDGES.flatMap(([a, b]) => [c[a]!, c[b]!].flatMap(([x, y, z]) => [x, y, -z]));
}
