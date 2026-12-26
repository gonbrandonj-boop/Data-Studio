// The strip under a record's model (Direction D v31: "Game preview | Balance" under the stage): its tabs, which one
// is shown, and the fold. An item has both; a monster has Balance alone; a list with neither has no strip. The tab
// shown and the fold are kept between runs (previewRules.ts). "Models" beside the tabs is a way, not a tab: the row
// beside others in the Lineup, as the rail's Lineup stands it (v31's "Compare 3D models"). Beside Game preview
// stand its two ways of reading (v31's "Pin stats" and "Show saved"): the pin holds this row's stats for the other
// rows of the table to be read against (Alt+R, and the command of the same name), and "Show saved" draws the row
// as it was when the table was last saved, while the table holds unsaved work. "Try edit" (v31's trial) opens the
// three steps over Properties in which one number of the row is tried with another value (TryEdit.tsx); the tooltip
// with that value is drawn here meanwhile, beside the row's own.

import { lazy, Suspense, useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { BarChart3, ChevronDown, ChevronUp, Columns2, Expand, History, PencilLine, Pin, PinOff, ScrollText, SlidersHorizontal, type LucideIcon } from "lucide-react";
import type { ColumnView, RowView, Step, TableInfo } from "../../lib/api";
import { Button, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { useApp } from "../../stores/app";
import { askLineup } from "../table/modelAsk";
import { metricsOf } from "./balanceRules.ts";
import { GamePreview } from "./GamePreview";
import type { Run } from "../table/useChange";
import { held } from "../../lib/held";
import { dropPin, setPin, standAdjust, standStrip, usePins } from "./pinStore";
import { endTrial, openTrial, useTrials } from "./trialStore";
import { foldedFromKept, keptOfFolded, PREVIEW_KEPT, STRIP_KEPT, stripTabOf, stripTabs, type StripTab } from "./previewRules.ts";
import { isPinKey, pinnedHere, pinWord, typesInto } from "./stripRules.ts";
import type { Tooltip } from "./tooltip.ts";

const Balance = lazy(() => import("./Balance").then((m) => ({ default: m.Balance })));
const BalanceAdjust = lazy(() => import("./BalanceAdjust"));

const TAB: Record<StripTab, { label: string; icon: LucideIcon; title: string }> = {
  preview: { label: "Game preview", icon: ScrollText, title: "The tooltip as the game's shop draws it, for a character every item suits" },
  balance: { label: "Balance", icon: BarChart3, title: "One number of this row among the others of its kind, by level" },
};

function kept(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null; // storage switched off: the strip as at the first run
  }
}
function keep(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // storage switched off: the choice lasts this run
  }
}

/** `row`, `columns`: the selected row as the table's view holds it. `revision`: asks again when a file was saved or read anew.
 *  `run`: the table's own way to change, for a tried value made an edit; without it nothing is tried here. */
