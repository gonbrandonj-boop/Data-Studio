// The terrain tools on a field's 3D view (the map tab's and the .wld page's): a stroke of a brush shapes or paints the
// ground drawn at once and is kept as one edit of the client's map when it ends (Undo takes it back); a brush can be
// laid along a curve through clicked points, as one edit too; two clicks measure the ground between them; roads and
// rivers are lines drawn point by point and kept as their own layer; a rule fills a painted area with places of one model. The ground drawn is the client's with
// every ground edit of the tab, as the Rust side applies them (groundApi.edited), so it never differs from what Save
// writes. The left button belongs to the tool while one is chosen; the camera keeps the right and middle buttons.

import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import * as THREE from "three";
import { ndcAt } from "../splitViews.ts";
import { api, errorMessage } from "../../../lib/api";
import { coverApi } from "../../../lib/legacy/coverApi.ts";
import { groundApi, isGround, latestLayers, type GroundOp, type GroundSpot, type LineOp, type RuleOp } from "../../../lib/legacy/groundApi";
import type { MapDraft } from "../../../lib/legacy/mapEditApi";
import { useKept } from "../../../lib/useKept";
import { useApp } from "../../../stores/app";
import type { GameStage } from "../../gameview/useGameView";
import { CELL } from "../place.ts";
import { joined, paintDab, paintOp, ramp, strokeOp, type Box, type Brush, type Field, type Tool } from "./brush";
import { alphasIn, baked, beginCover, coverDab, coverFill, coverOps, dropCover, gateOf, gridKept, MOST_ALPHAS, nameSlot, tilesWith, topSlot, type CoverBrush, type CoverStroke } from "./cover";
import { takeGround, type GroundView } from "./live";
import { measured, slopeAt, type Measured } from "./measure";
import { areaPoints, COLOURS, outlinePoints, overlay, pathPoints, spotPoints } from "./overlay";
import { alongLine, curvedPoints, pathOf, type AlongKind, type AlongRule, type Facing, type LineKind, type Side } from "./along";
import { clearOf, erased, MOST_PLACES, scatter, sharesOf } from "./scatter";
import { alongSpline, sculptDab, splinePath, tilt, type Dabbed, type More } from "./sculpt";
import { outline, type Mask, type ShapeKind } from "./shape";

/** How near, in game units, a click must come to a line's point or a rule's place to take it. */
const NEAR = 3;

export interface TerrainSettings {
  size: number;
  strength: number;
  slot: number;
  follow: boolean;
  width: number;
  depth: number;
  lineSlot: number | null;
  list: string;
  model: string;
  density: number;
  spacing: number;
  /** The brush's shape, a rectangle's length for a width of 1, and the degrees it is turned. */
  shape: ShapeKind;
  aspect: number;
  turn: number;
  /** How much of the way to its edge the brush falls off over, 0 (a hard edge) to 1. */
  falloff: number;
  /** The height the exact-height brush sets, in the game's units. */
  height: number;
  /** A terrace's step, a noise's feature size and seed, the steepest slope erosion leaves, the slope brush's angle. */
  step: number;
  scale: number;
  seed: number;
  talus: number;
  angle: number;
  /** The brush laid along a curve. */
  along: Dabbed;
  /** What the paint tool does: paints, erases or smooths the chosen slot's coverage texture, or sets the map's slot
   *  grid (the only way where the client has no coverage file for the slot). */
  paintAs: "paint" | "erase" | "smooth" | "grid";
  /** The alpha a paint brings the coverage to at the brush's middle, and the share an erase takes away, 0 to 1. */
  opacity: number;
  /** A paint also takes the slots drawn above away by as much, so it shows. */
  above: boolean;
  /** The slots not drawn in the 3D view, and those no stroke changes. */
  hidden: boolean[];
  locked: boolean[];
  /** The 3D view shows the chosen slot's coverage in place of the ground; the ground is also shaded by its shape. */
  seeCover: boolean;
  shade: boolean;
  /** The paint goes only where the ground's slope (degrees) and its height are within these. */
  bySlope: boolean;
  slopeLow: number;
  slopeHigh: number;
  byHeight: boolean;
  heightLow: number;
  heightHigh: number;
  /** The foliage tool. The other models of the group a new rule places, each with its placement list and weight, and
   *  the weight of the rule's first model; the seed a rule is run with; the steepest slope (degrees) and the heights a
   *  rule's places stand on; how far a rule keeps clear of what stands on the map; what a drag does. */
  group: { list: string; model: string; weight: number }[];
  weight: number;
  ruleSeed: number;
  ruleSlope: boolean;
  ruleSteepest: number;
  ruleHeight: boolean;
  ruleLow: number;
  ruleHigh: number;
  keepClear: boolean;
  clearBy: number;
  scatterAs: "area" | "erase";
  /** The Road tool. The kind of line laid next (its name, and what its button set), and whether a line is the curve
   *  through the points clicked. */
  lineKind: LineKind;
  curved: boolean;
  /** Models along a line (along.ts): the kind (the rule's name, and what its button set), the units between two, the
   *  side and how far from the line, how each is turned and by how many degrees more, a level deck, the units above
   *  the ground or the deck, the units moved at random, a place at the very end, and a group's models in turn. */
  alongKind: AlongKind;
  alongStep: number;
  alongSide: Side;
  alongOffset: number;
  alongFacing: Facing;
  alongTurn: number;
  alongLevel: boolean;
  alongLift: number;
  alongJitter: number;
  alongEnds: boolean;
  alongInTurn: boolean;
}
const FIRST: TerrainSettings = {
  size: 8, strength: 0.5, slot: 0, follow: true, width: 6, depth: 0, lineSlot: null, list: "place2", model: "", density: 4, spacing: 4,
  shape: "circle", aspect: 2, turn: 0, falloff: 1, height: 0, step: 4, scale: 16, seed: 1, talus: 30, angle: 15, along: "flatten",
  paintAs: "paint", opacity: 1, above: true, hidden: [], locked: [], seeCover: false, shade: false,
  bySlope: false, slopeLow: 0, slopeHigh: 25, byHeight: false, heightLow: 0, heightHigh: 50,
  group: [], weight: 1, ruleSeed: 1, ruleSlope: false, ruleSteepest: 30, ruleHeight: false, ruleLow: 0, ruleHigh: 100, keepClear: false, clearBy: 1, scatterAs: "area",
  lineKind: "road", curved: false,
  alongKind: "fence", alongStep: 4, alongSide: "middle", alongOffset: 0, alongFacing: "along", alongTurn: 0, alongLevel: false, alongLift: 0, alongJitter: 0, alongEnds: true, alongInTurn: false,
};
/** The most points a line holds (map_edit_ground.rs `MOST_POINTS`). */
const MOST_POINTS = 256;
/** The most models a rule places (the Rust side holds it to the same). */
export const MOST_MODELS = 16;
/** The brushes that shape the ground: while one is chosen the ground is shaded by its shape, as its light is baked. */
const SHAPING: readonly (Tool | null)[] = ["raise", "lower", "smooth", "flatten", "level", "plateau", "terrace", "noise", "erode", "ramp", "slope", "spline"];

