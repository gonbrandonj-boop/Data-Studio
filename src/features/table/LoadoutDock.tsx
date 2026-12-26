// "Try a loadout", under Properties' head (Direction D v31): a test character against what the selected item asks of
// who uses it, for the row as saved and as it is now (record/loadout.ts has the rules and what they stand on). Until a
// value of the character is chosen it is one the saved row fits, so the line says at once when an edit keeps out
// someone who could use the item before. A chosen character is kept for every row until Reset, for the run only: it is
// a way of reading, not a part of any table.

import { Fragment, useMemo } from "react";
import { ArrowDownRight, ChevronDown, ChevronUp, CircleCheck, LockKeyhole, RotateCcw, ShieldHalf } from "lucide-react";
import { create } from "zustand";
import { cx } from "../../components/ui/primitives";
import { readField, type Field, type Get } from "../record/form.ts";
import { CLASSES, MODES } from "../record/item.ts";
import { blocks, fitting, jobName, levelMost, measures, meterOf, needsOf, RACES, verdict, type Part, type Tester } from "../record/loadout.ts";
import { fieldId } from "./recordForm.ts";
import { usePeerTops, type Peers } from "./usePeerTops.ts";

/** `open`: the dock stays open from row to row (an item's form is read anew for each, and the dock with it). */
const useTester = create<{ own: Tester | null; open: boolean }>(() => ({ own: null, open: false }));

const PICK = "studio-input h-7 min-w-0 flex-1 rounded-xs border border-text-0/5 bg-[var(--well)] px-1.5 text-xs text-text-0 outline-none hover:border-line-strong focus:border-gold";

/** `was`: the saved text of each field that is not as last saved, by its id. `unsaved`: the row has no saved values
 *  ("new"), or they could not be read ("unread"): nothing is then said of a saved row. `onReveal`: shows a field of
 *  the form and gives it the keyboard. Draws nothing for a row whose form has no level, faction and classes. */
