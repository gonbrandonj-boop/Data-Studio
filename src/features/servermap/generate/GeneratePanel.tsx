// The Generator window of a map's 3D page: a forest, a mountain, a valley, an island, a village, a city, a road, a
// river, a PvP arena, a monster camp or a dungeon's decoration, made from the client's own models at a place chosen on
// the map. "Preview" draws the plan on the map (the ground as it would be, the models, the lines) and says what it
// would do; nothing is changed until "Apply", which keeps it as one edit that one Undo takes back. The same seed gives
// the same plan (generate.ts).

import { useEffect, useRef, useState, type RefObject } from "react";
import { Wand2, X } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { groundApi, latestLayers, type RuleOp } from "../../../lib/legacy/groundApi";
import type { MapDraft } from "../../../lib/legacy/mapEditApi";
import { Button, IconButton, Switch } from "../../../components/ui/primitives";
import { useKept } from "../../../lib/useKept";
import type { WorldDoc } from "../../world/mapModel";
import type { ClientMap } from "../legacyGround";
import type { StageHandle } from "../MapStage";
import type { Aimed } from "../useDrag";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { clientGround, takeGround, type GroundView } from "../terrain/live";
import { COLOURS, outlinePoints, overlay, pathPoints } from "../terrain/overlay";
import { joinedFrom } from "../tools/clientRows.ts";
import { groundUnder } from "../tools/groundHit";
import { FIRST_ASK, GEN_KINDS, generate, LEAST_RADIUS, MOST_AMOUNT, MOST_RADIUS, mostUsed, opsOf, ROLE_LIST, ROLES, type Ask, type GenKind, type Model, type Plan, type Role } from "./generate";

export interface GeneratePanelProps {
  map: ClientMap;
  archiveId: number;
  entry: number;
  doc: WorldDoc | null;
  /** The SHA-256 of the client's file as read. */
  read: string;
  draft: MapDraft | null;
  edit: (next: (d: MapDraft) => MapDraft, about: string) => Promise<unknown>;
  handle: RefObject<StageHandle | null>;
  canvas: () => HTMLCanvasElement | null | undefined;
  aim: (x: { clientX: number; clientY: number; target: EventTarget | null }) => Aimed | null;
  /** The rules of the plan looked at, for the page to draw as models; none when there is no plan. */
  onPreview: (rules: RuleOp[], looking: boolean) => void;
  /** A new monster area of the server's map over a box, where the page can add one (a camp's). */
  area?: ((box: { x0: number; z0: number; x1: number; z1: number }) => void) | null;
  say: (words: string) => void;
  announce: (words: string) => void;
  tool?: string;
}

const LISTS = ["Buildings", "Shapes", "Trees", "Grass", "Moving models (3)", "Moving models (0)", "Dungeon pieces"];
const field = "h-6 rounded-xs border border-line bg-bg-2 px-1 text-text-0";

function Num({ label, value, min, max, step, onChange, unit }: { label: string; value: number; min: number; max: number; step: number; onChange: (v: number) => void; unit?: string }) {
  return (
    <label className="flex items-center gap-2">
      <span className="w-28 shrink-0">{label}</span>
      <input type="number" min={min} max={max} step={step} value={value} aria-label={label} onChange={(e) => Number.isFinite(e.target.valueAsNumber) && onChange(Math.min(max, Math.max(min, e.target.valueAsNumber)))} className={`${field} w-20 font-mono`} />
      {unit && <span className="text-text-2">{unit}</span>}
    </label>
  );
}

