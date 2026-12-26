// The modifiers of the active object and the curve of a curve object: what is built on its mesh without changing
// it (scene_doc_built.rs). A row a modifier, in the order they are built; each is switched for the view and for the
// export, moved, copied, removed, and set in numbers. What is typed is shown in the view as the studio would build
// it, with no step made; the step is made by "Set" or Enter, and Escape gives the boxes back what the scene has.
// A bake is looked at first: what the object's mesh would become, and what would be said of it.

import { useEffect, useState, type Dispatch, type KeyboardEvent, type SetStateAction } from "react";
import { ArrowDown, ArrowUp, ChevronDown, ChevronRight, Copy, Trash2 } from "lucide-react";
import type { BuiltSaid, Modifier, SceneObject, SceneOp } from "../../../lib/legacy/sceneApi";
import { Button, IconButton, cx } from "../../../components/ui/primitives";
import { BOX, Chip } from "../edit3d/EditorAside";
import { Section } from "./ObjectPanel";
import type { Asked } from "./sceneRules";
import { AXIS_NAMES, BOOLEAN_HOWS, DEFORM_HOWS, MOD_BOXES, MOD_KINDS, addAsked, curveSetAsked, curveWithPoint, moveAsked, othersFor, rowSaid, setAsked, shapeWords, textsFor, textsForCurve, typeCurve, typeStack, type CurveTexts, type ShapeTexts, type TypedCurve, type TypedStack } from "./stackRules";

/** What a step on the stack would build, as the studio answered the look: what it said, or why it would be refused. */
export type Looked = { object: number; op: SceneOp; said: BuiltSaid | null; why: string | null };

interface Props {
  objects: SceneObject[];
  o: SceneObject;
  busy: boolean;
  /** Makes what was asked for a step, or says why it cannot be asked; whether it was made. */
  ask: (asked: Asked) => Promise<boolean>;
  /** What the view's building said of this object as it is; null until it is built. */
  built: BuiltSaid | null;
  typed: TypedStack | null;
  setTyped: Dispatch<SetStateAction<TypedStack | null>>;
  typedCurve: TypedCurve | null;
  setTypedCurve: Dispatch<SetStateAction<TypedCurve | null>>;
  /** Shows in the view what `op` would build, with no step made; null: shows the object as it is again. */
  look: (op: SceneOp | null) => void;
  looked: Looked | null;
}

const SMALL = "text-2xs text-text-2";
const count = (n: number, one: string) => `${n.toLocaleString("en-US")} ${one}${n === 1 ? "" : "s"}`;

/** Enter makes the step, Escape gives the boxes back what the scene has. Neither goes on to the scene's own keys. */
const boxKeys = (make: () => void, drop: () => void) => (e: KeyboardEvent<HTMLElement>) => {
  if (e.key !== "Enter" && e.key !== "Escape") return;
  e.preventDefault();
  e.stopPropagation();
  if (e.key === "Enter") make();
  else drop();
};