export function StageStrip(p: { info: TableInfo; list: Step[]; row: RowView; columns: ColumnView[]; revision: number; onShow?: (index: number) => void; run?: Run; /** The row has a form of its own in Properties: a value can be tried on its numbers. */ formed?: boolean; /** The row's fields not as last saved, with what they were. */ was?: ReadonlyMap<string, string> }) {
  const { info } = p;
  const tabs = stripTabs(info.schemaId, metricsOf(info.schemaId).length);
  const [asked, setAsked] = useState(() => kept(STRIP_KEPT));
  const [folded, setFolded] = useState(() => foldedFromKept(kept(PREVIEW_KEPT)));
  const tab = stripTabOf(asked, tabs);
  const id = useId(); // two record views can stand side by side
  // The pin of this table, and whether it is of the row shown.
  const pin = usePins((s) => s[info.tableId] ?? null);
  const listKey = JSON.stringify(p.list), name = p.row.name ?? p.row.label;
  const here = pinnedHere(pin, listKey, p.row.index, name);
  const tip = useRef<Tooltip | null>(null); // this row's tooltip, once the preview has read it
  const [ready, setReady] = useState(false);
  const previewing = tab === "preview" && !folded;
  // "Show saved" is of one row: another row is shown as it is typed, and a saved table has nothing to show.
  const rowAt = `${listKey}:${p.row.index}`;
  const [savedFor, setSavedFor] = useState<string | null>(null);
  const saved = previewing && info.state.dirty && savedFor === rowAt;
  // Asked for while the table held unsaved work: once that is saved or undone, it is not asked for any more.
  useEffect(() => void (info.state.dirty || setSavedFor(null)), [info.state.dirty]);
  // A value is being tried on the row (TryEdit.tsx, over Properties; trialStore.ts): its button is here, and the
  // tooltip with the value is drawn here. Off, it is as if it never was.
  const trying = useTrials((s) => !!s[info.tableId]);
  // "Inspect preview": the preview in a window of its own, as the strip shows it (the saved row, the pinned stats).
  const [inspecting, setInspecting] = useState(false);
  const [adjusting, setAdjusting] = useState(false);
  const canTry = !!p.run && !!p.formed;
  const trial = canTry && trying;
  // However it was opened (its button here, the command, Shift+E on the model), a trial is read in Game preview, as
  // the row is typed now.
  useEffect(() => {
    if (trial && tabs.includes("preview")) (choose("preview"), setSavedFor(null));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [trial]);
  const choose = (to: StripTab) => {
    setAsked(to);
    keep(STRIP_KEPT, to);
    if (folded) (setFolded(false), keep(PREVIEW_KEPT, keptOfFolded(false))); // a tab asked for is shown
  };
  const toggle = useRef<() => void>(() => undefined);
  toggle.current = () => {
    if (here) return dropPin(info.tableId);
    if (tip.current) return setPin({ tableId: info.tableId, list: listKey, index: p.row.index, name, tip: tip.current });
    useApp.getState().toast("info", previewing ? "This row's game stats are still being read" : "Show Game preview first: the pin holds what it draws");
  };
  useEffect(() => (tab === null ? undefined : standStrip(info.tableId, () => toggle.current())), [info.tableId, tab]);
  // Alt+R, while this table's tab is in front and no text is being typed and no window stands over the page.
  useEffect(() => {
    if (tab === null) return;
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (!isPinKey(e) || e.defaultPrevented || e.getModifierState("AltGraph")) return;
      const on = e.target instanceof HTMLElement ? e.target : null;
      if ((on && typesInto(on.tagName, on.isContentEditable)) || document.querySelector('[role="dialog"], [aria-modal]')) return;
      const s = useApp.getState();
      if (s.tabs.find((t) => t.key === s.activeTab)?.tableId !== info.tableId) return;
      e.preventDefault();
      toggle.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [info.tableId, tab]);
  // "Balance by level" stands over the whole window; the command of that name opens it from anywhere in the table.
  const canAdjust = p.run !== undefined && tabs.includes("balance");
  useEffect(() => (canAdjust ? standAdjust(info.tableId, () => setAdjusting(true)) : undefined), [info.tableId, canAdjust]);
  // Opened by a command, the keyboard was nowhere before it: closed, it goes to the button that opens it, else to the stage.
  const strip = useRef<HTMLElement>(null);
  const closeAdjust = () => {
    setAdjusting(false);
    requestAnimationFrame(() => {
      // This strip's own button, not another record view's.
      if (document.activeElement === document.body) (strip.current?.querySelector<HTMLElement>("[data-balance-adjust]") ?? document.querySelector<HTMLElement>("[data-stage-keys]"))?.focus({ preventScroll: true });
    });
  };
  if (tab === null) return null;
  const fold = () => (setFolded(!folded), keep(PREVIEW_KEPT, keptOfFolded(!folded)));
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!step || tabs.length < 2) return;
    e.preventDefault();
    const to = tabs[(tabs.indexOf(tab) + step + tabs.length) % tabs.length]!;
    choose(to);
    e.currentTarget.querySelector<HTMLElement>(`[data-strip-tab="${to}"]`)?.focus();
  };
  return (
    // In a low window the stage over it keeps its floor (RecordStage) and this gives way: its tabs stay, its panel scrolls.
    <section ref={strip} aria-label="Under the model" data-stage-strip={tab} className="@container flex min-h-9 shrink flex-col border-t border-text-0/10 bg-bg-0">
      <div className="flex h-9 shrink-0 items-center gap-1 pr-2 pl-2">
        {/* Never narrower than its tabs: it shrank under them once, and "Balance" lay under "Models" in a 1100 window.
            In a strip too narrow for every word, a tab that is not chosen and "Models" are their icons alone. */}
        <div role="tablist" aria-label="Under the model" onKeyDown={onKey} className="flex shrink-0 items-center gap-0.5">
          {tabs.map((t) => {
            const { label, icon: Icon, title } = TAB[t];
            const on = t === tab;
            return (
              <button key={t} type="button" role="tab" id={`${id}-tab-${t}`} data-strip-tab={t} aria-selected={on} aria-controls={folded ? undefined : `${id}-panel`} tabIndex={on ? 0 : -1} title={title} onClick={() => choose(t)}
                className={cx("relative flex h-9 shrink-0 items-center gap-1.5 px-2 text-xs font-semibold", on ? "text-gold after:absolute after:inset-x-2 after:bottom-0 after:h-0.5 after:rounded-full after:bg-gold" : "text-text-2 hover:text-text-0")}>
                <Icon size={14} strokeWidth={1.8} aria-hidden />
                <span className={cx(!on && "@max-[420px]:sr-only")}>{label}</span>
              </button>
            );
          })}
        </div>
        <button type="button" data-strip-models title="Models: this row beside others in the Lineup, model by model" onClick={() => askLineup(info.tableId)}
          className="flex h-7 shrink-0 items-center gap-1.5 rounded-sm px-2 text-xs font-semibold text-text-2 hover:bg-[var(--hi)] hover:text-text-0">
          <Columns2 size={14} strokeWidth={1.8} aria-hidden />
          <span className="@max-[480px]:sr-only">Models</span>
        </button>
        <span className="min-w-0 flex-1 truncate pl-1 text-xs text-text-3 @max-[760px]:invisible">{trial && previewing ? "One number of this row with another value: tried, not written" : saved ? "The row as it was when the table was last saved" : TAB[tab].title}</span>
        {canTry && (tabs.includes("preview") ? previewing : !folded) && (
          <button type="button" data-strip-try aria-pressed={trial} aria-keyshortcuts="Shift+E" title={trial ? "Close the trial: nothing tried is kept (Shift+E on the model)" : "Try edit: try a value on one number of this row, in three steps beside the model, before anything is written (Shift+E on the model)"} onClick={() => (trial ? void endTrial(info.tableId) : openTrial(info.tableId))}
            className="flex h-7 shrink-0 items-center gap-1.5 rounded-sm px-2 text-xs font-semibold text-text-2 hover:bg-[var(--hi)] hover:text-text-0 aria-pressed:text-gold">
            <SlidersHorizontal size={14} strokeWidth={1.8} aria-hidden />
            <span className="@max-[560px]:sr-only">Try edit</span>
          </button>
        )}
        {previewing && info.state.dirty && (
          <button type="button" data-strip-saved aria-pressed={saved} title={saved ? "Return to edits: the tooltip of the row as it is typed now" : "Show saved: the tooltip of this row as it was when the table was last saved"} onClick={() => (setSavedFor(saved ? null : rowAt), void endTrial(info.tableId))}
            className="flex h-7 shrink-0 items-center gap-1.5 rounded-sm px-2 text-xs font-semibold text-text-2 hover:bg-[var(--hi)] hover:text-text-0 aria-pressed:text-gold">
            {saved ? <PencilLine size={14} strokeWidth={1.8} aria-hidden /> : <History size={14} strokeWidth={1.8} aria-hidden />}
            <span className="@max-[560px]:sr-only">{saved ? "Return to edits" : "Show saved"}</span>
          </button>
        )}
        {previewing && (
          <button type="button" data-strip-pin aria-pressed={here} aria-disabled={!ready && !here ? true : undefined} title={`${here ? "Unpin: stop reading other rows against this row's game stats" : pin ? `Repin: read other rows against this row's game stats, in place of ${pin.name || "the pinned row"}'s` : "Pin stats: hold this row's game stats, and read the other rows of the table against them"} · Alt+R`} onClick={() => toggle.current()}
            className="flex h-7 shrink-0 items-center gap-1.5 rounded-sm px-2 text-xs font-semibold text-text-2 hover:bg-[var(--hi)] hover:text-text-0 aria-disabled:opacity-45 aria-pressed:text-gold">
            {here ? <PinOff size={14} strokeWidth={1.8} aria-hidden /> : <Pin size={14} strokeWidth={1.8} aria-hidden />}
            <span className="@max-[560px]:sr-only">{pinWord(pin, here)}</span>
          </button>
        )}
        {previewing && (
          <button type="button" data-strip-inspect aria-label="Inspect preview" title="Inspect preview: the tooltip in a window of its own, as tall as it is" onClick={() => setInspecting(true)}
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-sm text-text-2 hover:bg-[var(--hi)] hover:text-text-0">
            <Expand size={14} strokeWidth={1.8} aria-hidden />
          </button>
        )}
        <button type="button" aria-expanded={!folded} aria-controls={folded ? undefined : `${id}-panel`} aria-label={folded ? "Show what is under the model" : "Fold what is under the model"} title={folded ? "Show what is under the model" : "Fold what is under the model"} onClick={fold}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-sm text-text-2 hover:bg-[var(--hi)] hover:text-text-0">
          {folded ? <ChevronUp size={15} aria-hidden /> : <ChevronDown size={15} aria-hidden />}
        </button>
      </div>
      {!folded && (
        // Chromium makes a scrolling box a Tab stop, which the window's Tab order does not know.
        <div role="tabpanel" id={`${id}-panel`} aria-labelledby={`${id}-tab-${tab}`} tabIndex={-1} className="min-h-0 overflow-y-auto outline-none">
          {tab === "preview" ? (
            <GamePreview info={info} list={p.list} index={p.row.index} step={p.row.step} revision={p.revision} saved={saved} pinned={here ? null : pin} trying={trial} onTip={(t) => ((tip.current = t), setReady(t !== null))} was={p.was} />
          ) : (
            <Suspense fallback={<p aria-busy="true" className="px-4 pb-3 text-xs text-text-2">Loading…</p>}>
              <Balance info={info} list={p.list} row={p.row} columns={p.columns} revision={p.revision} onShow={p.onShow} onAdjust={canAdjust ? () => setAdjusting(true) : undefined} />
            </Suspense>
          )}
        </div>
      )}
      {/* Over the whole window: the strip is a container of its own, which would hold a fixed layer inside it. */}
      {inspecting && createPortal(
        <Modal title={`Game preview · ${name || "(no name)"}`} width={920} onClose={() => setInspecting(false)} footer={<Button onClick={() => setInspecting(false)}>Close</Button>}>
          <GamePreview info={info} list={p.list} index={p.row.index} step={p.row.step} revision={p.revision} saved={saved} pinned={here ? null : pin} big />
        </Modal>,
        document.body,
      )}
      {adjusting && p.run && createPortal(
        <Suspense fallback={null}>
          <BalanceAdjust info={info} list={p.list} row={p.row} columns={p.columns} metric={String(held.get(`balance:${info.schemaId}:metric`) ?? "")} all={held.get("balance:all") === true} run={p.run} onClose={closeAdjust} />
        </Suspense>,
        document.body,
      )}
    </section>
  );
}