export function LoadoutDock({ fields, get, was, unsaved, peers, onReveal }: { fields: readonly Field[]; get: Get; was: ReadonlyMap<string, string>; unsaved: "new" | "unread" | null; peers?: Peers; onReveal: (part: Part) => void }) {
  const own = useTester((s) => s.own);
  const open = useTester((s) => s.open);
  const setOpen = (to: boolean) => useTester.setState({ open: to });
  const now = useMemo(() => needsOf(fields, (f) => readField(f, get)), [fields, get]);
  const savedOf = (f: Field) => was.get(fieldId(f)) ?? readField(f, get);
  const saved = useMemo(() => needsOf(fields, savedOf), [fields, get, was]); // eslint-disable-line react-hooks/exhaustive-deps
  // The rows of its kind, read while the dock is open and has something to show: a bar under each number says where
  // this row stands among them.
  const among = usePeerTops(open && !!now && !!saved, peers);
  if (!now || !saved) return null;
  const t = own ?? fitting(saved);
  const said = verdict(saved, now, t);
  const set = (part: Partial<Tester>) => useTester.setState({ own: { ...t, ...part } });
  const most = levelMost(saved, now, t);
  const rows = open ? measures(fields, (f) => readField(f, get), savedOf) : [];
  return (
    <div data-loadout={said.reasons.length === 0 ? "eligible" : said.risk ? "risk" : "restricted"} className="mx-4 mt-1 mb-2 shrink-0 rounded-sm border border-line bg-bg-1"
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open) return;
        e.preventDefault();
        e.stopPropagation();
        setOpen(false);
        e.currentTarget.querySelector<HTMLElement>("[data-loadout-trigger]")?.focus();
      }}>
      <button type="button" data-loadout-trigger aria-expanded={open} title="Test who can use this item: a character of a race, a class, a level and a mode, against what the row asks as saved and as it is now" onClick={() => setOpen(!open)}
        className="flex h-[34px] w-full items-center gap-2 rounded-sm px-2.5 text-sm outline-none hover:bg-bg-3 focus-visible:shadow-[0_0_0_2px_color-mix(in_srgb,var(--color-gold)_45%,transparent)]">
        <ShieldHalf size={15} strokeWidth={1.75} aria-hidden className="shrink-0 text-text-2" />
        <b className="truncate font-semibold text-text-0">Try a loadout</b>
        <span aria-hidden className="flex-1" />
        <span data-loadout-status className={cx("shrink-0 font-medium", said.risk ? "text-warn" : said.reasons.length === 0 ? "text-ok" : "text-text-1")}>{said.text}</span>
        {open ? <ChevronUp size={14} aria-hidden className="shrink-0 text-text-3" /> : <ChevronDown size={14} aria-hidden className="shrink-0 text-text-3" />}
      </button>
      {open && (
        <div className="flex flex-col gap-2 border-t border-line px-2.5 pt-2 pb-2.5 text-xs text-text-1">
          <div className="flex items-center gap-2">
            <b className="font-semibold text-text-0">Test character</b>
            <span className="min-w-0 flex-1 truncate text-text-2">{own ? "yours, kept for every row" : unsaved ? "one this row fits" : "one the saved row fits"}</span>
            <button type="button" data-loadout-reset disabled={!own} title="Back to a character the saved row fits, for every row"
              onClick={(e) => {
                // The button goes off with its own press: the keyboard goes to the dock's line, where Escape still closes it.
                e.currentTarget.closest("[data-loadout]")?.querySelector<HTMLElement>("[data-loadout-trigger]")?.focus();
                useTester.setState({ own: null });
              }}
              className="inline-flex h-6 shrink-0 items-center gap-1 rounded-xs px-1.5 text-text-1 outline-none hover:bg-bg-3 hover:text-text-0 focus-visible:border-gold disabled:opacity-50">
              <RotateCcw size={12} aria-hidden />Reset
            </button>
          </div>
          <div className="flex gap-1.5">
            <select aria-label="Test race" value={t.race} onChange={(e) => set({ race: Number(e.target.value) })} className={PICK}>{RACES.map((n, i) => <option key={n} value={i}>{n}</option>)}</select>
            <select aria-label="Test class" value={t.job} onChange={(e) => set({ job: Number(e.target.value) })} className={PICK}>{CLASSES.map((n, i) => <option key={n} value={i}>{jobName(i, t.race)}</option>)}</select>
            <select aria-label="Test mode" value={t.mode} onChange={(e) => set({ mode: Number(e.target.value) })} className={PICK}>{MODES.map(([n, name]) => <option key={n} value={n}>{name}</option>)}</select>
          </div>
          <label className="flex items-center gap-2">
            <span className="shrink-0">Level</span>
            <input type="range" aria-label="Test level" min={1} max={most} step={1} value={t.level} onChange={(e) => set({ level: e.target.valueAsNumber })} className="min-w-0 flex-1 accent-[var(--color-gold)]" />
            <output className="w-8 shrink-0 text-right font-mono text-text-0">{t.level}</output>
          </label>
          <div role="status" className="grid grid-cols-2 gap-1.5">
            {([["Saved", saved], ["Current", now]] as const).map(([word, needs]) => {
              const out = blocks(needs, t).length > 0;
              if (word === "Saved" && unsaved) return (
                <div key={word} data-loadout-row={word} className="flex min-w-0 flex-col items-start gap-0.5 rounded-xs border border-line px-2 py-1.5 text-text-2">
                  <span className="truncate">Saved</span>
                  <b className="font-semibold">{unsaved === "new" ? "Not saved yet" : "Not read"}</b>
                </div>
              );
              return (
                <button key={word} type="button" data-loadout-row={word} title={`Set the test level to what the ${word.toLowerCase()} row asks`} onClick={() => set({ level: Math.max(1, needs.level) })}
                  className={cx("flex min-w-0 flex-col items-start gap-0.5 rounded-xs border px-2 py-1.5 text-left outline-none hover:bg-bg-3 focus-visible:border-gold", out ? "border-warn/40" : "border-ok/40")}>
                  <span className="truncate text-text-2">{word} · Lv {needs.level}</span>
                  <b className={cx("inline-flex items-center gap-1 font-semibold", out ? "text-warn" : "text-ok")}>{out ? <LockKeyhole size={13} aria-hidden /> : <CircleCheck size={13} aria-hidden />}{out ? "Locked" : "Eligible"}</b>
                </button>
              );
            })}
          </div>
          {said.reasons.length > 0 ? (
            <div className="flex flex-wrap gap-1.5">
              {said.reasons.map((r) => (
                <button key={r.part} type="button" data-loadout-reason={r.part} title={`Go to ${r.part}`} onClick={() => onReveal(r.part)}
                  className="inline-flex h-6 items-center gap-1 rounded-xs border border-warn/40 px-1.5 text-warn outline-none hover:bg-bg-3 focus-visible:border-gold">
                  <ArrowDownRight size={12} aria-hidden />{r.says}
                </button>
              ))}
            </div>
          ) : (
            <small className="text-xs text-text-2">Meets the level, class, faction and mode this row holds.</small>
          )}
          {rows.length > 0 && (
            <table data-loadout-measures className="w-full border-t border-line text-left">
              <thead><tr className="text-text-2"><th className="py-1 font-medium">Equipment</th><th className="py-1 text-right font-medium">Saved</th><th className="py-1 text-right font-medium">Current</th><th className="py-1 text-right font-medium">Change</th></tr></thead>
              <tbody>
                {rows.map((m) => {
                  const top = among && "tops" in among ? Math.max(among.tops.get(m.label) ?? 0, Number(m.now) || 0, unsaved ? 0 : Number(m.saved) || 0) : null;
                  return (
                  <Fragment key={m.label}>
                  <tr><th className="py-0.5 font-normal text-text-1">{m.label}{top !== null && top > 0 && <span className="sr-only">, the highest of its kind {top.toLocaleString("en-US")}</span>}</th><td className="text-right font-mono tabular text-text-2">{unsaved ? "–" : m.saved}</td><td className="text-right font-mono tabular text-text-0">{m.now}</td><td className={cx("text-right font-mono tabular", m.change ? "text-gold" : "text-text-3")}>{m.change || "–"}</td></tr>
                  {top !== null && top > 0 && (
                    <tr aria-hidden data-loadout-meter={m.label}>
                      <td colSpan={4} className="pb-1.5" title={`${m.label}: 0 to ${top.toLocaleString("en-US")}, the highest among the rows of this kind`}>
                        <div className="relative h-[5px] overflow-hidden rounded-full bg-[var(--well)]">
                          {!unsaved && <i className="absolute inset-y-0 left-0 rounded-full bg-text-3/60" style={{ width: `${meterOf(m.saved, top)}%` }} />}
                          <i className="absolute top-[1.5px] left-0 h-[2px] rounded-full bg-gold" style={{ width: `${meterOf(m.now, top)}%` }} />
                        </div>
                      </td>
                    </tr>
                  )}
                  </Fragment>
                  );
                })}
              </tbody>
            </table>
          )}
          {among && "failed" in among && <small role="status" className="text-2xs text-warn">No bars: the rows of this kind could not be read ({among.failed}).</small>}
          {among && "tops" in among && among.tops.size > 0 && <small data-loadout-among className="text-2xs text-text-3">Bars: each number against the highest among {among.read < among.matched ? `the first ${among.read.toLocaleString("en-US")} of ${among.matched.toLocaleString("en-US")}` : `the ${among.read.toLocaleString("en-US")}`} rows of this kind (grey as saved, blue as it is now).</small>}
          <small className="text-2xs text-text-3">Read from this row's own values. The game's own check was not read for this.</small>
        </div>
      )}
    </div>
  );
}
