// The record view's centre (Direction D v31's document): the chosen row's head (its picture, its name, its label and
// the table it is a row of) over its model on the stage. The stage is the record panel's own (RecordStage), given the
// whole centre; the fields stand beside it in the record panel.

import { Fragment, lazy, Suspense, useEffect, useMemo, useRef, type MouseEvent, type ReactNode } from "react";
import { Box, Columns2, Ellipsis, FolderOpen, Network, PanelTop, Table2, type LucideIcon } from "lucide-react";
import { runCommand } from "../../components/frame/run";
import { fileNameOf } from "./fileShow.ts";
import type { ColumnView, FieldEdit, GridView, RowView, Step, TableInfo } from "../../lib/api";
import { RowStar } from "../record/RowStar";
import { useApp } from "../../stores/app";
import { cx, WithReason } from "../../components/ui/primitives";
import { usesOfRow } from "../uses/ofRow";
import { unsavedTabs, untabbed } from "../saveAll/documents";
import { waitingCount } from "../saveAll/waiting";
import { useChanges } from "../../lib/legacy/changeLists";
import { QuickWheel, useQuickWheel } from "../record/QuickWheel";
import { NO_OTHER_CLIENT, quickTools, type QuickId } from "../record/quickTools.ts";
import { askTrial } from "../record/pinStore";
import { isTrialKey } from "../record/trialRules.ts";
import { isPairKey } from "../lineup/pairRules.ts";
import { isValuesKey } from "../record/valuesRules.ts";
import { askPair, askValues } from "./modelAsk";
import { hasForm } from "./recordForm.ts";
import { IconSprite } from "./IconSprite";
import { lookOf, useModelLook } from "./modelLook.ts";
import { factColumns, rowFacts } from "./recordRow";
import { StageDrop } from "./RowDrop";
import type { Run } from "./useChange";

const RecordStage = lazy(() => import("../record/RecordStage"));
const StageStrip = lazy(() => import("../record/StageStrip").then((m) => ({ default: m.StageStrip })));
const NO_EDITS: FieldEdit[] = [];

/** Where the head's buttons lead that the table owns: the row's model in its editor (F6), the row in the grid, and the
 *  row's menu (Alt+.), opened under the button that asked. */
/** `show`: shows another row of the list, by its place in the list. `run`: the table's own way to change (a value
 *  tried under the model is made an edit through it). */
export interface RowWays { model: () => void; /** `model` has a client to read from; false: it only says that it has none. */ models?: boolean; /** The table's rows have an icon in a sheet. */ icon?: boolean; grid: () => void; menu: (e: MouseEvent<HTMLElement>) => void; show?: (index: number) => void; run?: Run }

const NO_OTHER = NO_OTHER_CLIENT;

/** One of the head's ways to see the row (Direction D v31's document head): words beside a picture, the picture alone
 *  where the centre is narrow. */
function Way({ icon: Icon, name, title, chosen, off, bare, onClick }: { icon: LucideIcon; name: string; title: string; chosen?: boolean; off?: boolean; bare?: boolean; onClick?: (e: MouseEvent<HTMLElement>) => void }): ReactNode {
  return (
    <button
      type="button" title={title} aria-label={name} aria-pressed={chosen} disabled={off} onClick={onClick}
      className={cx(
        "studio-button inline-flex h-[30px] shrink-0 items-center gap-1.5 rounded-sm border px-2 text-sm font-medium whitespace-nowrap transition-colors",
        chosen ? "border-[var(--home-tint-edge)] bg-bg-4 text-gold" : "border-transparent text-text-1 hover:bg-bg-3 hover:text-text-0",
      )}
    >
      <Icon size={15} strokeWidth={1.75} className="shrink-0" />
      {!bare && <span className="@max-[700px]:hidden">{name}</span>}
    </button>
  );
}

