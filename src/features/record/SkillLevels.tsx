// All levels of a skill beside each other: one row per value, one column per level, the levels fixed at the top and
// the names at the left. It edits the record's own draft, so Apply writes every level as one undo step.

import { Fragment, memo, useEffect, useRef, useState } from "react";
import { cx } from "../../components/ui/primitives";
import type { Step } from "../../lib/api";
import { DIFFERS, flip, idOf, lockReason, pathOf, rowGroups, SAME, type Form } from "./FormFields";
import { keyOf, nameShown, placesOf, readField, within, type Field } from "./form.ts";
import { isUnused } from "./forms.ts";
import { firstDrawn, levelRows, numbersOf, pasted, withBreaks } from "./levelRows.ts";
import { LevelProgression, type Drawn } from "./LevelProgression";
import { useHeld } from "../../lib/useKept";

const LEVELS: Step[] = ["levels"];
const BOX = "rounded-sm border bg-bg-2 px-1.5 text-sm text-text-0 focus:border-gold/70 focus:outline-none";

export default function SkillLevels({ form, announce }: { form: Form; announce: (text: string) => void }) {
  const view = form.views.get(keyOf(LEVELS));
  const failed = form.failed.get(keyOf(LEVELS));
  const { load } = form;
  useEffect(() => {
    if (!view && failed === undefined) load(LEVELS);
  }, [view, failed, load]);
  const [left, setLeft] = useState<string | null>(null);
  // The progression over the table: shown or not, the value drawn and the level last gone to, for as long as the studio runs.
  const [charted, setCharted] = useHeld("skill:progression", true);
  const [drawName, setDrawName] = useHeld<string | null>("skill:progression:value", null);
  const [picked, setPicked] = useState<number | null>(null);
  const table = useRef<HTMLDivElement>(null);
  // The cells hold values alone, so a typed letter draws its own cell again and not the other thousand.
  const latest = useRef({ form, cells: [] as Field[][] });
  const act = useRef({
    type: (row: number, level: number, text: string) => latest.current.form.type(latest.current.cells[row]![level]!, text),
    settle: (row: number, level: number) => latest.current.form.settle(latest.current.cells[row]![level]!),
  }).current;

  if (failed !== undefined) return <p role="alert" className="pt-3 text-sm text-err">{failed}</p>;
  if (!view) return <p aria-busy="true" className="pt-3 text-sm text-text-2">Loading the levels…</p>;
  if (view.rows.length === 0) return <p className="pt-3 text-sm text-text-2">This skill has no levels.</p>;
  const rows = levelRows(rowGroups(view, Object.assign(() => undefined, { episode8: form.get.episode8 })), view, form.query);
  const cells = rows.map((r) => view.rows.map((level) => within([...LEVELS, level.step], r.field)));
  latest.current = { form, cells };
  const unused = view.rows.map((r) => isUnused(view.typeName, (p) => form.get([...LEVELS, r.step, ...p])));
  const number = (i: number) => form.get([...LEVELS, view.rows[i]!.step, "level"]) ?? String(i + 1);
  const locks = cells.map((of) => of.map((f) => lockReason(form, pathOf(placesOf(f, form.get)[0]!))));

  // What can be drawn: the rows that are amounts at every level, by the draft, so a typed number moves its bar. A
  // number that is a picture, a choice or the name of something else is no amount.
  const names = (row: number) => cells[row]!.some((f) => { const value = readField(f, form.get); return value !== undefined && nameShown(f, value, form.nameOf(pathOf(placesOf(f, form.get)[0]!))) !== undefined; });
  const shown = (f: Field) => form.typed.get(idOf(f))?.text ?? readField(f, form.get);
  const drawn: Drawn[] = !charted ? [] : rows.flatMap(({ group, field }, row) => {
    const numbers = field.control || field.options || names(row) ? null : numbersOf(cells[row]!.map(shown));
    return numbers ? [{ row, name: `${field.set ? `${field.set}: ` : ""}${field.label}`, group, numbers }] : [];
  });
  const drawAt = firstDrawn(drawn, drawName);
  const moved = (level: number) => { const f = drawn[drawAt] && cells[drawn[drawAt]!.row]![level]; return !!f && shown(f) !== (readField(f, form.stored) ?? ""); };
  const goTo = (row: number, level: number) => {
    setPicked(level);
    // A value that cannot be changed has no box: its cell is shown all the same.
    const cell = table.current?.querySelector<HTMLElement>(`[data-cell="${row} ${level}"]`);
    const box = cell?.querySelector<HTMLElement>("input, textarea");
    (box ?? cell)?.scrollIntoView({ block: "center", inline: "center" });
    box?.focus({ preventScroll: true });
  };

  const paste = (e: React.ClipboardEvent) => {
    const at = (e.target as HTMLElement).closest<HTMLElement>("[data-cell]")?.dataset.cell?.split(" ").map(Number);
    const text = e.clipboardData.getData("text/plain");
    if (!at) return;
    const got = pasted(text, { row: at[0]!, level: at[1]! }, { rows: rows.length, levels: view.rows.length }, e.target instanceof HTMLTextAreaElement);
    if (!got) return;
    e.preventDefault();
    const open = got.cells.filter((c) => locks[c.row]![c.level] === null && readField(cells[c.row]![c.level]!, form.get) !== undefined);
    for (const c of open) {
      const field = cells[c.row]![c.level]!;
      form.type(field, withBreaks(readField(field, form.stored) ?? "", c.text));
    }
    const out = got.left + got.cells.length - open.length;
    const said = `Pasted ${open.length} ${open.length === 1 ? "value" : "values"}`;
    setLeft(out === 0 ? null : `${said}. ${out} had no place: past the last level or value, or in one that cannot be changed.`);
    announce(said);
  };

  return (
    <div className={cx("flex flex-1 flex-col py-3", charted ? "min-h-[430px]" : "min-h-[240px]")}>
      {charted && <LevelProgression rows={drawn} at={drawAt} choose={setDrawName} picked={picked} pick={goTo} levels={view.rows.map((_, i) => ({ number: number(i), exists: !unused[i], changed: moved(i) }))} />}
      <p className="mb-2 flex items-center gap-3 text-xs text-text-2">
        <span>Cells copied from a spreadsheet can be pasted over several levels.{view.count > view.rows.length && ` The first ${view.rows.length} of ${view.count} levels are shown.`}</span>
        <button type="button" aria-pressed={charted} onClick={() => setCharted((on) => !on)} className={cx("ml-auto h-6 shrink-0 rounded-sm border px-2 text-xs font-medium", charted ? "border-[var(--home-tint-edge)] bg-bg-4 text-gold" : "border-line-strong text-text-1 hover:text-text-0")}>Progression</button>
      </p>
      {left && <p role="alert" className="mb-2 text-xs text-warn">{left}</p>}
      <div ref={table} className="min-h-0 flex-1 overflow-auto rounded-sm border border-line" onPaste={paste}>
        <table className="border-separate border-spacing-0 text-xs">
          <thead>
            <tr>
              <th className="sticky top-0 left-0 z-[2] border-r border-b border-line bg-bg-1 px-2 py-1.5 text-left font-normal text-text-2">Level</th>
              {view.rows.map((r, i) => (
                <th key={r.label + i} scope="col" title={unused[i] ? "This level does not exist" : undefined} className={cx("sticky top-0 z-[1] border-b border-line bg-bg-1 px-2 py-1.5 text-left font-semibold tabular", unused[i] ? "text-text-3" : "text-text-0")}>
                  {number(i)}{unused[i] && <span className="sr-only">, does not exist</span>}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map(({ group, note, field }, row) => (
              <Fragment key={idOf(field)}>
                {rows[row - 1]?.group !== group && (
                  <tr><th scope="colgroup" colSpan={view.rows.length + 1} className="border-b border-line bg-bg-1 p-0 text-left font-semibold text-text-0"><span className="sticky left-0 inline-block px-2 py-1.5">{group}{note && <span className="pl-2 text-xs font-normal text-text-2">{note}</span>}</span></th></tr>
                )}
                <tr>
                  <th scope="row" title={field.hint} className="sticky left-0 z-[1] w-44 min-w-44 border-r border-b border-line bg-bg-0 px-2 py-1 text-left font-normal text-text-1">
                    {field.label}{field.unit && <span className="text-text-2"> ({field.unit})</span>}
                  </th>
                  {cells[row]!.map((f, level) => {
                    const value = readField(f, form.get);
                    if (value === undefined) return <td key={level} className="border-b border-line" />;
                    const path = pathOf(placesOf(f, form.get)[0]!);
                    const text = form.typed.get(idOf(f))?.text ?? value;
                    const stored = readField(f, form.stored) ?? "";
                    const changed = text !== stored;
                    const kind = form.cell(path)?.kind;
                    const problem = changed ? form.problem(f) : null;
                    const beside = problem ? undefined : form.besideOf(f);
                    return (
                      <Cell
                        key={level} row={row} level={level} label={`${field.set ? `${field.set}: ` : ""}${field.label}, level ${number(level)}`} text={text} stored={stored} act={act} locked={locks[row]![level]!} dim={unused[level]!}
                        kind={f.control === "flag" ? "flag" : f.control === "long" ? "long" : kind === "utf8" || kind === "codePage" ? "text" : "number"}
                        name={f.options ? f.options.find(([n]) => String(n) === text)?.[1] : nameShown(f, value, form.nameOf(path))} problem={problem}
                        agrees={beside?.agrees} database={beside && !beside.agrees ? beside.text : undefined}
                      />
                    );
                  })}
                </tr>
              </Fragment>
            ))}
          </tbody>
        </table>
        {rows.length === 0 && <p className="p-3 text-sm text-text-2">No value has that in its name.</p>}
      </div>
    </div>
  );
}

interface CellProps {
  row: number;
  level: number;
  label: string;
  kind: "flag" | "text" | "long" | "number";
  text: string;
  stored: string;
  /** What the number names. */
  name: string | undefined;
  problem: string | null;
  /** The open database has the same value, or another: `database`. */
  agrees: boolean | undefined;
  database: string | undefined;
  locked: string | null;
  /** Of a level that does not exist. */
  dim: boolean;
  act: { type: (row: number, level: number, text: string) => void; settle: (row: number, level: number) => void };
}

const Cell = memo(function Cell({ row, level, label, kind, text, stored, name, problem, agrees, database, locked, dim, act }: CellProps) {
  const changed = text !== stored;
  const line = problem ? "border-err" : changed ? "border-gold/70" : "border-line-strong";
  const whose = agrees ? "The database has the same value" : database !== undefined && `The database has ${database || "nothing"}`;
  const said = [changed && `Was ${stored || "empty"}`, whose].filter(Boolean).join(". ") || undefined;
  const common = { "aria-label": label, "aria-description": said, "aria-invalid": problem ? true : undefined, title: said, value: text };
  const type = (to: string) => act.type(row, level, to);
  // An input would drop the line breaks.
  const lines = kind === "long" || stored.includes("\n") || text.includes("\n");
  return (
    <td data-cell={`${row} ${level}`} data-bad={problem ? "" : undefined} className={cx("border-b border-line px-1 py-1 align-top", dim && "opacity-60", agrees !== undefined && (agrees ? SAME : DIFFERS))} onBlur={() => act.settle(row, level)}>
      {locked ? (
        <span data-selectable title={locked} className="block max-w-48 truncate px-1.5 py-1 text-text-1">{text || "(empty)"}{agrees && <span className="sr-only">. {whose}</span>}</span>
      ) : kind === "flag" ? (
        <input type="checkbox" aria-label={label} aria-description={said} title={said} checked={text !== "0"} onChange={() => type(flip(text, stored))} className={cx("m-1.5 h-4 w-4 accent-gold", changed && "outline-1 outline-offset-2 outline-gold outline-dashed")} />
      ) : lines ? (
        <textarea {...common} rows={2} onChange={(e) => type(withBreaks(stored, e.target.value))} className={cx(BOX, line, "w-40 resize-y py-1")} />
      ) : (
        <input {...common} inputMode={kind === "number" ? "numeric" : undefined} onFocus={(e) => e.target.select()} onChange={(e) => type(e.target.value)} className={cx(BOX, line, "h-7", kind === "number" ? "w-20 font-mono tabular" : "w-40")} />
      )}
      {name && <span className="block max-w-20 truncate text-2xs text-gold" title={name}>{name}</span>}
      {database !== undefined && <span className="block max-w-48 text-2xs text-err">Database: {database || "nothing"}</span>}
      {problem && <span role="alert" className="block max-w-48 text-2xs text-err">{problem}</span>}
    </td>
  );
});