/** What the coverage brush does, as the settings say. */
const coverBrushOf = (c: TerrainSettings, floor: GroundView["floor"]): CoverBrush => ({
  slot: c.slot, mode: c.paintAs === "grid" ? "paint" : c.paintAs, opacity: c.opacity, above: c.above, locked: c.locked,
  gate: gateOf(floor, c.bySlope ? [c.slopeLow, c.slopeHigh] : null, c.byHeight ? [c.heightLow, c.heightHigh] : null),
});
/** Whether the paint tool paints the coverage: the field has it, the slot has a file on a tile, and the grid is not asked for. */
export const paintsCover = (c: Pick<TerrainSettings, "paintAs" | "slot">, v: GroundView | null) => !!v?.cover && c.paintAs !== "grid" && tilesWith(v.cover.field, c.slot) > 0;

/** The brushes a drag dabs along its way. */
const DABBED: readonly Tool[] = ["raise", "lower", "smooth", "flatten", "level", "plateau", "terrace", "noise", "erode"];
const isDabbed = (tool: Tool | null): tool is Dabbed => tool !== null && DABBED.includes(tool);
/** The tools that take points one click at a time. */
const pointed = (tool: Tool | null) => tool === "road" || tool === "spline";

/** The mask picked for the mask brush, by name: kept while the studio runs. */
let pickedMask: { name: string; mask: Mask } | null = null;

/** The painted areas of the rules, by map (and the file as read) and rule: kept while the studio runs, so a rule can be run again. */
const areas = new Map<string, Uint8Array>();

export interface TerrainProps {
  /** The ground drawn, which the tools change in place. */
  ground: GroundView | null;
  handle: RefObject<GameStage | null>;
  canvas: () => HTMLCanvasElement | null | undefined;
  archiveId: number;
  entry: number;
  /** The SHA-256 of the client's file as read. */
  read: string;
  draft: MapDraft | null;
  /** Applies one more change of the tab's edit list (useMove3D's `edit`). */
  edit: (next: (d: MapDraft) => MapDraft, about: string) => Promise<unknown>;
  deselect: () => void;
  /** The panel is open: the slots hidden and the coverage view are shown only then. */
  active: boolean;
  /** The ground's arrays were read again with the tab's edits: what the page draws standing on it stands on it anew. */
  onGround?: () => void;
  /** Why no stroke is taken now, in words (another tool's plan is drawn on the ground: a stroke would be measured from
   *  ground that is not the map's); null when strokes are taken. */
  held?: string | null;
}

/** Where the pointer's ray meets the ground, in the game's space; null when it does not. */
function groundHit(camera: THREE.Camera, canvas: HTMLCanvasElement, at: { clientX: number; clientY: number }, floor: (x: number, z: number) => number | null) {
  const ndc = ndcAt(canvas, at), caster = new THREE.Raycaster();
  if (!ndc) return null; // on a look-only view
  camera.updateMatrixWorld();
  caster.setFromCamera(new THREE.Vector2(...ndc), camera);
  const o = caster.ray.origin, d = caster.ray.direction;
  const above = (t: number) => {
    const y = floor(o.x + d.x * t, -(o.z + d.z * t));
    return y === null ? null : o.y + d.y * t - y;
  };
  // Steps grow with the distance and the height above the ground (a few hundred floor reads at most), then halved back.
  let was = 0;
  for (let t = 0; t < 40000; ) {
    const h = above(t);
    if (h !== null && h <= 0) {
      let [lo, hi] = [was, t];
      for (let i = 0; i < 20; i++) [lo, hi] = (above((lo + hi) / 2) ?? 1) > 0 ? [(lo + hi) / 2, hi] : [lo, (lo + hi) / 2];
      return { x: o.x + d.x * hi, z: -(o.z + d.z * hi), y: o.y + d.y * hi };
    }
    if (h !== null) was = t;
    t += Math.max(2, t / 50, (h ?? 0) * 0.4);
  }
  return null;
}

/** The chosen slot's coverage at game (x, z), and whether the game draws the slot in that patch. */
function alphaAt(cover: NonNullable<GroundView["cover"]>, slot: number, x: number, z: number): { alpha: number | null; drawn: boolean } {
  const f = cover.field, u = 1024 / f.side, tx = Math.floor(x / u), tz = Math.floor(z / u), most = f.n * f.side;
  if (tx < 0 || tz < 0 || tx >= most || tz >= most) return { alpha: null, drawn: false };
  const plane = f.planes[(Math.floor(tz / f.side) * f.n + Math.floor(tx / f.side)) * 8 + slot];
  const d = cover.drawn, patch = Math.min(d.across - 1, Math.floor(z / 32)) * d.across + Math.min(d.across - 1, Math.floor(x / 32));
  return { alpha: plane ? plane[((tz % f.side) * f.side + (tx % f.side)) * 4 + 3]! : null, drawn: (d.all[patch]! & (1 << slot)) !== 0 };
}

/** The stroke under way. */
type Stroke =
  | { kind: "sculpt"; before: Float32Array; box: Box | null; level: number; last: [number, number]; ramp: [number, number, number] | null; anchor: [number, number, number]; dir: [number, number] | null }
  | { kind: "paint"; before: Uint8Array; box: Box | null; last: [number, number]; gate: CoverBrush["gate"] }
  | { kind: "cover"; st: CoverStroke; grid: Uint8Array; brush: CoverBrush; last: [number, number] }
  | { kind: "area"; area: Uint8Array; before: Uint8Array; erase: boolean; last: [number, number] }
  | { kind: "erase"; rules: Map<string, RuleOp>; last: [number, number] }
  | { kind: "point"; line: LineOp; at: number }
  | { kind: "spot"; rule: RuleOp; at: number };

