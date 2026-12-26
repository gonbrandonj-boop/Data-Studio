// The mesh tools beside the 3D view: every tool of the table (tools.ts) with its own boxes, the knife, soft editing,
// the check of the mesh and what the last edit did. A tool that is taken up is shown on the mesh before it is made
// (useMeshTools.ts); Apply or Enter makes it one step, Escape puts it down.

import { Button, cx } from "../../../components/ui/primitives";
import { shown, type ModelKeys } from "../../../lib/modelKeys";
import { BOX, Chip } from "./EditorAside";
import type { Falloff } from "./ops";
import { findingPicks, findingShown, reportWords, type Finding } from "./seen";
import type { Mode, Selection } from "./select";
import type { Field, ToolSpec } from "./tools";
import type { MeshTools } from "./useMeshTools";
import type { SourceMesh } from "./wire";

const HEAD = "mb-1.5 text-xs font-semibold text-text-0";
const SECTION = "border-b border-line px-3 py-2.5";
const CHECK = "flex items-center gap-1.5";
const GROUPS: ToolSpec["group"][] = ["Add", "Cut", "Remove", "Edges"];
const FALLOFFS: { value: Falloff; label: string; title: string }[] = [
  { value: "smooth", label: "Smooth", title: "Eases in and out: a rounded hill" },
  { value: "linear", label: "Linear", title: "Falls off evenly: a cone" },
  { value: "sharp", label: "Sharp", title: "Falls off fast near the selection: a spike" },
  { value: "round", label: "Round", title: "Stays strong and drops at the rim: a dome" },
  { value: "even", label: "Even", title: "Everything within the radius moves all the way" },
];
/** The tools with a key of their own in the model editor's keys. */
const KEY_OF: Partial<Record<string, keyof ModelKeys>> = { inset: "inset", bevel: "bevel", loopCut: "loopCut" };

interface Props {
  t: MeshTools;
  mesh: SourceMesh | null;
  /** No change is being made and the mesh is read. */
  idle: boolean;
  bound: ModelKeys;
  /** What the last edit said and did, while the mesh is as it left it; null: nothing to say. */
  last: { notes: string[]; review: string[] } | null;
  pick: (mode: Mode, selection: Selection) => void;
}