export default function GeneratePanel(p: GeneratePanelProps) {
  const [open, setOpen] = useShared(p.tool, false);
  const [kept, setKept] = useKept<Partial<Ask>>("server-maps:generate", {});
  const ask: Ask = { ...FIRST_ASK, ...kept };
  const set = (part: Partial<Ask>) => setKept((was) => ({ ...was, ...part }));
  const [placed, setPlaced] = useState(false); // a place was chosen on this map
  const [picking, setPicking] = useState<"middle" | "to" | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [withArea, setWithArea] = useState(false);
  // The plan looked at, and the ground as it was before the plan was drawn on it (put back when it is thrown away).
  const [plan, setPlan] = useState<Plan | null>(null);
  const shown = useRef<{ map: ClientMap; terrain: { heights: Float32Array; materials: Uint8Array }; view: GroundView; of: Float32Array; heights: Float32Array; materials: Uint8Array } | null>(null);
  const applyingNow = useRef(false);
  const [applying, setApplying] = useState(false); // the plan's edit is on its way: nothing else of the window runs
  const asked = useRef(0); // the preview asked for last: an answer to an earlier one is not drawn
  const { map, handle } = p, kind = GEN_KINDS[ask.kind], floor = (x: number, z: number) => map.floor(x, z, Infinity);
  const kinds = (Object.keys(GEN_KINDS) as GenKind[]).filter((k) => map.terrain || !GEN_KINDS[k].field);
  const names = (list: string) => p.doc?.placements[Number(list.slice(5))]?.names ?? [];

  /** Takes the plan off the map: the ground as it was, no models of it. The ground goes back into the map it was drawn
   *  on, which is not this one once the page shows another. */
  const drop = () => {
    const was = shown.current;
    asked.current++;
    // The plan's edit is on its way: what becomes of the ground and of the hold is its answer's (`apply`).
    if (applyingNow.current) return;
    if (was) {
      if (was.terrain.heights === was.of) {
        was.terrain.heights.set(was.heights);
        was.terrain.materials.set(was.materials);
        was.view.redraw(null);
        was.view.cover?.regrid();
      }
      was.map.beneath = null;
    }
    shown.current = null;
    setPlan(null);
    p.onPreview([], false);
    handle.current?.draw();
  };
  // Any other edit of the tab, or another map: the plan was made for what was there before, and is thrown away. So is
  // an answer still on its way (`asked`): it was asked of edits that are no longer the tab's.
  const made = useRef({ draft: p.draft, map });
  useEffect(() => {
    if (made.current.draft === p.draft && made.current.map === map) return;
    const other = made.current.map !== map;
    made.current = { draft: p.draft, map };
    drop();
    if (other) (setPlaced(false), setPicking(null), setProblem(null)); // the place chosen was the other map's
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.draft, map]);
  // The window closed: nothing of it stays on the map, and no click is waited for.
  useEffect(() => {
    if (open) return;
    setPicking(null);
    drop();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  const last = useRef(drop);
  last.current = drop;
  useEffect(() => () => last.current(), []);

  const preview = async (a = ask) => {
    if (applying) return;
    drop();
    const run = asked.current;
    if (!placed) return setProblem("Choose its place on the map first.");
    const ops = p.draft?.ops ?? [], { lines, rules } = latestLayers(ops), t = map.terrain;
    const world = {
      field: t ? { side: t.side, heights: t.heights, materials: t.materials } : null, floor,
      obstacles: map.footprints().filter((f) => f.group !== "grass").map(({ x, z, r }) => ({ x, z, r })),
      lines, taken: [...lines.map((l) => l.line), ...rules.map((r) => r.rule)],
    };
    const made = generate(a, world);
    if (typeof made === "string") return setProblem(`${made}.`);
    setProblem(null);
    // The ground with the plan's edits, as the Rust side lays them (a stroke, paint, and what a road or a river cuts):
    // what is looked at is what Apply and then Save would make of it. A plan it refuses is not shown.
    const view = clientGround(map);
    if (t && view && (made.ground || made.paint || made.lines.length)) {
      const before = { map, terrain: t, view, of: t.heights, heights: t.heights.slice(), materials: t.materials.slice() };
      // From here the tab is held (`looking`): nothing else reads or changes the ground until the plan is shown or
      // given up. Whatever gives it up meanwhile (`drop`) lets the tab go again.
      p.onPreview([], true);
      let edited: Awaited<ReturnType<typeof groundApi.edited>> | null = null, why = "The ground with the plan cannot be drawn.";
      try {
        edited = await groundApi.edited(p.archiveId, p.entry, p.draft?.base ?? p.read, [...ops, ...opsOf(made, true, floor)]);
      } catch (e) {
        why = `The plan cannot be made on this map: ${errorMessage(e)}`;
      }
      if (run !== asked.current) return;
      // The plan is drawn on the map's arrays; what the map's ground is, is answered from the copy (`beneath`) meanwhile.
      let drawn = false;
      map.beneath = { ...t, heights: before.heights, materials: before.materials };
      shown.current = before;
      try {
        drawn = !!edited && takeGround(view, edited);
      } catch (e) {
        why = `The ground with the plan cannot be drawn: ${errorMessage(e)}`;
      }
      if (!drawn) return (drop(), setProblem(why));
    }
    setPlan(made);
    p.onPreview(opsOf(made, true, floor).filter((o): o is RuleOp => o.op === "scatter"), true);
    handle.current?.draw();
  };

  const apply = async () => {
    if (!plan || applying) return;
    const ops = opsOf(plan, !!map.terrain, floor), name = plan.name, box = plan.kind === "camp" && withArea ? plan.area : null;
    if (!ops.length) return p.say("Nothing of the plan can be kept on this map.");
    // The ground stays as the plan drew it until the page reads it again with the edit; an edit refused puts it back.
    setPlan(null);
    // The edit's own rules are drawn from the tab's edits, never both at once. Until the edit is answered the tab stays
    // held and nothing else of this window runs (`drop` too waits): the ground drawn is still the plan's.
    p.onPreview([], true);
    applyingNow.current = true;
    setApplying(true);
    const ok = await p.edit((d) => joinedFrom({ ...d, base: d.base ?? p.read, ops: [...d.ops, ...ops] }, d.ops.length), `The ${name} was not kept: `).then((v) => v !== false, () => false);
    applyingNow.current = false;
    setApplying(false);
    if (!ok) return drop(); // not kept: the ground as it was
    // Kept: the ground drawn is the map's now.
    if (shown.current) shown.current.map.beneath = null;
    shown.current = null;
    p.onPreview([], false);
    p.announce(`The ${name} was made: ${ops.length === 1 ? "one edit" : `${ops.length} edits as one step`}, which Undo takes back`);
    if (box) p.area?.(box);
  };

  // ---- a place chosen on the map: the next click on the ground ----
  useEffect(() => {
    const c = p.canvas();
    if (!c || !picking || !open) return;
    const stop = (e: Event) => (e.preventDefault(), e.stopImmediatePropagation());
    // Taken at the document, before the map's own tools (the terrain's listens above the canvas): the click chooses the
    // place and does nothing else.
    const down = (e: PointerEvent) => {
      if (e.button !== 0 || e.target !== c) return;
      stop(e);
      const aimed = p.aim(e), on = aimed && groundUnder(aimed, map);
      if (!on) return p.say("That is not on the map's ground.");
      if (picking === "middle") (set({ x: Math.round(on.x * 10) / 10, z: Math.round(on.z * 10) / 10 }), setPlaced(true));
      else set({ to: [Math.round(on.x * 10) / 10, Math.round(on.z * 10) / 10] });
      setPicking(null);
    };
    const swallow = (e: MouseEvent) => e.button === 0 && e.target === c && stop(e);
    const escape = (e: KeyboardEvent) => e.key === "Escape" && setPicking(null);
    document.addEventListener("pointerdown", down, true);
    document.addEventListener("click", swallow, true);
    window.addEventListener("keydown", escape);
    c.style.cursor = "crosshair";
    return () => (document.removeEventListener("pointerdown", down, true), document.removeEventListener("click", swallow, true), window.removeEventListener("keydown", escape), void (c.style.cursor = ""));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [picking, map, open]);

  // ---- what is drawn over the map: where it would be, and a plan's lines ----
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !open || !placed) return;
    const o = overlay(), ring = (r: number) => Array.from({ length: 48 }, (_, k): [number, number] => [Math.sin((k / 24) * Math.PI) * r, Math.cos((k / 24) * Math.PI) * r]);
    const seen = (x: number, z: number) => map.shownFloor(x, z, Infinity); // (on the plan's ground, where one is drawn)
    o.line(outlinePoints(seen, ask.x, ask.z, ring(ask.radius)), COLOURS.brush, true);
    o.dots(pathPoints(seen, ask.to && kind.second ? [[ask.x, ask.z], [ask.to[0], ask.to[1]]] : [[ask.x, ask.z]]).ends, COLOURS.chosen, 9);
    for (const l of plan?.lines ?? []) o.line(pathPoints(seen, l.points).path, COLOURS.line);
    stage.scene.add(o.group);
    stage.draw();
    return () => (stage.scene.remove(o.group), o.clear(), stage.draw());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, placed, ask.x, ask.z, ask.radius, ask.to?.[0], ask.to?.[1], kind.second, plan, map]);

  const models = (role: Role) => ask.models[role] ?? [];
  const setModels = (role: Role, next: Model[]) => set({ models: { ...ask.models, [role]: next } });
  /** The models this map uses most, for every kind of model the chosen kind places that has none yet. */
  const fill = (k: GenKind, all = false) => {
    const next = { ...ask.models };
    for (const role of GEN_KINDS[k].takes) if (all || !(next[role] ?? []).some((m) => m.name.trim())) next[role] = mostUsed(p.doc?.placements ?? [], role, map.terrain ? 4 : 6);
    return next;
  };
  const choose = (k: GenKind) => set({ kind: k, models: fill(k), ...(GEN_KINDS[k].amount ? { amount: GEN_KINDS[k].amount!.first } : {}), ...(k === "river" ? { width: 16 } : k === "road" || k === "village" || k === "city" ? { width: 8 } : {}) });

  if (!open)
    return p.tool ? null : (
      <Button icon={Wand2} onClick={() => setOpen(true)} title="Makes a forest, a mountain, a village and more from the client's models: looked at first, then kept as one edit">
        Generator
      </Button>
    );
  return (
    <Float tool={p.tool} title="Generator">
      <section aria-label="Generator" className={p.tool ? "flex w-80 flex-col gap-2 p-2 text-xs text-text-1" : "flex max-h-[70vh] w-80 flex-col gap-2 overflow-y-auto rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1"}>
        {!p.tool && (
          <header className="flex items-center justify-between">
            <h2 className="text-sm font-medium text-text-0">Generator</h2>
            <IconButton icon={X} label="Close the generator" onClick={() => setOpen(false)} />
          </header>
        )}
        <label className="flex items-center gap-2">
          <span className="w-28 shrink-0">What to make</span>
          <select aria-label="What to make" value={kinds.includes(ask.kind) ? ask.kind : ""} onChange={(e) => choose(e.target.value as GenKind)} className={`${field} flex-1`}>
            {!kinds.includes(ask.kind) && <option value="">Choose</option>}
            {kinds.map((k) => <option key={k} value={k}>{GEN_KINDS[k].label}</option>)}
          </select>
        </label>

        <div className="flex flex-col gap-1" role="group" aria-label="Where it is made">
          <div className="flex flex-wrap items-center gap-1">
            <Button onClick={() => setPicking(picking === "middle" ? null : "middle")} title="The next click on the map's ground is its middle (a road's or a river's start). Escape leaves it.">{picking === "middle" ? "Now click the ground" : kind.second === true || ask.kind === "river" ? "Choose its start" : "Choose its place"}</Button>
            <span aria-label="Its place" className="font-mono text-text-0">{placed ? `${ask.x}, ${ask.z}` : "not chosen"}</span>
          </div>
          {kind.second && (
            <div className="flex flex-wrap items-center gap-1">
              <Button onClick={() => setPicking(picking === "to" ? null : "to")} title="The next click on the map's ground is where it runs to">{picking === "to" ? "Now click the ground" : "Choose where it runs to"}</Button>
              <span aria-label="Where it runs to" className="font-mono text-text-0">{ask.to ? `${ask.to[0]}, ${ask.to[1]}` : kind.second === true ? "not chosen" : "its own way"}</span>
              {ask.to && kind.second === "may" && <Button onClick={() => set({ to: null })}>Its own way</Button>}
            </div>
          )}
          {ask.kind !== "road" && <Num label={ask.kind === "river" ? "Runs as far as" : "Reaches"} value={ask.radius} min={LEAST_RADIUS} max={MOST_RADIUS} step={1} onChange={(radius) => set({ radius })} unit="units from there" />}
          {kind.amount && <Num label={kind.amount.label} value={ask.amount} min={kind.amount.least} max={MOST_AMOUNT} step={0.5} onChange={(amount) => set({ amount })} unit="units" />}
          {(ask.kind === "road" || ask.kind === "river" || ask.kind === "village" || ask.kind === "city") && <Num label={ask.kind === "river" ? "Width" : "Street width"} value={ask.width} min={1} max={512} step={1} onChange={(width) => set({ width })} unit="units" />}
          {(ask.kind === "road" || ask.kind === "village" || ask.kind === "city" || ask.kind === "arena") && (
            <label className="flex items-center gap-2">
              <span className="w-28 shrink-0">{ask.kind === "arena" ? "Floor" : "Road ground"}</span>
              <select aria-label="The ground slot it is painted with" value={ask.slot ?? ""} onChange={(e) => set({ slot: e.target.value === "" ? null : Number(e.target.value) })} className={field}>
                <option value="">As it is</option>
                {Array.from({ length: 8 }, (_, k) => <option key={k} value={k}>Slot {k + 1}</option>)}
              </select>
            </label>
          )}
          <label className="flex items-center gap-2">
            <span className="w-28 shrink-0">Seed</span>
            <input type="number" step={1} value={ask.seed} aria-label="Seed" onChange={(e) => Number.isFinite(e.target.valueAsNumber) && set({ seed: Math.trunc(e.target.valueAsNumber) })} className={`${field} w-24 font-mono`} />
            <Button onClick={() => set({ seed: Math.floor(Math.random() * 1_000_000) })} title="Another seed: another plan of the same kind. The same seed always gives the same plan.">New seed</Button>
          </label>
        </div>

        {kind.takes.length > 0 && (
          <div className="flex flex-col gap-1" role="group" aria-label="The client's models it places">
            <div className="flex items-center justify-between">
              <h3 className="font-medium text-text-0">The client's models it places</h3>
              <Button onClick={() => set({ models: fill(ask.kind, true) })} title="Takes, for each kind of model, the ones this map already uses most">This map's own</Button>
            </div>
            {kind.takes.map((role) => (
              <div key={role} className="flex flex-col gap-0.5" role="group" aria-label={ROLES[role]}>
                <span className="text-text-2">{ROLES[role]}{kind.needs.includes(role) ? "" : " (none: left out)"}</span>
                {models(role).map((m, i) => (
                  <div key={i} className="flex items-center gap-1">
                    <select aria-label={`${ROLES[role]}: placement list ${i + 1}`} value={m.list} onChange={(e) => setModels(role, models(role).map((x, k) => (k === i ? { list: e.target.value, name: "" } : x)))} className={`${field} w-24`}>
                      {LISTS.map((l, k) => <option key={k} value={`place${k}`}>{l}</option>)}
                    </select>
                    <input list={`gen-${role}-${i}`} aria-label={`${ROLES[role]}: model ${i + 1}`} placeholder="Model file" value={m.name} onChange={(e) => setModels(role, models(role).map((x, k) => (k === i ? { ...x, name: e.target.value } : x)))} className={`${field} min-w-0 flex-1`} />
                    <datalist id={`gen-${role}-${i}`}>{names(m.list).map((n) => <option key={n} value={n} />)}</datalist>
                    <IconButton icon={X} label={`Take ${m.name || "this model"} out`} onClick={() => setModels(role, models(role).filter((_, k) => k !== i))} />
                  </div>
                ))}
                {models(role).length < 16 && <Button onClick={() => setModels(role, [...models(role), { list: ROLE_LIST[role], name: "" }])}>Add a model</Button>}
              </div>
            ))}
            {(ask.kind === "forest" || ask.kind === "island" || ask.kind === "village" || ask.kind === "city" || ask.kind === "dungeon") && <Num label="Density" value={ask.density} min={0} max={400} step={1} onChange={(density) => set({ density })} unit="on 100 by 100 units" />}
            <Num label={ask.kind === "village" || ask.kind === "city" ? "House to house" : "Apart by"} value={ask.spacing} min={1} max={512} step={1} onChange={(spacing) => set({ spacing })} unit="units" />
            {ask.kind === "dungeon" && <Switch on={ask.byWalls} onChange={(byWalls) => set({ byWalls })} title="Each stands where the floor ends within reach, turned into the room; off: anywhere on the floor">By the walls only</Switch>}
            {ask.kind === "camp" && p.area && <Switch on={withArea} onChange={setWithArea} title="After Apply, a new monster area of the server's map is added over the camp: an empty one, or a copy of the area that is selected. It is an edit of the server's half, with its own Undo.">Add a monster area over it</Switch>}
          </div>
        )}

        {kind.takes.length > 0 || ask.kind === "road" ? (
          <div className="flex flex-col gap-1" role="group" aria-label="Where a place may stand">
            <h3 className="font-medium text-text-0">{ask.kind === "road" ? "What the road keeps to" : "Where a place may stand"}</h3>
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={ask.steepest !== null} onChange={(e) => set({ steepest: e.target.checked ? 30 : null })} aria-label="Limit the slope" />
              <span className="w-24 shrink-0">Slope up to</span>
              <input type="number" min={0} max={90} step={1} disabled={ask.steepest === null} value={ask.steepest ?? 30} aria-label="Steepest slope" onChange={(e) => Number.isFinite(e.target.valueAsNumber) && set({ steepest: Math.min(90, Math.max(0, e.target.valueAsNumber)) })} className={`${field} w-16 font-mono`} />
              <span className="text-text-2">degrees</span>
            </label>
            {ask.kind !== "road" && (
              <label className="flex items-center gap-2">
                <input type="checkbox" checked={ask.heights !== null} onChange={(e) => set({ heights: e.target.checked ? [Math.floor((floor(ask.x, ask.z) ?? 0) - 20), Math.ceil((floor(ask.x, ask.z) ?? 0) + 20)] : null })} aria-label="Limit the height" />
                <span className="w-24 shrink-0">Height from</span>
                <input type="number" step={1} disabled={!ask.heights} value={ask.heights?.[0] ?? 0} aria-label="Lowest ground" onChange={(e) => Number.isFinite(e.target.valueAsNumber) && set({ heights: [e.target.valueAsNumber, ask.heights?.[1] ?? 0] })} className={`${field} w-16 font-mono`} />
                <span>to</span>
                <input type="number" step={1} disabled={!ask.heights} value={ask.heights?.[1] ?? 0} aria-label="Highest ground" onChange={(e) => Number.isFinite(e.target.valueAsNumber) && set({ heights: [ask.heights?.[0] ?? 0, e.target.valueAsNumber] })} className={`${field} w-16 font-mono`} />
              </label>
            )}
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={ask.clearBy !== null} onChange={(e) => set({ clearBy: e.target.checked ? 2 : null })} aria-label="Keep clear of what stands there" />
              <span className="w-24 shrink-0">Clear of things by</span>
              <input type="number" min={0} max={200} step={0.5} disabled={ask.clearBy === null} value={ask.clearBy ?? 2} aria-label="Clear of what stands there by" onChange={(e) => Number.isFinite(e.target.valueAsNumber) && set({ clearBy: Math.min(200, Math.max(0, e.target.valueAsNumber)) })} className={`${field} w-16 font-mono`} />
              <span className="text-text-2">units</span>
            </label>
            {ask.kind !== "road" && <Num label="Clear of paths by" value={ask.pathClear} min={0} max={200} step={0.5} onChange={(pathClear) => set({ pathClear })} unit="units from a road's or river's edge" />}
          </div>
        ) : null}

        <div className="flex flex-wrap items-center gap-1">
          <Button disabled={applying} onClick={() => void preview()} title="Draws the plan on the map and says what it would do. Nothing is changed yet.">{plan ? "Preview again" : "Preview"}</Button>
          <Button tone="primary" disabled={!plan || applying} onClick={() => void apply()} title="Keeps the plan as one edit of the client's map: one Undo takes it back">Apply</Button>
          <Button disabled={!plan || applying} onClick={() => drop()} title="Takes the plan off the map: nothing was changed">Throw away</Button>
        </div>
        {problem && <p role="alert" className="text-warn">{problem}</p>}
        {plan && (
          <ul aria-label="What the plan would do" className="flex flex-col gap-0.5 border-t border-line pt-1">
            <li className="font-medium text-text-0">{plan.name}, not kept yet:</li>
            {plan.words.map((w, i) => <li key={i}>{w}</li>)}
          </ul>
        )}
      </section>
    </Float>
  );
}
