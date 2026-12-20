// The second row over a server map's 3D view: how the handles are set (their directions, the grid, the angle step,
// moving over the ground, the pivot), numbers typed to move or turn what is chosen, lining up and spreading, and
// choosing by a rule, hiding and locking. Each control does its thing at once; nothing here keeps a value of the map.

import { useState } from "react";
import { cx } from "../../../components/ui/primitives";
import { ANGLE_PRESETS, ANGLE_RANGE, GRID_PRESETS, GRID_RANGE, typedStep, type AlignTo, type AxisKey, type TransformSettings } from "./transform";
import type { Marquee, Mode } from "./useMapTools";

type Tools = {
  mode: Mode;
  setMode: (m: Mode) => void;
  count: number;
  marquee: Marquee;
  setMarquee: (m: Marquee) => void;
  pivot: unknown;
  setPivot: (at: null) => void;
  moveTyped: (dx: number, dy: number, dz: number) => void;
  turnTyped: (axis: AxisKey, degrees: number) => void;
  align: (axis: AxisKey, to: AlignTo) => void;
  distribute: (axis: AxisKey) => void;
  toGround: (slope: boolean) => void;
  selectByName: (text: string) => void;
  selectKind: (key: string) => void;
  selectRadius: (radius: number) => void;
  invert: () => void;
  hide: () => void;
  isolate: () => void;
  showAll: () => void;
  lock: () => void;
  unlockAll: () => void;
  hiddenCount: number;
  lockedCount: number;
};

const tab = (on: boolean) => cx("h-6 rounded-xs px-2 text-2xs font-medium", on ? "bg-bg-3 text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0");
const act = "h-6 rounded-xs px-1.5 text-2xs text-text-1 hover:bg-bg-3 hover:text-text-0 disabled:cursor-not-allowed disabled:text-text-3";
const field = "h-6 rounded-sm border border-line bg-bg-0 px-1 font-mono text-2xs text-text-0";
const group = "flex shrink-0 items-center gap-0.5 rounded-sm border border-line bg-bg-1 p-0.5";
const word = "px-1 text-2xs text-text-2";
const AXES: AxisKey[] = ["x", "y", "z"];