export function useTerrain(p: TerrainProps) {
  const { ground: view, handle } = p;
  const [tool, setTool] = useState<Tool | null>(null);
  const [kept, setSettings] = useKept<TerrainSettings>("server-maps:terrain", FIRST);
  const s = useMemo(() => ({ ...FIRST, ...kept }), [kept]);
  const set = useCallback((part: Partial<TerrainSettings>) => setSettings((was) => ({ ...was, ...part })), [setSettings]);
  const [drawing, setDrawing] = useState<[number, number][]>([]);
  const [chosenLine, chooseLine] = useState<string | null>(null);
  const [askedRule, chooseRule] = useState<string | null>(null);
  const [hover, setHover] = useState<{ x: number; z: number } | null>(null);
  const [mask, setMask] = useState(pickedMask);
  const [span, setSpan] = useState<{ a: [number, number]; b: [number, number] | null } | null>(null);
  const [areaShown, setAreaShown] = useState(0); // drawn again when a painted area changes
  const [problem, setProblem] = useState<string | null>(null);
  const toast = useApp((x) => x.toast);
  const ops = useMemo(() => p.draft?.ops ?? [], [p.draft]);
  const { lines, rules } = useMemo(() => latestLayers(ops), [ops]);
  // A rule that is no longer there (undone, or never laid) is not the chosen one: a new area is painted and filled.
  const chosenRule = askedRule !== null && rules.some((r) => r.rule === askedRule) ? askedRule : null;
  // The file as read is in the key too: an archive id taken again by another client never shows this map's areas.
  const areaKey = (rule: string) => `${p.archiveId}:${p.entry}:${p.read}:${rule}`;

  // ---- the ground drawn with the tab's ground edits ----
  const ground = ops.filter(isGround);
  const [asked, setAsked] = useState(0);
  const groundKey = `${p.draft?.base ?? ""}|${ground.length}|${ops.lastIndexOf(ground[ground.length - 1]!)}|${asked}`;
  const shown = useRef<{ view: GroundView | null; edited: boolean; covered: boolean }>({ view: null, edited: false, covered: false });
  const [groundTick, setGroundTick] = useState(0); // the ground's arrays were read again
  // While another tool's plan is drawn on the ground (`held`) the ground is not read: it would be read over the plan.
  // It is read once the plan is gone, whatever became of it.
  const wasHeld = useRef(false);
  useEffect(() => {
    if (p.held) return void (wasHeld.current = true);
    if (wasHeld.current) (wasHeld.current = false, setAsked((n) => n + 1));
  }, [p.held]);
  useEffect(() => {
    if (!view || p.held) return;
    if (shown.current.view !== view) shown.current = { view, edited: false, covered: false };
    // A stroke refused still drew itself: once any was made, the ground is always read again.
    if (!ground.length && !shown.current.edited && !asked) return;
    let live = true;
    const d = p.draft;
    groundApi.edited(p.archiveId, p.entry, d?.base ?? p.read, d?.ops ?? []).then(
      (t) => {
        if (!live || !t || !takeGround(view, t)) return;
        shown.current.edited = ground.length > 0;
        setGroundTick((n) => n + 1);
        p.onGround?.();
        setProblem(null);
        handle.current?.draw();
      },
      (e: unknown) => live && setProblem(`The ground with this tab's edits cannot be drawn: ${errorMessage(e)}`),
    );
    // The coverage as the client's files hold it with the tab's strokes: read again once any was painted.
    const cover = view.cover, painted = (d?.ops ?? []).some((o) => o.op === "cover");
    if (cover && (painted || shown.current.covered))
      coverApi.coverage(p.archiveId, p.entry, d?.ops ?? []).then(
        (c) => {
          // A stroke under way keeps its own picture: the edit it ends as asks again.
          if (!live || stroke.current?.kind === "cover") return;
          cover.take(c);
          shown.current.covered = painted;
          handle.current?.draw();
        },
        (e: unknown) => live && setProblem(`The coverage with this tab's edits cannot be drawn: ${errorMessage(e)}`),
      );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view, groundKey, !p.held]);

  const commit = useCallback(
    (op: GroundOp | null, about: string): Promise<boolean> => {
      if (p.held) return (toast("warn", p.held), Promise.resolve(false));
      if (!op) return (setAsked((n) => n + 1), Promise.resolve(true)); // nothing to keep: drawn again from the edits
      // Whether it was kept: what was drawn or chosen for it is let go only then (a refused edit leaves it to try again).
      return p.edit((d) => ({ ...d, ops: [...d.ops, op] }), about).then((ok) => ok !== false, () => false).finally(() => setAsked((n) => n + 1));
    },
    [p],
  );

  /** Lays line `name` again with `points` (none takes it away) and the line settings. */
  const layLine = (name: string, points: [number, number][], like?: LineOp) =>
    commit({ op: "line", line: name, points, width: like?.width ?? s.width, depth: like?.depth ?? s.depth, slot: like ? like.slot : s.lineSlot, follow: like?.follow ?? s.follow }, `The line ${name} was not kept: `);
  // One of them at a time: what is drawn stays until its edit is answered, and a second press meanwhile would lay it twice.
  const laying = useRef(false);
  const once = (job: Promise<boolean>) => ((laying.current = true), job.finally(() => void (laying.current = false)));
  const finishLine = () => {
    if (laying.current) return;
    if (drawing.length < 2) return toast("warn", "A road or river needs two points at least: click the ground where it runs.");
    // Named by its kind (road 1, river 2). A curved one keeps the curve's own points: the clicked ones and those
    // between them, so that the ground and what is placed along it follow the same line.
    let n = 1;
    while (ops.some((o) => o.op === "line" && o.line === `${s.lineKind} ${n}`)) n++;
    const name = `${s.lineKind} ${n}`;
    void once(layLine(name, s.curved ? curvedPoints(drawing, MOST_POINTS) : drawing)).then((ok) => ok && (setDrawing((d) => (d === drawing ? [] : d)), chooseLine(name)));
  };
  /** The models a rule places and how often each: a rule made again keeps its own (and the weights it was run with; one
   *  read without them takes the shares its places have), a new one takes the panel's model and group. */
  const modelsOf = (was: RuleOp | undefined) => {
    const group = s.group.filter((g) => g.model.trim() !== "").slice(0, MOST_MODELS - 1);
    const others = was ? (was.more ?? []) : group.map((g) => ({ list: g.list, name: g.model.trim() }));
    const weights = was ? (was.weights?.length === others.length + 1 ? was.weights : sharesOf(was.places, others.length + 1)) : [s.weight, ...group.map((g) => g.weight)];
    return { list: was?.list ?? s.list, model: was?.name ?? s.model, others, weights };
  };
  /** The line models are placed along: the one being drawn, or the chosen one. */
  const alongPoints = drawing.length >= 2 ? drawing : (lines.find((l) => l.line === chosenLine)?.points ?? null);
  const alongOf = (points: readonly (readonly [number, number])[], weights: readonly number[], seed = s.ruleSeed): AlongRule => ({
    points, curved: s.curved, step: s.alongStep, side: s.alongSide, offset: s.alongOffset, facing: s.alongFacing, turnBy: s.alongTurn, level: s.alongLevel,
    lift: s.alongLift, jitter: s.alongJitter, ends: s.alongEnds, seed, weights, inTurn: s.alongInTurn,
  });
  /** Places the model, or the group, along the line: a new rule named by its kind (fence 1), or the chosen rule made
   *  again along it with its own models, its places made by hand kept. One edit. */
  const placeAlong = () => {
    if (laying.current) return;
    if (!view || !alongPoints) return toast("warn", "Click the ground where the line runs (two points at least), or choose a line laid before.");
    const was = chosenRule ? rules.find((r) => r.rule === chosenRule) : undefined;
    const { list, model, others, weights } = modelsOf(was);
    if (!model) return toast("warn", "Choose the model that is placed along the line.");
    if (!weights.some((w) => w > 0)) return toast("warn", "Every model of the group has the weight 0: give one a weight.");
    const kept = (was?.places ?? []).filter((x) => x.hand), made = alongLine(alongOf(alongPoints, weights), view.floor);
    if (!made.length) return toast("warn", "No place was made: the line has no length, or none of it is on the field.");
    if (kept.length + made.length > MOST_PLACES) return toast("warn", `That is ${(kept.length + made.length).toLocaleString()} places, and a rule holds ${MOST_PLACES.toLocaleString()} at most: take a longer step or a shorter line. Nothing was changed.`);
    let n = 1;
    while (ops.some((o) => o.op === "scatter" && o.rule === `${s.alongKind} ${n}`)) n++;
    const rule = was?.rule ?? `${s.alongKind} ${n}`;
    void once(commit({ op: "scatter", rule, list, name: model, places: [...kept, ...made], ...(others.length ? { more: others, weights: [...weights] } : {}) }, `The ${rule} was not placed: `)).then((ok) => ok && (setDrawing((d) => (d === drawing ? [] : d)), chooseRule(rule)));
  };
  /** The brush as the settings and the mask picked make it. */
  const brushOf = (c: TerrainSettings, m: typeof mask): Brush => ({ size: c.size, strength: c.strength, falloff: c.falloff, shape: { kind: c.shape, aspect: c.aspect, turn: c.turn, mask: m?.mask ?? null } });
  const moreOf = (c: TerrainSettings): More => ({ step: c.step, scale: c.scale, seed: c.seed, talus: c.talus });
  /** Lays the chosen brush along the curve through the points clicked, as one edit. */
  const finishSpline = () => {
    if (laying.current) return;
    if (!view || drawing.length < 2) return toast("warn", "A curve needs two points at least: click the ground where it runs.");
    if (p.held) return toast("warn", p.held);
    const t = view.terrain, before = t.heights.slice(), heights = drawing.map(([x, z]) => view.floor(x, z) ?? 0);
    const level = s.along === "level" ? s.height : heights[0]!;
    const box = alongSpline(t, s.along, drawing, heights, brushOf(s, mask), level, moreOf(s));
    view.redraw(box);
    handle.current?.draw();
    void once(commit(box && strokeOp(t, before, box, s.follow), "The curve was not kept: ")).then((ok) => ok && setDrawing((d) => (d === drawing ? [] : d)));
  };
  /** Several edits kept as one: one Undo takes them all back. */
  const commitAll = useCallback(
    (all: GroundOp[], about: string) => {
      if (p.held) return void toast("warn", p.held);
      if (!all.length) return void setAsked((n) => n + 1);
      // Each after the first is joined to the one before it (`MapDraft.joined`): the step Undo takes back.
      void p.edit((d) => ({ ...d, ops: [...d.ops, ...all], ...(all.length > 1 ? { joined: [...(d.joined ?? []), ...all.slice(1).map((_, i) => d.ops.length + 1 + i)] } : {}) }), about).finally(() => setAsked((n) => n + 1));
    },
    [p],
  );
  /** Runs rule `name` (a new one: null) over its painted area with the panel's seed, keeping its places made by hand. A
   *  new rule places the panel's model, or its group of models by their weights; a rule run again keeps its own models,
   *  each as often as it stands now. */
  const fill = (name: string | null, seed = s.ruleSeed) => {
    if (laying.current) return;
    const was = name ? rules.find((r) => r.rule === name) : undefined;
    const rule = name ?? (() => {
      let n = rules.length + 1;
      while (ops.some((o) => o.op === "scatter" && o.rule === `rule ${n}`)) n++;
      return `rule ${n}`;
    })();
    const t = view?.terrain, area = areas.get(areaKey(name ?? ""));
    if (!t || !area) return toast("warn", "Paint the rule's area on the ground first, with the Foliage tool.");
    const { list, model, others, weights } = modelsOf(was);
    if (!model) return toast("warn", "Choose the model the rule places.");
    if (!weights.some((w) => w > 0)) return toast("warn", "Every model of the group has the weight 0: give one a weight.");
    const kept = (was?.places ?? []).filter((x) => x.hand);
    // Where a place may stand: ground not too steep and within the heights asked for, and clear of what stands on the
    // map. The rule's own places of before are not in its way: they are the ones it makes again.
    const gate = gateOf(view!.floor, s.ruleSlope ? [0, s.ruleSteepest] : null, s.ruleHeight ? [Math.min(s.ruleLow, s.ruleHigh), Math.max(s.ruleLow, s.ruleHigh)] : null);
    const own = `rule:${rule}:`;
    const inWay = s.keepClear ? (view!.obstacles?.() ?? []).filter((o) => o.group !== "grass" && !o.layer.startsWith(own)) : [];
    const clear = clearOf(inWay, s.clearBy);
    const fits = gate || inWay.length ? (x: number, z: number) => (!gate || gate(x, z)) && clear(x, z) : undefined;
    const places = scatter({ area, side: t.side, density: s.density, spacing: s.spacing, seed, weights, fits }, kept);
    // A run that makes no place changes nothing: the rule keeps the places it has (Take away empties it).
    if (places.length === kept.length) return toast("warn", `${was ? `The rule ${rule} was not run again` : "No rule was made"}: nothing of the area fits what was asked for (the density, the slope, the heights, what stands there).`);
    // A new rule takes the area painted with no rule chosen; the next one is painted afresh.
    // (Once it is kept: a run that was refused leaves the painted area where it was, to be run again.)
    void once(commit({ op: "scatter", rule, list, name: model, places, ...(others.length ? { more: others, weights: [...weights] } : {}) }, `The rule ${rule} was not run: `)).then((ok) => {
      if (!ok) return;
      areas.set(areaKey(rule), area);
      if (!name && areas.get(areaKey("")) === area) areas.delete(areaKey(""));
      chooseRule(rule);
    });
  };

  // ---- the coverage ----
  const stroke = useRef<Stroke | null>(null);
  const dirty = useRef(new Set<number>()), coverFrame = useRef(0);
  /** Sends the coverage pictures `indices` to the graphics card with the next frame. */
  const sendCover = useCallback(
    (indices: readonly number[]) => {
      indices.forEach((i) => dirty.current.add(i));
      cancelAnimationFrame(coverFrame.current);
      coverFrame.current = requestAnimationFrame(() => {
        now.current.view?.cover?.sent([...dirty.current]);
        dirty.current.clear();
        handle.current?.draw();
      });
    },
    [handle],
  );
  useEffect(() => () => cancelAnimationFrame(coverFrame.current), []);
  /** Ends a coverage stroke as one edit: the alpha it left, and the samples of the slot grid that name the slot where
   *  it is now drawn. One too large to keep is undone, and says so. */
  const keepCover = (v: GroundView, st: CoverStroke, gridBefore: Uint8Array, b: CoverBrush) => {
    const cover = v.cover;
    if (!cover) return;
    const covers = coverOps(cover.field, st);
    if (alphasIn(covers) > MOST_ALPHAS) {
      sendCover(dropCover(cover.field, st));
      return toast("warn", `That paint reaches ${alphasIn(covers).toLocaleString()} texels, too many to keep as one edit: paint it in parts, or with "Clear the slots above" off. Nothing was changed.`);
    }
    const box = b.mode === "paint" ? nameSlot(v.terrain, cover.field, st, b.slot, b.locked) : null;
    const named = box && paintOp(v.terrain, gridBefore, box);
    if (box) (cover.regrid(), handle.current?.draw());
    const grid = named?.op === "paint" ? { x: named.x, z: named.z, w: named.w, slots: named.slots } : null;
    commit(covers.length || grid ? { op: "cover", covers, ...(grid ? { grid } : {}) } : null, "The paint was not kept: ");
  };
  /** Paints the chosen slot over the whole map wherever the slope and height asked for fit, as one edit. */
  const fillCover = () => {
    const b = view ? coverBrushOf(s, view.floor) : null, cover = view?.cover;
    if (!view || !cover || !b || !paintsCover(s, view)) return;
    if (p.held) return toast("warn", p.held);
    if (!b.gate) return toast("warn", "Tick a slope or a height to paint by first: a fill goes wherever they fit.");
    if (s.locked[s.slot]) return toast("warn", `Slot ${s.slot + 1} is locked: unlock it to fill it.`);
    const st = beginCover(), gridBefore = view.terrain.materials.slice();
    shown.current.covered = true; // painted in place: read again whatever becomes of the fill
    const changed = coverFill(cover.field, st, b);
    if (!changed.length) return toast("warn", "The fill changed nothing: no ground with this slot's coverage fits the slope and height asked for, or it is painted so already.");
    sendCover(changed);
    keepCover(view, st, gridBefore, b);
  };
  /** Bakes the ground as the game blends it to a PNG the save dialog names. */
  const bake = async (side: number, lit: boolean) => {
    const cover = view?.cover;
    if (!cover) return;
    let path: string | null = null;
    try {
      path = await api.saveFile("Save the baked ground", "ground.png", ["png"], "PNG picture");
      if (!path) return; // cancelled: nothing is written
      const bytes = await coverApi.bakeSave(path, side, baked({ ...cover.bakeParts(lit), hidden: s.hidden }, side));
      toast("ok", `The ground is baked: ${path} (${side} by ${side} pixels, ${bytes.toLocaleString()} bytes).`);
    } catch (e) {
      toast("error", `The baked ground was not saved${path ? ` to ${path}` : ""}: ${errorMessage(e)}`, "message");
    }
  };
  // What the 3D view shows of the slots, while the panel is open.
  useEffect(() => {
    const cover = view?.cover;
    if (!cover) return;
    if (p.active) cover.look(s.hidden, s.seeCover ? s.slot : null, s.shade || SHAPING.includes(tool));
    else cover.look([], null, false);
    handle.current?.draw();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view, p.active, s.hidden, s.seeCover, s.slot, s.shade, tool]);

  // ---- the pointer ----
  const now = useRef({ tool, s, drawing, lines, rules, chosenLine, chosenRule, view, layLine, commit, commitAll, mask, set, keepCover });
  now.current = { tool, s, drawing, lines, rules, chosenLine, chosenRule, view, layLine, commit, commitAll, mask, set, keepCover };
  const heldWhy = useRef(p.held ?? null);
  heldWhy.current = p.held ?? null;
  const frame = useRef(0);
  const redraw = useCallback(
    (box: Box | null, slots = false) => {
      cancelAnimationFrame(frame.current);
      frame.current = requestAnimationFrame(() => {
        now.current.view?.redraw(box);
        // The slot grid changed: which slots each patch draws is worked out again.
        if (slots) now.current.view?.cover?.regrid();
        handle.current?.draw();
      });
    },
    [handle],
  );
  useEffect(() => () => cancelAnimationFrame(frame.current), []);

  useEffect(() => {
    const canvas = p.canvas(), host = canvas?.parentElement;
    if (!canvas || !host || !tool || !view) return;
    const t = view.terrain, field: Field = t, floor = view.floor;
    const hitOf = (e: PointerEvent | MouseEvent) => {
      const camera = handle.current?.eye ?? handle.current?.camera; // the .wld page's view has one camera only
      return camera ? groundHit(camera, canvas, e, floor) : null;
    };
    const stop = (e: Event) => (e.stopPropagation(), e.preventDefault());
    /** A press on a control that lies over the picture (a button there, the small map) is that control's, not the
     *  tool's: the tool neither dabs under it nor takes its click. */
    const onControl = (e: Event) => {
      const over = e.target instanceof Element ? e.target.closest("button, a, input, select, textarea, [role=button], [role=application]") : null;
      return !!over && over !== host && host.contains(over);
    };
    let held = -1; // the pointer the stroke holds
    const near = <T,>(items: T[], at: (i: T) => [number, number], x: number, z: number) => {
      const k = items.findIndex((i) => Math.hypot(at(i)[0] - x, at(i)[1] - z) <= Math.max(NEAR, now.current.s.size / 4));
      return k < 0 ? null : k;
    };
    /** Dabs from the last point to (x, z), a quarter of the brush apart. */
    const along = (last: [number, number], x: number, z: number, each: (x: number, z: number) => Box | null) => {
      const n = Math.max(1, Math.ceil(Math.hypot(x - last[0], z - last[1]) / Math.max(CELL, now.current.s.size / 4)));
      let box: Box | null = null;
      for (let i = 1; i <= n; i++) box = joined(box, each(last[0] + ((x - last[0]) * i) / n, last[1] + ((z - last[1]) * i) / n));
      return box;
    };
    const down = (e: PointerEvent) => {
      if (e.button !== 0 || onControl(e)) return;
      const hit = hitOf(e), c = now.current;
      if (!hit || !c.tool) return;
      stop(e);
      const brush = brushOf(c.s, c.mask), shape = brush.shape!;
      if (c.tool === "measure") return setSpan((was) => (was && !was.b ? { a: was.a, b: [hit.x, hit.z] } : { a: [hit.x, hit.z], b: null }));
      if (heldWhy.current) return toast("warn", heldWhy.current);
      // Ctrl and a click takes what is under the pointer: the slot to paint with, or the height to set. (Alt and the
      // left button are the camera's, on every tool.)
      if ((e.ctrlKey || e.metaKey) && c.tool !== "scatter" && !pointed(c.tool)) {
        if (c.tool !== "paint") return c.set({ height: Math.round(hit.y * 100) / 100 });
        // The slot seen there: the topmost the game draws with its coverage, or the slot grid's where there is none.
        const cover = view.cover;
        const slot = cover ? topSlot(cover.field, cover.drawn, cover.textured, hit.x, hit.z) : t.materials[Math.round(hit.z / CELL) * t.side + Math.round(hit.x / CELL)];
        return slot === undefined || slot === null || slot === 255 ? undefined : c.set({ slot });
      }
      if (c.tool === "spline") return void setDrawing((d) => [...d, [Math.fround(hit.x), Math.fround(hit.z)]]);
      canvas.setPointerCapture((held = e.pointerId));
      if (c.tool === "road") {
        const line = c.lines.find((l) => l.line === c.chosenLine), k = line && !c.drawing.length ? near(line.points, (q) => q, hit.x, hit.z) : null;
        if (line && k !== null) return void (stroke.current = { kind: "point", line, at: k });
        return void setDrawing((d) => [...d, [Math.fround(hit.x), Math.fround(hit.z)]]);
      }
      if (c.tool === "scatter" && c.s.scatterAs === "erase") {
        // The erase brush: the places under it go, of the chosen rule or of every rule, by rule and by hand alike.
        const rules = new Map(c.rules.filter((r) => c.chosenRule === null || r.rule === c.chosenRule).map((r) => [r.rule, { ...r, places: [...erased(r.places, hit.x, hit.z, brush.size)] }]));
        stroke.current = { kind: "erase", rules, last: [hit.x, hit.z] };
        return setAreaShown((n) => n + 1);
      }
      if (c.tool === "scatter") {
        const rule = c.rules.find((r) => r.rule === c.chosenRule), k = rule ? near(rule.places, (q) => [q.x, q.z], hit.x, hit.z) : null;
        if (rule && k !== null) return void (stroke.current = { kind: "spot", rule, at: k });
        if (rule && (e.ctrlKey || e.metaKey)) {
          const spot: GroundSpot = { x: Math.fround(hit.x), z: Math.fround(hit.z), lift: 0, turn: 0, hand: true };
          return c.commit({ ...rule, places: [...rule.places, spot] }, "The place was not added: ");
        }
        const key = areaKey(c.chosenRule ?? ""), area = areas.get(key) ?? new Uint8Array(t.side * t.side);
        areas.set(key, area);
        stroke.current = { kind: "area", area, before: area.slice(), erase: e.shiftKey, last: [hit.x, hit.z] };
        paintDab({ ...field, materials: area }, hit.x, hit.z, brush.size, e.shiftKey ? 0 : 1, shape);
        return setAreaShown((n) => n + 1);
      }
      if (c.tool === "paint" && c.s.locked[c.s.slot]) {
        canvas.releasePointerCapture(held);
        return void toast("warn", `Slot ${c.s.slot + 1} is locked: unlock it to paint it.`);
      }
      if (c.tool === "paint" && view.cover && paintsCover(c.s, view)) {
        const b = coverBrushOf(c.s, floor), st = beginCover();
        shown.current.covered = true; // painted in place: read again whatever becomes of the stroke
        stroke.current = { kind: "cover", st, grid: t.materials.slice(), brush: b, last: [hit.x, hit.z] };
        return sendCover(coverDab(view.cover.field, st, hit.x, hit.z, brush, b));
      }
      if (c.tool === "paint") {
        const before = t.materials.slice(), gate = coverBrushOf(c.s, floor).gate;
        stroke.current = { kind: "paint", before, box: gridKept(field, before, paintDab(field, hit.x, hit.z, brush.size, c.s.slot, shape), c.s.locked, gate), last: [hit.x, hit.z], gate };
        return redraw(stroke.current.box, true);
      }
      // An exact height is the number typed; a flatten and a plateau take the height under the first click.
      const level = c.tool === "level" ? c.s.height : hit.y;
      const st: Stroke = { kind: "sculpt", before: t.heights.slice(), box: null, level, last: [hit.x, hit.z], ramp: c.tool === "ramp" ? [hit.x, hit.y, hit.z] : null, anchor: [hit.x, hit.y, hit.z], dir: null };
      if (isDabbed(c.tool)) st.box = sculptDab(field, c.tool, hit.x, hit.z, brush, level, moreOf(c.s));
      stroke.current = st;
      redraw(st.box);
    };
    const move = (e: PointerEvent) => {
      const hit = hitOf(e), st = stroke.current, c = now.current;
      setHover(hit ? { x: hit.x, z: hit.z } : null);
      if (!st || !hit || !c.tool) return;
      stop(e);
      const brush = brushOf(c.s, c.mask), shape = brush.shape!;
      if (st.kind === "sculpt" && isDabbed(c.tool)) {
        const tool = c.tool, more = moreOf(c.s);
        st.box = joined(st.box, along(st.last, hit.x, hit.z, (x, z) => sculptDab(field, tool, x, z, brush, st.level, more)));
        st.last = [hit.x, hit.z];
        redraw(st.box);
      } else if (st.kind === "sculpt" && c.tool === "slope") {
        // The way the slope rises is the way the drag first went.
        const far = Math.hypot(hit.x - st.anchor[0], hit.z - st.anchor[2]);
        if (!st.dir && far >= CELL) st.dir = [(hit.x - st.anchor[0]) / far, (hit.z - st.anchor[2]) / far];
        const dir = st.dir, rise = Math.tan((c.s.angle * Math.PI) / 180);
        if (!dir) return;
        st.box = joined(st.box, along(st.last, hit.x, hit.z, (x, z) => tilt(field, x, z, brush, st.anchor, dir, rise)));
        st.last = [hit.x, hit.z];
        redraw(st.box);
      } else if (st.kind === "cover") {
        const cover = view.cover, touched: number[] = [];
        if (cover) along(st.last, hit.x, hit.z, (x, z) => (touched.push(...coverDab(cover.field, st.st, x, z, brush, st.brush)), null));
        st.last = [hit.x, hit.z];
        sendCover(touched);
      } else if (st.kind === "paint") {
        st.box = joined(st.box, along(st.last, hit.x, hit.z, (x, z) => gridKept(field, st.before, paintDab(field, x, z, brush.size, c.s.slot, shape), c.s.locked, st.gate)));
        st.last = [hit.x, hit.z];
        redraw(st.box, true);
      } else if (st.kind === "area") {
        along(st.last, hit.x, hit.z, (x, z) => paintDab({ ...field, materials: st.area }, x, z, brush.size, st.erase ? 0 : 1, shape));
        st.last = [hit.x, hit.z];
        setAreaShown((n) => n + 1);
      } else if (st.kind === "erase") {
        along(st.last, hit.x, hit.z, (x, z) => {
          for (const [name, r] of st.rules) st.rules.set(name, { ...r, places: [...erased(r.places, x, z, brush.size)] });
          return null;
        });
        st.last = [hit.x, hit.z];
        setAreaShown((n) => n + 1);
      } else if (st.kind === "point") {
        const points = st.line.points.map((q, i): [number, number] => (i === st.at ? [Math.fround(hit.x), Math.fround(hit.z)] : q));
        st.line = { ...st.line, points };
        setAreaShown((n) => n + 1);
      } else if (st.kind === "spot") {
        const places = st.rule.places.map((q, i) => (i === st.at ? { ...q, x: Math.fround(hit.x), z: Math.fround(hit.z), hand: true } : q));
        st.rule = { ...st.rule, places };
        setAreaShown((n) => n + 1);
      }
    };
    /** Ends the stroke: kept, or (`keep` false: cancelled, lost or Escape) undone with nothing written. */
    const end = (e: PointerEvent | null, keep: boolean) => {
      const st = stroke.current, c = now.current;
      if (!st) return;
      if (e) stop(e);
      stroke.current = null;
      if (canvas.hasPointerCapture(held)) canvas.releasePointerCapture(held);
      if (!keep) {
        if (st.kind === "sculpt") (t.heights.set(st.before), st.box && redraw(st.box));
        else if (st.kind === "paint") (t.materials.set(st.before), st.box && redraw(st.box, true));
        else if (st.kind === "cover" && view.cover) sendCover(dropCover(view.cover.field, st.st));
        else if (st.kind === "area") st.area.set(st.before);
        return setAreaShown((n) => n + 1);
      }
      if (st.kind === "sculpt") {
        const hit = e && hitOf(e);
        if (st.ramp && hit) st.box = ramp(field, st.ramp, [hit.x, hit.y, hit.z], { size: c.s.size, strength: c.s.strength });
        redraw(st.box);
        c.commit(st.box && strokeOp(field, st.before, st.box, c.s.follow), "The stroke was not kept: ");
      } else if (st.kind === "paint") c.commit(st.box && paintOp(field, st.before, st.box), "The paint was not kept: ");
      else if (st.kind === "cover") c.keepCover(view, st.st, st.grid, st.brush);
      else if (st.kind === "point") c.layLine(st.line.line, st.line.points, st.line);
      else if (st.kind === "spot") c.commit(st.rule, "The place was not moved: ");
      else if (st.kind === "erase") {
        // One edit for the stroke, whatever rules it went over; a rule it took nothing from is not written again.
        const changed = [...st.rules.values()].filter((r) => r.places.length !== c.rules.find((x) => x.rule === r.rule)?.places.length);
        c.commitAll(changed, "The places were not taken away: ");
      }
    };
    // Another button or pointer let go (the camera's) is not the stroke's end.
    const up = (e: PointerEvent) => e.pointerId === held && e.button === 0 && end(e, true);
    const cancel = (e: PointerEvent) => e.pointerId === held && end(e, false);
    const escape = (e: KeyboardEvent) => e.key === "Escape" && stroke.current && (e.preventDefault(), end(null, false));
    const blur = () => end(null, false);
    const swallow = (e: MouseEvent) => e.button === 0 && !onControl(e) && stop(e);
    const leave = () => setHover(null);
    host.addEventListener("pointerdown", down, true);
    host.addEventListener("pointermove", move, true);
    host.addEventListener("pointerup", up, true);
    host.addEventListener("pointercancel", cancel, true);
    host.addEventListener("lostpointercapture", cancel, true);
    window.addEventListener("keydown", escape, true);
    window.addEventListener("blur", blur);
    host.addEventListener("click", swallow, true);
    host.addEventListener("dblclick", swallow, true);
    host.addEventListener("pointerleave", leave);
    return () => {
      host.removeEventListener("pointerdown", down, true);
      host.removeEventListener("pointermove", move, true);
      host.removeEventListener("pointerup", up, true);
      host.removeEventListener("pointercancel", cancel, true);
      host.removeEventListener("lostpointercapture", cancel, true);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", blur);
      // A stroke cut off by a new tool is drawn again from the edits.
      const cut = stroke.current;
      if (cut?.kind === "cover" && view.cover) view.cover.sent(dropCover(view.cover.field, cut.st)); // its paint is taken back at once
      if (cut) (stroke.current = null, setAsked((n) => n + 1));
      host.removeEventListener("click", swallow, true);
      host.removeEventListener("dblclick", swallow, true);
      host.removeEventListener("pointerleave", leave);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tool, view, handle, redraw]);

  // ---- what is drawn over the map ----
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !view) return;
    const o = overlay(), floor = view.floor, st = stroke.current;
    const shape = { kind: s.shape, aspect: s.aspect, turn: s.turn, mask: null };
    if (tool && hover && !pointed(tool) && tool !== "measure") {
      o.line(outlinePoints(floor, hover.x, hover.z, outline(s.size, shape)), COLOURS.brush, true);
      // Where the brush is whole: inside this line nothing has fallen off yet.
      if (s.shape !== "mask" && s.falloff > 0 && s.falloff < 1 && (tool !== "paint" || paintsCover(s, view)) && tool !== "scatter") o.line(outlinePoints(floor, hover.x, hover.z, outline(s.size, shape, 1 - s.falloff)), COLOURS.line, true);
    }
    if (tool === "measure" && span) {
      const to = span.b ?? (hover ? ([hover.x, hover.z] as [number, number]) : null);
      const { path, ends } = pathPoints(floor, to ? [span.a, to] : [span.a]);
      o.line(path, COLOURS.chosen);
      o.dots(ends, COLOURS.chosen, 9);
    }
    if (tool === "spline" && drawing.length) {
      const points = hover ? [...drawing, [hover.x, hover.z] as [number, number]] : drawing;
      o.line(pathPoints(floor, splinePath(points, CELL).map(([x, z]): [number, number] => [x, z])).path, COLOURS.chosen);
      o.dots(pathPoints(floor, drawing).ends, COLOURS.chosen, 9);
    }
    for (const l of lines) {
      const shownLine = st?.kind === "point" && st.line.line === l.line ? st.line : l;
      const { path, ends } = pathPoints(floor, shownLine.points);
      o.line(path, l.line === chosenLine ? COLOURS.chosen : COLOURS.line);
      if (tool === "road" && l.line === chosenLine) o.dots(ends, COLOURS.chosen, 9);
    }
    if (drawing.length && tool !== "spline") {
      const points: [number, number][] = hover ? [...drawing, [hover.x, hover.z]] : drawing;
      o.line(pathPoints(floor, tool === "road" && s.curved ? pathOf(points, true) : points).path, COLOURS.chosen);
      o.dots(pathPoints(floor, drawing).ends, COLOURS.chosen, 9);
    }
    if (tool === "road") {
      // Where the models would stand along the line, before they are placed; and the places the rules have.
      const was = chosenRule ? rules.find((r) => r.rule === chosenRule) : undefined;
      if (alongPoints && (was || s.model)) o.dots(spotPoints(floor, alongLine(alongOf(alongPoints, modelsOf(was).weights), floor))[0], COLOURS.chosen, 5);
      for (const r of rules) o.dots(spotPoints(floor, r.places.map((q) => ({ ...q, hand: false })))[0], COLOURS.rule, r.rule === chosenRule ? 7 : 4);
    }
    if (tool === "scatter") {
      const area = areas.get(areaKey(chosenRule ?? ""));
      if (area) o.dots(areaPoints(floor, area, view.terrain.side), COLOURS.line, 3);
      for (const r of rules) {
        const shownRule = st?.kind === "spot" && st.rule.rule === r.rule ? st.rule : st?.kind === "erase" ? (st.rules.get(r.rule) ?? r) : r;
        const [made, hand] = spotPoints(floor, shownRule.places);
        o.dots(made, COLOURS.rule, r.rule === chosenRule ? 7 : 4);
        o.dots(hand, COLOURS.hand, r.rule === chosenRule ? 8 : 5);
      }
    }
    stage.scene.add(o.group);
    stage.draw();
    return () => (stage.scene.remove(o.group), o.clear(), stage.draw());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [handle, view, tool, hover, s.size, s.shape, s.aspect, s.turn, s.falloff, s.paintAs, s.slot, span, lines, rules, drawing, chosenLine, chosenRule, areaShown, s.curved, s.model, s.group, s.weight, s.ruleSeed, s.alongStep, s.alongSide, s.alongOffset, s.alongFacing, s.alongTurn, s.alongLevel, s.alongLift, s.alongJitter, s.alongEnds, s.alongInTurn]);

  const choose = (to: Tool | null) => {
    if (to) p.deselect();
    setDrawing((d) => (d.length ? [] : d));
    setSpan(null);
    setTool(to);
  };
  const t = view?.terrain;
  const cover = view?.cover ?? null;
  const gridUnder = hover && t ? t.materials[Math.round(hover.z / CELL) * t.side + Math.round(hover.x / CELL)] : undefined;
  /** The slot seen under the pointer: with coverage the topmost the game draws there, else the slot grid's. */
  const under = hover && cover ? (topSlot(cover.field, cover.drawn, cover.textured, hover.x, hover.z) ?? 255) : gridUnder;
  /** The chosen slot's coverage under the pointer, 0 to 255, and whether the game draws the slot in that patch. */
  const alphaUnder = hover && cover ? alphaAt(cover, s.slot, hover.x, hover.z) : null;
  /** The ground under the pointer: where, how high (on its triangles) and how steep. */
  const spot = hover && view ? { x: hover.x, z: hover.z, y: view.floor(hover.x, hover.z), slope: slopeAt(view.floor, hover.x, hover.z) } : null;
  const liveTo = span && (span.b ?? (hover ? ([hover.x, hover.z] as [number, number]) : null));
  const measure: Measured | null = tool === "measure" && span && liveTo && view ? measured(view.floor, span.a, liveTo) : null;
  return {
    tool, choose, s, set, problem, lines, rules, drawing, chosenLine, chooseLine, chosenRule, chooseRule, under, spot,
    /** The field's coverage, where its client has it; whether the paint tool paints it with the slot chosen. */
    cover, coverPaint: paintsCover(s, view), alphaUnder, fillCover, bake, groundTick,
    /** How many samples of the slot grid name each slot, as it is now. */
    named: () => {
      const count = new Array<number>(8).fill(0);
      if (t) for (const v of t.materials) if (v < 8) count[v]!++;
      return count;
    },
    setLayer: (slot: number, texture: string, tile: number) => commit({ op: "layer", slot, texture, tile }, `Ground slot ${slot + 1} was not changed: `),
    clearLayer: (slot: number) => commit({ op: "layer", slot }, `Ground slot ${slot + 1} was not taken out: `),
    measure, measuring: span !== null, measureDone: span?.b != null, clearMeasure: () => setSpan(null),
    mask: mask?.name ?? null, takeMask: (name: string, m: Mask) => setMask((pickedMask = { name, mask: m })),
    finishLine, finishSpline, dropDrawing: () => setDrawing([]), layLine, fill, placeAlong, alongReady: alongPoints !== null,
    /** Whether a rule has a painted area kept, so it can be run again. */
    painted: (rule: string | null) => areas.has(areaKey(rule ?? "")),
    clearArea: (rule: string | null) => (areas.delete(areaKey(rule ?? "")), setAreaShown((n) => n + 1)),
    takeRule: (r: RuleOp) => commit({ ...r, places: r.places.filter((x) => x.hand) }, `The rule ${r.rule} was not taken away: `),
  };
}