function ModifierBoxes({ objects, o, m, texts, type, make, drop, disabled }: { objects: SceneObject[]; o: SceneObject; m: Modifier; texts: ShapeTexts; type: (next: ShapeTexts) => void; make: () => void; drop: () => void; disabled: boolean }) {
  const boxes = MOD_BOXES[m.shape.kind];
  const keys = boxKeys(make, drop);
  const hows = m.shape.kind === "boolean" ? BOOLEAN_HOWS : m.shape.kind === "deform" ? DEFORM_HOWS : null;
  const others = othersFor(objects, o.id);
  return (
    <div className="mt-1.5 space-y-1.5" onKeyDown={keys}>
      {hows && (
        <div role="group" aria-label={`${m.name}: how`} className="flex flex-wrap gap-1">
          {hows.map((h) => (
            <Chip key={h.how} on={texts.how === h.how} title={h.title} disabled={disabled} onClick={() => type({ ...texts, how: h.how })}>{h.label}</Chip>
          ))}
        </div>
      )}
      {(m.shape.kind === "mirror" || m.shape.kind === "deform") && (
        <div role="group" aria-label={`${m.name}: axis`} className="flex items-center gap-1">
          <span className={cx(SMALL, "mr-1")}>{m.shape.kind === "mirror" ? "Across" : "Along"}</span>
          {AXIS_NAMES.map((name, k) => (
            <Chip key={name} on={texts.axis === k} disabled={disabled} title={`The mesh's own ${name} axis`} onClick={() => type({ ...texts, axis: k })}>{name}</Chip>
          ))}
        </div>
      )}
      {(m.shape.kind === "boolean" || m.shape.kind === "shrinkwrap") && (
        <select aria-label={`${m.name}: the other object`} disabled={disabled} className="h-7 w-full rounded-sm border border-line-strong bg-bg-2 px-1.5 text-xs text-text-0 outline-none focus:border-gold" value={texts.other ?? ""} onChange={(e) => type({ ...texts, other: e.target.value === "" ? null : Number(e.target.value) })}>
          {(texts.other === null || !others.some((x) => x.id === texts.other)) && <option value={texts.other ?? ""}>{texts.other === null ? "Choose an object" : "An object that is gone"}</option>}
          {others.map((x) => (
            <option key={x.id} value={x.id}>{x.name}</option>
          ))}
        </select>
      )}
      {boxes.length > 0 && (
        <div className={cx("grid gap-1.5", boxes.length === 1 ? "grid-cols-1" : boxes.length === 2 ? "grid-cols-2" : "grid-cols-3")}>
          {boxes.map((box, k) => (
            <label key={box.label} className="min-w-0" title={box.title}>
              <span className={cx(SMALL, "block truncate")}>{box.label}</span>
              <input aria-label={`${m.name} ${box.label}`} inputMode="decimal" disabled={disabled} className={BOX} value={texts.numbers[k] ?? ""} onChange={(e) => type({ ...texts, numbers: boxes.map((_, j) => (j === k ? e.target.value : (texts.numbers[j] ?? ""))) })} />
            </label>
          ))}
        </div>
      )}
      {m.shape.kind === "subdivide" && (
        <label className="flex items-center gap-1.5" title="On: the surface is rounded as it is cut. Off: the faces stay flat.">
          <input type="checkbox" aria-label={`${m.name}: rounded`} disabled={disabled} checked={texts.smooth} onChange={(e) => type({ ...texts, smooth: e.target.checked })} />
          Rounded
        </label>
      )}
    </div>
  );
}

function CurveBoxes({ texts, type, make, drop, disabled }: { texts: CurveTexts; type: (next: CurveTexts) => void; make: () => void; drop: () => void; disabled: boolean }) {
  const point = (i: number, over: Partial<CurveTexts["points"][number]>) => type({ ...texts, points: texts.points.map((p, j) => (j === i ? { ...p, ...over } : p)) });
  return (
    <div className="space-y-1.5" onKeyDown={boxKeys(make, drop)}>
      <p className={SMALL}>Points, in the object's own numbers: X, Y, Z and how wide the tube is there (times the radius)</p>
      {texts.points.map((p, i) => (
        <div key={i} role="group" aria-label={`Point ${i + 1}`} data-curve-point={i} className="flex items-center gap-1">
          <span className="w-4 shrink-0 text-right tabular text-text-2">{i + 1}</span>
          {AXIS_NAMES.map((name, k) => (
            <input key={name} aria-label={`Point ${i + 1} ${name}`} title={name} inputMode="decimal" disabled={disabled} className={BOX} value={p.at[k] ?? ""} onChange={(e) => point(i, { at: AXIS_NAMES.map((_, j) => (j === k ? e.target.value : (p.at[j] ?? ""))) })} />
          ))}
          <input aria-label={`Point ${i + 1} width`} title="Width, times the radius" inputMode="decimal" disabled={disabled} className={cx(BOX, "w-10 shrink-0")} value={p.width} onChange={(e) => point(i, { width: e.target.value })} />
          <input type="checkbox" aria-label={`Point ${i + 1}: the line bends through it`} title="On: the line bends through the point. Off: it turns there sharply." disabled={disabled} checked={p.smooth} onChange={(e) => point(i, { smooth: e.target.checked })} />
          <IconButton icon={ChevronDown} label={`Add a point after point ${i + 1}`} disabled={disabled} onClick={() => type(curveWithPoint(texts, i))} />
          <IconButton icon={Trash2} label={`Take point ${i + 1} away`} disabled={disabled || texts.points.length <= 2} onClick={() => type({ ...texts, points: texts.points.filter((_, j) => j !== i) })} />
        </div>
      ))}
      <div className="grid grid-cols-3 gap-1.5">
        {([["radius", "Radius", "Half the tube's width"], ["sides", "Sides", "How many sides the tube has round (3 to 64)"], ["steps", "Steps", "How many pieces the line between two points is drawn in (1 to 64)"]] as const).map(([key, label, title]) => (
          <label key={key} className="min-w-0" title={title}>
            <span className={cx(SMALL, "block truncate")}>{label}</span>
            <input aria-label={`Curve ${label.toLowerCase()}`} inputMode="decimal" disabled={disabled} className={BOX} value={texts[key]} onChange={(e) => type({ ...texts, [key]: e.target.value })} />
          </label>
        ))}
      </div>
      <div className="flex flex-wrap gap-x-3 gap-y-1">
        <label className="flex items-center gap-1.5" title="On: the line goes on from the last point to the first.">
          <input type="checkbox" aria-label="Curve: closed" disabled={disabled} checked={texts.closed} onChange={(e) => type({ ...texts, closed: e.target.checked })} />
          Closed
        </label>
        <label className="flex items-center gap-1.5" title="On: each end of an open tube is closed with a face.">
          <input type="checkbox" aria-label="Curve: ends closed" disabled={disabled || texts.closed} checked={texts.caps} onChange={(e) => type({ ...texts, caps: e.target.checked })} />
          Ends closed
        </label>
      </div>
    </div>
  );
}