/** A step chosen from its presets, or typed: a typed text that is no step in range stays, marked, and changes nothing. */
function Step({ label, unit, value, presets, range, set, title }: { label: string; unit: string; value: number; presets: readonly number[]; range: readonly [number, number]; set: (v: number) => void; title: string }) {
  const [text, setText] = useState<string | null>(null);
  const bad = text !== null && typedStep(text, range) === null;
  const keep = () => {
    const v = text === null ? null : typedStep(text, range);
    if (v !== null) (set(v), setText(null));
  };
  return (
    <label className="flex items-center gap-0.5" title={title}>
      <span className={word}>{label}</span>
      <select aria-label={`${label}: presets`} className={field} value={presets.includes(value) ? String(value) : ""} onChange={(e) => e.target.value && (set(Number(e.target.value)), setText(null))}>
        {!presets.includes(value) && <option value="">{value}{unit}</option>}
        {presets.map((p) => <option key={p} value={p}>{p}{unit}</option>)}
      </select>
      <input
        aria-label={`${label}: typed`} aria-invalid={bad} inputMode="decimal" className={cx(field, "w-12", bad && "border-err!")} value={text ?? String(value)}
        title={bad ? `Not a number from ${range[0]} to ${range[1]}: nothing was changed. Escape puts the value back` : title}
        onChange={(e) => setText(e.target.value)} onBlur={keep}
        onKeyDown={(e) => {
          if (e.key === "Enter") keep();
          else if (e.key === "Escape") setText(null);
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      />
    </label>
  );
}

/** A number typed for a thing done once; null while it is none. */
const typed = (text: string): number | null => (text.trim() !== "" && Math.abs(Number(text)) <= TYPED_MOST ? Number(text) : null);
/** The largest number taken: far past any map's size (an old client's field is 1,024 or 2,048 steps wide). */
const TYPED_MOST = 100_000;

export default function TransformBar({ t, s, set, snap, kinds, focusMap }: {
  t: Tools;
  s: TransformSettings;
  set: (next: TransformSettings) => void;
  snap: boolean;
  /** The kinds that can be chosen whole, with their counts. */
  kinds: { key: string; name: string; count: number }[];
  focusMap: () => void;
}) {
  const then = (run: () => void) => () => (run(), focusMap());
  const none = t.count === 0;
  const [by, setBy] = useState({ x: "0", y: "0", z: "0" }), [deg, setDeg] = useState("90"), [about, setAbout] = useState<AxisKey>("y");
  const [axis, setAxis] = useState<AxisKey>("x"), [name, setName] = useState(""), [radius, setRadius] = useState("50");
  const move = [typed(by.x), typed(by.y), typed(by.z)] as const, turn = typed(deg), within = typed(radius);
  const num = (value: string, onChange: (v: string) => void, label: string, ok: boolean, run?: () => void) => (
    <input
      aria-label={label} aria-invalid={!ok} inputMode="decimal" className={cx(field, "w-12", !ok && "border-err!")} value={value} title={ok ? label : `${label}: not a number from -${TYPED_MOST} to ${TYPED_MOST}`}
      onChange={(e) => onChange(e.target.value)}
      onKeyDown={(e) => {
        if (e.key !== "Enter" || !run) return e.stopPropagation();
        e.preventDefault();
        e.stopPropagation();
        if (!e.repeat) run(); // a held Enter is one press
      }}
    />
  );
  const doMove = () => move.every((v) => v !== null) && (t.moveTyped(move[0]!, move[1]!, move[2]!), focusMap());
  const doTurn = () => turn !== null && (t.turnTyped(about, turn), focusMap());
  const doName = () => (t.selectByName(name), focusMap());
  const doRadius = () => within !== null && within >= 0 && (t.selectRadius(within), focusMap());
  return (
    <div role="toolbar" aria-label="Handles and choosing" className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
      <div role="group" aria-label="The handles' directions" className={group}>
        <button type="button" aria-pressed={!s.local} className={tab(!s.local)} onClick={then(() => set({ ...s, local: false }))} title="The handles lie along the map's x, y and z">World</button>
        <button type="button" aria-pressed={s.local} className={tab(s.local)} onClick={then(() => set({ ...s, local: true }))} title="The handles of one client place lie along its own right, up and forward. Many things, and the server's rows, keep the map's directions">Local</button>
      </div>
      <div role="group" aria-label="Snap steps" className={group}>
        <Step label="Grid" unit="" value={s.grid} presets={GRID_PRESETS} range={GRID_RANGE} set={(grid) => set({ ...s, grid })} title={`With Snap on or Ctrl held, a move ends on whole multiples of this many steps${snap ? "" : " (Snap is off)"}`} />
        <Step label="Angle" unit="°" value={s.angle} presets={ANGLE_PRESETS} range={ANGLE_RANGE} set={(angle) => set({ ...s, angle })} title={`With Snap on or Ctrl held, a turn is whole multiples of this many degrees${snap ? "" : " (Snap is off)"}`} />
      </div>
      <div role="group" aria-label="Moving" className={group}>
        <button type="button" aria-pressed={s.surface} className={tab(s.surface)} onClick={then(() => set({ ...s, surface: !s.surface }))} title="On: a client place dragged by its middle or its ground square follows the ground under the pointer, keeping its height over it. Off: it moves freely">On the ground</button>
      </div>
      <div role="group" aria-label="Pivot" className={group}>
        <span className={word}>Pivot</span>
        <button type="button" aria-pressed={s.pivot === "shared"} className={tab(s.pivot === "shared")} onClick={then(() => set({ ...s, pivot: "shared" }))} title="Many things turn together round one point: their middle, or the pivot you set">Shared</button>
        <button type="button" aria-pressed={s.pivot === "each"} className={tab(s.pivot === "each")} onClick={then(() => set({ ...s, pivot: "each" }))} title="Each thing turns where it stands">Each its own</button>
        <button type="button" aria-pressed={t.mode === "pivot"} className={tab(t.mode === "pivot")} onClick={then(() => t.setMode(t.mode === "pivot" ? "turn" : "pivot"))} title="Then click the ground: the handles stand there and what is chosen turns round that point. Escape lets it go">Set on the ground</button>
        {t.pivot !== null && <button type="button" className={act} onClick={then(() => t.setPivot(null))} title="The handles go back to the middle of what is chosen">Clear</button>}
      </div>
      <div role="group" aria-label="Move or turn by numbers" className={group}>
        <span className={word}>By</span>
        {AXES.map((k) => <span key={k} className="contents">{num(by[k], (v) => setBy({ ...by, [k]: v }), `Move by, along ${k}`, typed(by[k]) !== null, doMove)}</span>)}
        <button type="button" className={act} disabled={none || move.some((v) => v === null)} onClick={doMove} title="Moves what is chosen by these steps along x, y and z (its own directions for one client place with Local on). One Undo">Move</button>
        {num(deg, setDeg, "Turn by, in degrees", turn !== null, doTurn)}
        <select aria-label="Turn about" className={field} value={about} onChange={(e) => setAbout(e.target.value as AxisKey)}>
          <option value="y">about y (yaw)</option>
          <option value="x">about x</option>
          <option value="z">about z</option>
        </select>
        <button type="button" className={act} disabled={none || turn === null} onClick={doTurn} title="Turns what is chosen by these degrees. About y it is the yaw, clockwise seen from above. The server's rows turn about y only. One Undo">Turn</button>
      </div>
      <div role="group" aria-label="Line up and spread" className={group}>
        <select aria-label="Along" className={field} value={axis} onChange={(e) => setAxis(e.target.value as AxisKey)}>
          {AXES.map((k) => <option key={k} value={k}>along {k}</option>)}
        </select>
        {([["min", "Least"], ["middle", "Middle"], ["max", "Most"]] as const).map(([to, label]) => (
          <button key={to} type="button" className={act} disabled={t.count < 2} onClick={then(() => t.align(axis, to))} title={`Lines up what is chosen along ${axis}: every one goes to the ${label.toLowerCase()} of their places. One Undo`}>{label}</button>
        ))}
        <button type="button" className={act} disabled={t.count < 3} onClick={then(() => t.distribute(axis))} title={`Spreads what is chosen evenly along ${axis}, between the first and the last. One Undo`}>Spread</button>
        <button type="button" className={act} disabled={none} onClick={then(() => t.toGround(false))} title="Puts each thing chosen on the ground under it. One Undo">To ground</button>
        <button type="button" className={act} disabled={none} onClick={then(() => t.toGround(true))} title="Puts each on the ground and stands a client place on the ground's slope there (its up along the ground's normal). One Undo">To slope</button>
      </div>
      <div role="group" aria-label="Choose" className={group}>
        <button type="button" aria-pressed={t.marquee === "rect"} className={tab(t.marquee === "rect")} onClick={then(() => t.setMarquee("rect"))} title="A drag over empty ground draws a box: what its box on the screen meets is chosen. Ctrl or Shift adds">Box</button>
        <button type="button" aria-pressed={t.marquee === "lasso"} className={tab(t.marquee === "lasso")} onClick={then(() => t.setMarquee("lasso"))} title="A drag over empty ground draws a line round things: those inside are chosen. Ctrl or Shift adds">Lasso</button>
        <input aria-label="A part of a model's file name" placeholder="model name" className={cx(field, "w-24 font-sans")} value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => (e.stopPropagation(), e.key === "Enter" && (e.preventDefault(), doName()))} />
        <button type="button" className={act} disabled={!name.trim()} onClick={doName} title="Chooses every client place shown whose model's file name has this text in it">By name</button>
        <select aria-label="Choose all of a kind" className={field} value="" onChange={(e) => e.target.value && (t.selectKind(e.target.value), focusMap())}>
          <option value="">All of a kind…</option>
          {kinds.map((k) => <option key={k.key} value={k.key}>{k.name}: {k.count}</option>)}
        </select>
        {num(radius, setRadius, "Within this many steps", within !== null && within >= 0, doRadius)}
        <button type="button" className={act} disabled={none || within === null || within < 0} onClick={doRadius} title="Chooses everything shown within this many steps over the ground of what is chosen (of its middle, or the pivot set)">Within</button>
        <button type="button" className={act} onClick={then(t.invert)} title="Chooses everything shown that is not chosen now">Invert</button>
      </div>
      <div role="group" aria-label="Hide and lock" className={group}>
        <button type="button" className={act} disabled={none} onClick={then(t.hide)} title="What is chosen is not drawn and not picked until Show all. Nothing in the files changes">Hide</button>
        <button type="button" className={act} disabled={none} onClick={then(t.isolate)} title="Hides everything but what is chosen">Isolate</button>
        <button type="button" className={act} disabled={t.hiddenCount === 0} onClick={then(t.showAll)} title="Shows everything hidden again">Show all{t.hiddenCount ? ` (${t.hiddenCount})` : ""}</button>
        <button type="button" className={act} disabled={none} onClick={then(t.lock)} title="What is chosen stays drawn but is not picked, chosen or changed until Unlock all">Lock</button>
        <button type="button" className={act} disabled={t.lockedCount === 0} onClick={then(t.unlockAll)} title="Unlocks everything locked">Unlock all{t.lockedCount ? ` (${t.lockedCount})` : ""}</button>
      </div>
    </div>
  );
}