/** `waiting`: a row is selected whose page of the list is still being read. */
export function RecordCentre(p: { info: TableInfo; row: RowView | undefined; waiting?: boolean; columns: ColumnView[]; list: Step[]; own: boolean; revision: number; ways?: RowWays; head?: GridView | null; /** How many of the row's fields are not as last saved, or "new" for a row added since the save (Properties' "Edits"). */ edited?: number | "new"; /** Opens the row's full editor (Quick tools lead there). */ editor?: () => void; /** The row's fields that are not as last saved, with what they were (recordForm.ts `fieldId`). */ was?: ReadonlyMap<string, string> }) {
  const { info, ways } = p;
  // While the page of a row just chosen is read (a bar of Balance from far down the list), the row before stays drawn:
  // the stage and the strip keep their place, and the keyboard the bar it pressed. With no row selected nothing is kept.
  const where = JSON.stringify(p.list);
  const last = useRef<{ where: string; row: RowView } | null>(null);
  useEffect(() => void (p.row && (last.current = { where, row: p.row })), [p.row, where]);
  const row = p.row ?? (p.waiting && last.current?.where === where ? last.current.row : undefined);
  // The same row of another open client: there is one to lay it beside only while a second client is open.
  const others = useApp((s) => Object.values(s.archives).some((a) => a.client && a.id !== info.archiveId));
  const list = p.list.length === 1 ? p.list[0] : undefined;
  // A model looked at in Properties' picker is drawn here as a draft of the row (modelLook.ts).
  const look = useModelLook((s) => lookOf(s.look, info.tableId, row?.index));
  const name = row ? row.name || row.label : "";
  const at = useMemo(() => factColumns(p.columns), [p.columns]);
  const facts = row ? rowFacts(row, at) : null;
  const said = [facts?.id ?? (row?.name ? row.label : null), facts?.kind ?? null].filter((x): x is string => x !== null);
  // Quick tools: Q on the stage, a right click there that did not drag, or the command (QuickWheel.tsx).
  // Asked for the row that is selected, never for the row before it kept on the stage while the next one is read:
  // the editor, the grid and the workshop go by the selection.
  const quick = useQuickWheel(info.tableId, !!p.row && !!ways);
  // Whether anything waits for a review is read when the wheel opens: nothing behind it changes while it is open.
  const opened = quick.open !== null;
  const tools = useMemo(() => {
    const s = useApp.getState();
    const changed = !opened || unsavedTabs(s).length + untabbed(s).length > 0 || waitingCount(s, useChanges.getState()) > 0;
    return quickTools({ listed: list !== undefined, others, models: ways?.models, changed, editor: !!p.editor });
  }, [list, others, ways?.models, p.editor, opened]);
  const runTool = (id: QuickId) => {
    if (!row || !ways) return;
    if (id === "links" || id === "compare") return void (list !== undefined && usesOfRow(info.tableId, list, row.index, id === "compare" ? "compare" : undefined));
    if (id === "workshop") return ways.model();
    if (id === "grid") return ways.grid();
    if (id === "editor") return p.editor?.();
    void runCommand(id === "history" ? "table.history" : id === "find" ? "record.find" : "review.all");
  };
  return (
    // Where the table has under 780 px (a narrow window with Details open), the list and the fields keep their room and
    // the model gives way: its words would stand over the fields in the 40 px left to it.
    <section aria-label="The selected row's model" className="@container flex min-w-0 flex-1 flex-col overflow-hidden bg-bg-1 @max-[780px]:hidden" {...quick.handlers}
      onKeyDown={(e) => {
        quick.handlers.onKeyDown(e);
        // Shift+E on the model opens or closes "Try edit" (v31's key), as Q opens Quick tools there: a letter typed
        // into the list of rows or a cell of the grid stays a letter.
        if (e.defaultPrevented || !p.row || !quick.onStage(e.target)) return;
        // C there stands the row beside another as "Compare models" (v31's key).
        if (isPairKey({ ...e, isComposing: e.nativeEvent.isComposing })) return void (e.preventDefault(), askPair(info.tableId));
        // Shift+V there stands it beside another as "Compare values" (v31's key).
        if (isValuesKey({ ...e, isComposing: e.nativeEvent.isComposing })) return void (e.preventDefault(), askValues(info.tableId));
        if (isTrialKey({ ...e, isComposing: e.nativeEvent.isComposing }) && askTrial(info.tableId)) e.preventDefault();
      }}>
      {quick.open && row && <QuickWheel name={name} sub={said.join(" · ")} at={quick.open} tools={tools} run={runTool} onClose={quick.close} home={quick.home} />}
      <header className="flex h-[60px] shrink-0 items-center gap-2.5 border-b border-text-0/10 bg-bg-0 pr-3 pl-4">
        {row && (
          <div aria-hidden={row.icon ? undefined : "true"} className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-bg-2 shadow-[inset_0_0_0_1px_var(--color-line-strong)]">
            {row.icon ? <IconSprite cell={row.icon} size={32} label={name} showInitial /> : <span className="text-base font-semibold text-text-2">{name.trim().match(/^./u)?.[0]}</span>}
          </div>
        )}
        <div className="min-w-[96px] flex-1">
          <div className="flex min-w-0 items-center gap-1">
            <h2 className="truncate text-xl font-semibold tracking-tight text-text-0" title={name}>{row ? name : "No row is selected"}</h2>
            {row && p.row === row && <RowStar info={info} head={p.head} row={row} />}
          </div>
          <p className="flex min-w-0 items-center gap-1.5 truncate text-2xs text-text-3">
            {/* Under the name, so the name keeps its room. */}
            {row && p.row === row && !!p.edited && (
              <span data-row-draft className="shrink-0 rounded-xs bg-gold/10 px-1.5 font-medium text-gold ring-1 ring-gold/30 ring-inset" title={p.edited === "new" ? "This row was added since the table was last saved" : `${p.edited} ${p.edited === 1 ? "field of this row is" : "fields of this row are"} not as last saved: "Edits" in Properties shows ${p.edited === 1 ? "it" : "them"}`}>
                {p.edited === "new" ? "New" : "Unsaved"}
              </span>
            )}
            {said.map((s, i) => (
              <Fragment key={i}>
                <span className={i === 0 ? "shrink-0 font-mono tabular" : "min-w-10 truncate"} title={i === 0 ? undefined : s}>{s}</span>
                <span aria-hidden className="h-[3px] w-[3px] shrink-0 rounded-full bg-current" />
              </Fragment>
            ))}
            {info.archiveId !== 0 ? (
              // The file, as a way into the client's files (the command of the same name; Ctrl+Alt+R). It keeps its
              // whole name and the row's kind gives way. Where the line has no room for both (measured: under 740 of
              // the model's width, under 900 beside "Unsaved") it is its folder alone, named in its tooltip and to a
              // screen reader; under 620 it is left to its key and its menu line.
              <button type="button" data-file-show aria-keyshortcuts="Control+Alt+R" title={`Show ${info.title} in the client's Files (Ctrl+Alt+R)`} onClick={() => void runCommand("file.show")} aria-label={`Show ${fileNameOf(info.title)} in the client's Files`}
                className="-mx-1 inline-flex min-w-5 shrink-0 items-center justify-center gap-1 rounded-xs px-1 text-text-1 outline-none hover:bg-bg-3 hover:text-text-0 focus-visible:ring-1 focus-visible:ring-gold @max-[620px]:hidden">
                <FolderOpen size={11} aria-hidden className="shrink-0" />
                <span className={row && p.row === row && p.edited ? "@max-[899px]:sr-only" : "@max-[739px]:sr-only"}>{fileNameOf(info.title)}</span>
              </button>
            ) : (
              <span className="truncate text-text-1" title={info.title}>{fileNameOf(info.title)}</span>
            )}
          </p>
        </div>
        {row && ways && (
          <div role="toolbar" aria-label="This row elsewhere" className="flex shrink-0 items-center gap-0.5">
            <Way icon={PanelTop} name="Details" chosen title="Details: the row's model with its fields beside it (this view)" />
            <Way icon={Box} name="Workshop" title="Workshop: open what this row draws in the model editor (F6)" onClick={ways.model} />
            <Way icon={Table2} name="Grid" title="Grid: show this row in the table's grid, every column in its place" onClick={ways.grid} />
            <WithReason reason={others ? null : NO_OTHER}>
              <Way icon={Columns2} name="Compare" off={!others || list === undefined} title="Compare: the row with this number in the other open clients, field by field" onClick={() => list !== undefined && void usesOfRow(info.tableId, list, row.index, "compare")} />
            </WithReason>
            <span aria-hidden className="mx-1 h-4 w-px shrink-0 bg-line" />
            <Way icon={Network} name="Links" off={list === undefined} title="Links: what uses this row, what it uses and what a change to it reaches" onClick={() => list !== undefined && void usesOfRow(info.tableId, list, row.index)} />
            <Way icon={Ellipsis} name="Actions" bare title="Actions for this row: the row's menu (Alt+.)" onClick={ways.menu} />
          </div>
        )}
      </header>
      {row ? (
        // The model and the line under it: where a row dragged out of the list is let go (rowDrag.ts), and the two
        // places that say so stand over them.
        <div data-row-drop="stage" data-row-table={info.tableId} className="relative flex min-h-0 flex-1 flex-col">
          <Suspense fallback={<div className="flex-1" aria-busy="true" />}>
            <RecordStage tableId={info.tableId} list={p.list} index={row.index} edits={look ?? NO_EDITS} own={p.own} revision={p.revision} tools={ways && { open: ways.model, icon: ways.icon, name }} />
            <StageStrip info={info} list={p.list} row={row} columns={p.columns} revision={p.revision} onShow={ways?.show} run={ways?.run} formed={hasForm(p.head?.typeName ?? "")} was={p.row === row ? p.was : undefined} />
          </Suspense>
          <StageDrop tableId={info.tableId} />
        </div>
      ) : (
        <p className="m-auto px-6 text-center text-xs text-text-2">Select a row in the list to see its model here and its fields beside it.</p>
      )}
    </section>
  );
}