/** What a look answered, under the boxes it was asked from. */
function LookedLine({ looked, op }: { looked: Looked | null; op: SceneOp["op"] }) {
  if (!looked || looked.op.op !== op) return null;
  if (looked.why) return <p role="alert" data-looked="refused" className="mt-1 text-2xs text-warn">{looked.why}</p>;
  if (!looked.said) return <p role="status" data-looked="asking" className={cx(SMALL, "mt-1")}>Building what this would be…</p>;
  const { said } = looked;
  return (
    <div role="status" data-looked={said.failed ? "failed" : "shown"} className="mt-1 text-2xs">
      <p className="text-text-1">Shown in the view, not made yet: {count(said.triangles, "triangle")}.</p>
      {said.failed && <p className="text-warn">{said.failed.text}</p>}
      {said.notes.map((n, i) => (
        <p key={i} className="text-text-2">{n.text}</p>
      ))}
    </div>
  );
}

/** The modifiers of the active object, and its curve when it is one. */
export function StackPanel({ objects, o, busy, ask, built, typed, setTyped, typedCurve, setTypedCurve, look, looked }: Props) {
  const [open, setOpen] = useState<number | null>(null);
  const [openLast, setOpenLast] = useState(false);
  const [baking, setBaking] = useState(false);
  const [said, setSaid] = useState<string | null>(null);
  const mods = o.modifiers;
  const last = mods[mods.length - 1]?.id ?? null;
  // A modifier that was just added is the one whose boxes are open.
  useEffect(() => {
    if (!openLast) return;
    setOpen(last);
    setOpenLast(false);
  }, [openLast, last]);
  // Another object, or a stack that changed: a review of a bake was of what is no longer there.
  const stackKey = `${o.id}:${JSON.stringify(mods)}:${JSON.stringify(o.curve)}`;
  useEffect(() => {
    setBaking(false);
    setSaid(null);
  }, [stackKey]);

  if (o.mesh === null && o.curve === null) return null;
  const locked = o.locked;
  const off = busy || locked;
  const step = (asked: Asked) => {
    if ("why" in asked) return (setSaid(asked.why), Promise.resolve(false));
    setSaid(null);
    return ask(asked);
  };
  const op = (made: SceneOp) => void step({ op: made });

  // What is typed over a modifier is shown as it would be built, when the boxes hold a modifier that can be asked.
  const typeMod = (m: Modifier) => (next: ShapeTexts) => {
    const t = typeStack(o, m, next);
    setTyped(t);
    setBaking(false);
    const asked = t ? setAsked(o, m, next) : null;
    setSaid(asked && "why" in asked ? asked.why : null);
    look(asked && "op" in asked ? asked.op : null);
  };
  const dropMod = () => {
    setTyped(null);
    setSaid(null);
    look(null);
  };
  const makeMod = (m: Modifier) => () => void step(setAsked(o, m, textsFor(o, m, typed))).then((ok) => ok && dropMod());

  const curve = textsForCurve(o, typedCurve);
  const typeCurveBoxes = (next: CurveTexts) => {
    const t = typeCurve(o, next);
    setTypedCurve(t);
    setBaking(false);
    const asked = t ? curveSetAsked(o, next) : null;
    setSaid(asked && "why" in asked ? asked.why : null);
    look(asked && "op" in asked ? asked.op : null);
  };
  const dropCurve = () => {
    setTypedCurve(null);
    setSaid(null);
    look(null);
  };
  const makeCurve = () => curve && void step(curveSetAsked(o, curve)).then((ok) => ok && dropCurve());

  const bakeOp: SceneOp = { op: "modBake", object: o.id };
  const review = () => {
    setTyped(null);
    setTypedCurve(null);
    setSaid(null);
    setBaking(true);
    look(bakeOp);
  };
  const endReview = () => {
    setBaking(false);
    look(null);
  };
  const bakeLooked = baking && looked?.op.op === "modBake" ? looked : null;
  const bakeWord = o.curve && mods.length === 0 ? "Turn into a mesh" : "Bake";

  return (
    <>
      {curve && (
        <Section title="Curve">
          <CurveBoxes texts={curve} type={typeCurveBoxes} make={makeCurve} drop={dropCurve} disabled={off} />
          <LookedLine looked={looked} op="curveSet" />
          <div className="mt-2 flex justify-end gap-1.5">
            {typedCurve?.object === o.id && <Button type="button" tone="ghost" onClick={dropCurve} title="Gives the boxes back what the scene has (Esc)">Reset</Button>}
            <Button type="button" disabled={off || typedCurve?.object !== o.id} onClick={makeCurve} title={locked ? "It is locked: unlock it first" : "Makes the curve what the boxes say, as one step (Enter)"}>Set the curve</Button>
          </div>
        </Section>
      )}
      <Section title="Modifiers">
        <p className={cx(SMALL, "mb-1.5")}>Built on its mesh in this order, for the view and for the export. Its own mesh stays as it is until a bake.</p>
        {mods.length === 0 && <p className="mb-1.5 text-text-2">It has none.</p>}
        <ol aria-label="The modifiers, in the order they are built" className="space-y-1">
          {mods.map((m, at) => {
            const isOpen = open === m.id;
            const row = rowSaid(m, built);
            const texts = textsFor(o, m, typed);
            const isTyped = typed?.object === o.id && typed.modifier === m.id;
            return (
              <li key={m.id} data-mod-row={m.id} data-mod-kind={m.shape.kind} data-mod-state={row.state} className={cx("rounded-sm border px-1.5 py-1", row.state === "failed" ? "border-warn/60" : "border-line-strong", "bg-bg-2")}>
                <div className="flex items-center gap-0.5">
                  <button type="button" aria-expanded={isOpen} aria-label={`${m.name}: ${isOpen ? "fold its numbers away" : "show its numbers"}`} className="flex min-w-0 flex-1 items-center gap-1 text-left" onClick={() => setOpen(isOpen ? null : m.id)}>
                    {isOpen ? <ChevronDown size={13} className="shrink-0" /> : <ChevronRight size={13} className="shrink-0" />}
                    <span className="shrink-0 font-semibold text-text-0">{at + 1}. {m.name}</span>
                    <span className="min-w-0 truncate text-text-2" title={shapeWords(m.shape, objects)}>{shapeWords(m.shape, objects)}</span>
                  </button>
                  <IconButton icon={ArrowUp} label={`Build ${m.name} one place earlier`} disabled={off || at === 0} onClick={() => void step(moveAsked(o, m.id, -1))} />
                  <IconButton icon={ArrowDown} label={`Build ${m.name} one place later`} disabled={off || at === mods.length - 1} onClick={() => void step(moveAsked(o, m.id, 1))} />
                  <IconButton icon={Copy} label={`A second ${m.name} like this one, right after it`} disabled={off} onClick={() => op({ op: "modCopy", object: o.id, modifier: m.id })} />
                  <IconButton icon={Trash2} label={`Remove ${m.name}. Undo brings it back.`} disabled={off} onClick={() => op({ op: "modRemove", object: o.id, modifier: m.id })} />
                </div>
                <div className="mt-0.5 flex items-center gap-3 pl-4">
                  <label className="flex items-center gap-1" title="On: the view draws the object with it. Off: the view leaves it out; the export is not changed by this.">
                    <input type="checkbox" aria-label={`${m.name}: built in the view`} disabled={off} checked={m.view} onChange={(e) => op({ op: "modSwitch", object: o.id, modifier: m.id, view: e.target.checked, export: null })} />
                    View
                  </label>
                  <label className="flex items-center gap-1" title="On: the game's file is written with it. Off: the file is written without it; the view is not changed by this.">
                    <input type="checkbox" aria-label={`${m.name}: built for the export`} disabled={off} checked={m.export} onChange={(e) => op({ op: "modSwitch", object: o.id, modifier: m.id, view: null, export: e.target.checked })} />
                    Export
                  </label>
                  {m.view !== m.export && <span className="text-2xs text-warn" title="The view and the export differ here: the game's file is not what the view shows.">differs</span>}
                </div>
                {row.lines.map((text, i) => (
                  <p key={i} data-mod-said className={cx("mt-0.5 pl-4 text-2xs", row.state === "failed" ? "text-warn" : "text-text-2")}>{text}</p>
                ))}
                {isOpen && (
                  <>
                    <ModifierBoxes objects={objects} o={o} m={m} texts={texts} type={typeMod(m)} make={makeMod(m)} drop={dropMod} disabled={off} />
                    {isTyped && <LookedLine looked={looked} op="modSet" />}
                    {m.shape.kind === "triangulate" ? (
                      <p className={cx(SMALL, "mt-1")}>It has no numbers to set.</p>
                    ) : (
                      <div className="mt-1.5 flex justify-end gap-1.5">
                        {isTyped && <Button type="button" tone="ghost" onClick={dropMod} title="Gives the boxes back what the scene has (Esc)">Reset</Button>}
                        <Button type="button" disabled={off || !isTyped} onClick={makeMod(m)} title={locked ? "It is locked: unlock it first" : "Makes the modifier what the boxes say, as one step (Enter)"}>Set</Button>
                      </div>
                    )}
                  </>
                )}
              </li>
            );
          })}
        </ol>
        {said && <p role="alert" data-stack-said className="mt-1.5 text-2xs text-warn">{said}</p>}
        {built && built.failed === null && mods.some((m) => m.view) && <p data-stack-built className={cx(SMALL, "mt-1.5")}>The view draws {count(built.triangles, "triangle")}.</p>}
        <p className={cx(SMALL, "mt-2 mb-1")}>Add</p>
        <div role="group" aria-label="Add a modifier" className="flex flex-wrap gap-1">
          {MOD_KINDS.map((k) => (
            <Chip key={k.kind} on={false} disabled={off} title={locked ? "It is locked: unlock it first" : k.title} onClick={() => void step(addAsked(objects, o, k.kind)).then((ok) => ok && setOpenLast(true))}>{k.label}</Chip>
          ))}
        </div>
        {(mods.length > 0 || o.curve) && (
          <div className="mt-2 border-t border-line pt-2">
            {!baking ? (
              <div className="flex items-center justify-between gap-2">
                <span className={SMALL}>{o.curve ? "Makes what is built a mesh of points and faces to edit. The curve and the modifiers go; Undo brings them back." : "Makes what the modifiers build the object's own mesh. The modifiers go; Undo brings them back."}</span>
                <Button type="button" disabled={off} onClick={review} title={locked ? "It is locked: unlock it first" : "Shows what the mesh would become before anything is made"}>{bakeWord}…</Button>
              </div>
            ) : (
              <div role="group" aria-label={`${bakeWord}: what it would make`} data-bake-review>
                {!bakeLooked ? (
                  <p role="status" className={SMALL}>Building what the mesh would become…</p>
                ) : bakeLooked.why ? (
                  <p role="alert" data-bake="refused" className="text-2xs text-warn">{bakeLooked.why}</p>
                ) : bakeLooked.said ? (
                  <div data-bake="shown" className="text-2xs">
                    <p className="text-text-0">The mesh would have {count(bakeLooked.said.points, "point")}, {count(bakeLooked.said.faces, "face")} and {count(bakeLooked.said.triangles, "triangle")}. It is shown in the view.</p>
                    {bakeLooked.said.notes.map((n, i) => (
                      <p key={i} className="text-text-2">{n.text}</p>
                    ))}
                  </div>
                ) : (
                  <p role="status" className={SMALL}>Building what the mesh would become…</p>
                )}
                <div className="mt-1.5 flex justify-end gap-1.5">
                  <Button type="button" tone="ghost" onClick={endReview}>Cancel</Button>
                  <Button type="button" tone="primary" disabled={off || !bakeLooked?.said} onClick={() => void step({ op: bakeOp }).then((ok) => ok && endReview())}>{bakeWord}</Button>
                </div>
              </div>
            )}
          </div>
        )}
      </Section>
    </>
  );
}