export function ToolsPanel({ t, mesh, idle, bound, last, pick }: Props) {
  const spec = t.taken && t.taken !== "knife" ? t.tools.find((s) => s.id === t.taken)! : null;
  const box = (f: Field) => {
    const now = t.boxes?.[f.key] ?? f.start;
    if (f.kind === "check") return <label key={f.key} className={cx(CHECK, "col-span-2")} title={f.title}><input type="checkbox" aria-label={f.label} checked={now === true} onChange={(e) => t.setBox(spec!.id, f.key, e.target.checked)} />{f.label}</label>;
    return (
      <label key={f.key} className="contents" title={f.title}>
        <span>{f.label}</span>
        {f.kind === "choice" ? (
          <select aria-label={f.label} className={cx(BOX, "text-left")} value={String(now)} onChange={(e) => t.setBox(spec!.id, f.key, e.target.value)}>
            {f.choices!.map((c) => (
              <option key={c.value} value={c.value}>{c.label}</option>
            ))}
          </select>
        ) : (
          <input aria-label={f.label} inputMode={f.kind === "whole" ? "numeric" : "decimal"} placeholder={String(f.start)} className={BOX} value={String(now)} onChange={(e) => t.setBox(spec!.id, f.key, e.target.value)} />
        )}
      </label>
    );
  };
  const looked = t.looked;
  const why = t.told ?? looked.why;
  const select = (f: Finding) => {
    const picks = mesh && findingPicks(f, mesh);
    if (picks) pick(picks.mode, picks.selection);
  };
  const summary = t.checked.report ? reportWords(t.checked.report) : null;

  return (
    <>
      <section aria-label="Mesh tools" className={SECTION} data-mesh-tools data-taken={t.taken ?? ""}>
        <h3 className={HEAD}>Tools</h3>
        {GROUPS.map((group) => (
          <div key={group} role="group" aria-label={`${group} tools`} className="mb-1.5 flex flex-wrap items-center gap-1.5">
            <span className="w-11 shrink-0 text-2xs text-text-3">{group}</span>
            {t.tools.filter((s) => s.group === group).map((s) => {
              const key = KEY_OF[s.id];
              return <Chip key={s.id} on={t.taken === s.id} disabled={!mesh} data-tool={s.id} title={`${s.title}${key ? ` (${shown(bound[key])})` : ""}`} onClick={() => t.take(t.taken === s.id ? null : s.id)}>{s.label}</Chip>;
            })}
            {group === "Cut" && <Chip on={t.taken === "knife"} disabled={!mesh} data-tool="knife" title={`Draws a cut across faces: click the places it passes, on points and edges (${shown(bound.knife)})`} onClick={() => t.take(t.taken === "knife" ? null : "knife")}>Knife</Chip>}
          </div>
        ))}
        {(spec || t.taken === "knife") && (
          <form
            aria-label={spec ? spec.label : "Knife"}
            data-tool-form={t.taken}
            className="mt-2 rounded-sm border border-gold/60 bg-bg-2 px-2 py-2"
            onSubmit={(e) => (e.preventDefault(), t.apply())}
            onKeyDown={(e) => {
              // Escape in a box puts the tool down, as it does in the view.
              if (e.key !== "Escape") return;
              e.preventDefault();
              e.stopPropagation();
              t.escape();
            }}
          >
            <p className="text-text-1">{spec ? spec.title : "Draws a cut across faces, from each place clicked to the next. Each two places in a row lie on one face."}</p>
            {spec && spec.fields.length > 0 && <div className="mt-1.5 grid grid-cols-[1fr_5rem] items-center gap-1.5">{spec.fields.map(box)}</div>}
            {t.knifeSays && <p role="status" aria-label="The cut being drawn" className="mt-1.5 text-text-2">{t.knifeSays} Ctrl+click takes the middle of an edge.</p>}
            <div role="status" aria-label="What the edit would do" data-looked={why ? "refused" : looked.waiting ? "waiting" : looked.said ? "shown" : "none"} className="mt-1.5 flex flex-col gap-0.5 text-2xs">
              {why && <span className="text-warn">{why}</span>}
              {!why && looked.waiting && <span className="text-text-3">Looking at what it would make…</span>}
              {!why && !looked.waiting && looked.said && <span className="text-text-2">Shown in green on the mesh. Nothing is made until it is applied.</span>}
              {!why && looked.said?.notes.map((n) => <span key={n} className="text-text-2">{n}</span>)}
              {!why && looked.said?.review.map((n) => <span key={n} className="text-text-2">{n}</span>)}
            </div>
            <div className="mt-2 flex justify-end gap-1.5">
              <Button type="button" tone="ghost" onClick={() => t.take(null)} title="Puts the tool down: nothing is made (Esc)">Cancel</Button>
              <Button type="submit" disabled={!idle || !t.asked || "why" in t.asked || !!looked.why} title="Makes it one step, which Undo takes back (Enter)">Apply</Button>
            </div>
          </form>
        )}
      </section>
      <section aria-label="Soft editing" className={SECTION} data-soft={t.soft.on ? "on" : "off"}>
        <h3 className={HEAD}>Soft editing</h3>
        <label className={CHECK} title={`A move, turn or scale takes the points around what is selected along, less the farther they are (${shown(bound.soft)})`}>
          <input type="checkbox" aria-label="Soft editing" checked={t.soft.on} onChange={(e) => t.setSoft({ ...t.soft, on: e.target.checked })} />
          Moves, turns and scales take their surroundings along
        </label>
        {t.soft.on && (
          <>
            <div className="mt-1.5 grid grid-cols-[1fr_5rem] items-center gap-1.5">
              <label className="contents">
                <span>Radius</span>
                <input aria-label="Soft editing radius" inputMode="decimal" className={BOX} value={t.soft.radius} onChange={(e) => t.setSoft({ ...t.soft, radius: e.target.value })} />
              </label>
            </div>
            <div role="group" aria-label="How it falls off" className="mt-1.5 flex flex-wrap gap-1.5">
              {FALLOFFS.map((f) => (
                <Chip key={f.value} on={t.soft.falloff === f.value} title={f.title} onClick={() => t.setSoft({ ...t.soft, falloff: f.value })}>{f.label}</Chip>
              ))}
            </div>
            <label className={cx(CHECK, "mt-1.5")} title="The distance is measured along the edges of the mesh, so that a part lying near and not joined stays where it is"><input type="checkbox" aria-label="Only what is joined" checked={t.soft.joined} onChange={(e) => t.setSoft({ ...t.soft, joined: e.target.checked })} />Only what is joined to the selection</label>
            <p className="mt-1.5 text-2xs text-text-3">The radius is in the file's own units, from the nearest selected point. While a handle is dragged, what goes along is drawn in green; the step is made when the handle is let go.</p>
          </>
        )}
      </section>
      <section aria-label="Check the mesh" className={SECTION} data-check={t.checked.busy ? "busy" : t.checked.report ? "done" : "none"}>
        <h3 className={HEAD}>Check</h3>
        <div className="flex flex-wrap gap-1.5">
          <Button type="button" disabled={!mesh || t.checked.busy} onClick={t.runCheck} title="Looks for faces turned the wrong way, open edges, edges with more than two faces, faces without area, seams that split points, and what the game's file can hold. Nothing changes.">{t.checked.open ? "Check again" : "Check the mesh"}</Button>
          {t.checked.open && <Button type="button" tone="ghost" onClick={t.closeCheck}>Close</Button>}
        </div>
        {t.checked.busy && <p role="status" className="mt-1.5 text-text-3">Checking…</p>}
        {t.checked.failure && <p role="alert" className="mt-1.5 text-err">{t.checked.failure}</p>}
        {t.checked.report && summary && (
          <div className="mt-1.5">
            <p role="status" aria-label="Result of the check" className={summary.stops ? "text-err" : "text-text-1"}>{summary.words}</p>
            <p className="mt-0.5 text-2xs text-text-2 tabular">{t.checked.report.triangles.count.toLocaleString("en-US")} of {t.checked.report.triangles.most.toLocaleString("en-US")} triangles, {t.checked.report.vertices.count.toLocaleString("en-US")} of {t.checked.report.vertices.most.toLocaleString("en-US")} vertices in the game's file.</p>
            <ul aria-label="What the check found" className="mt-1.5 flex flex-col gap-1.5">
              {t.checked.report.findings.map((f) => {
                const picks = mesh ? findingPicks(f, mesh) : null;
                const part = findingShown(f);
                return (
                  <li key={f.kind} data-finding={f.kind} data-level={f.level} className={cx("rounded-sm border px-2 py-1.5", f.level === "stop" ? "border-err/60" : "border-line")}>
                    <p className={f.level === "stop" ? "text-err" : "text-text-1"}>{f.level === "stop" ? "Stops the file: " : ""}{f.words}</p>
                    {picks && (
                      <div className="mt-1 flex items-center justify-between gap-1.5">
                        <span className="text-2xs text-text-3">{part ?? ""}</span>
                        <Button type="button" tone="ghost" onClick={() => select(f)} title="Selects what this is about, in the mode it is seen in">Select</Button>
                      </div>
                    )}
                  </li>
                );
              })}
            </ul>
            <p className="mt-1.5 text-2xs text-text-3">Made again after every step while it is open.</p>
          </div>
        )}
      </section>
      {last && (last.notes.length > 0 || last.review.length > 0) && (
        <section aria-label="What the last edit did" className={SECTION} data-last-edit>
          <h3 className={HEAD}>The last edit</h3>
          <div role="status" className="flex flex-col gap-0.5 text-2xs">
            {last.notes.map((n) => <span key={n} className="text-warn">{n}</span>)}
            {last.review.map((n) => <span key={n} className="text-text-2">{n}</span>)}
          </div>
        </section>
      )}
    </>
  );
}
