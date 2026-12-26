// The record view's "Game preview" (Direction D v31's strip under an item's model, a tab of StageStrip.tsx, which has
// its name and its fold): the selected item as the game's
// shop draws its tooltip, from the row as the table holds it now, edits not yet saved included. Reads only: the row
// and its 134-byte record, as the record editor reads them, and the editor's own tooltip rules (tooltip.ts).
// Two ways of reading it against another (stripRules.ts): beside the stats that are pinned, and as the row was when
// the table was last saved (the host takes the unsaved steps back on a copy; nothing of the open table moves).

import { useEffect, useMemo, useState } from "react";
import { History, MousePointer2, PencilLine, Pin, SlidersHorizontal } from "lucide-react";
import { api, errorMessage, type GridView, type SavedRow, type Step, type TableInfo } from "../../lib/api";
import { isEpisode8 } from "../../lib/legacyTables";
import { useApp } from "../../stores/app";
import { cx } from "../../components/ui/primitives";
import { useOwnNames } from "../table/ownTypes";
import { cellAt, keyOf, readField, typeAt, type Field, type Get } from "./form.ts";
import { itemForm } from "./item.ts";
import { askField } from "./pinStore";
import { tilesOf } from "./readout.ts";
import { fieldId, formGroups } from "../table/recordForm.ts";
import { GameTooltip } from "./GameTooltip";
import { hasGamePreview, PREVIEW_BYTES, PREVIEW_LISTS, previewList } from "./previewRules.ts";
import { diffSaid, tipDiff, type Pinned } from "./stripRules.ts";
import { itemTooltip, type Tooltip } from "./tooltip.ts";
import { tried, trialFields, trialId, trialSaid } from "./trialRules.ts";
import { useTrials } from "./trialStore";

/** Whether two tooltips read against each other show what differs alone: the choice last made, for as long as the studio runs. */
let keptOnly = false;

/** `at`: the row it was read for. */
type Read = { at: string; head: GridView; views: Map<string, GridView> };
/** The row as it was saved; `row` null: it was not there then. */
type Was = { at: string; row: SavedRow | null } | { at: string; failed: string };

const BOX = "w-fit max-w-[min(100%,460px)] min-w-[260px]";
/** Two tooltips: side by side where two fit, each as wide as the other; one under the other in a narrow strip. */
const TWO = "grid max-w-[860px] grid-cols-[repeat(auto-fit,minmax(230px,1fr))] items-start gap-3";

/**
 * `index`: the row's place in its list. `revision`: asks again when a file was saved or read anew. `saved`: draw the
 * row as it was when the table was last saved. `pinned`: the stats of another row, drawn beside this one's.
 * `trying`: a value is being tried on the row (TryEdit.tsx): the tooltip with it is drawn beside the row's own.
 * `big`: in a window of its own ("Inspect preview"): as tall as it is, the window scrolls.
 * `onTip`: this row's tooltip once it is read, null until then (what a pin takes).
 */
export function GamePreview(p: { info: TableInfo; list: Step[]; index: number; revision: number; saved?: boolean; pinned?: Pinned | null; trying?: boolean; big?: boolean; onTip?: (tip: Tooltip | null) => void; /** The row's own step at `index`: another row come to that place (a row added or removed) is not shown as this one. */ step?: Step; /** The row's fields not as last saved, with what they were: its numbers beside the tooltip say so. */ was?: ReadonlyMap<string, string> }) {
  const { info, list, index } = p;
  const tableId = info.tableId;
  const [read, setRead] = useState<Read | null>(null);
  const [broke, setBroke] = useState<{ at: string; text: string } | null>(null);
  const setFailed = (text: string | null) => setBroke(text === null ? null : { at, text });
  const [was, setWas] = useState<Was | null>(null);
  const [only, setOnlyNow] = useState(keptOnly);
  const onlyButton = (
    <button type="button" data-preview-only aria-pressed={only} title={only ? "Every line of both tooltips again" : "Only the lines that differ, under each name"} onClick={() => setOnlyNow((keptOnly = !only))}
      className="ml-2 rounded-xs border border-line-strong px-1.5 py-px text-2xs font-semibold text-text-2 hover:text-text-0 aria-pressed:border-gold/50 aria-pressed:bg-gold/10 aria-pressed:text-gold">
      Only what differs
    </button>
  );
  const episode8 = useApp((s) => isEpisode8(s, info));
  const own = useOwnNames(info.archiveId);
  // The table's own revision moves with every edit, undo and redo: the preview follows them.
  const edited = info.state.revision;
  const at = JSON.stringify([tableId, list, index, p.step ?? null]);
  useEffect(() => {
    let live = true;
    void (async () => {
      const head = await api.tableView(tableId, list, index, 1, "", []);
      const row = head.rows[0];
      if (!row || !hasGamePreview(head.typeName)) return live && (setRead(null), setFailed(null));
      const lists = await Promise.all(
        (PREVIEW_LISTS[head.typeName] ?? []).map((name) => api.tableView(tableId, previewList(list, row.step, name), 0, PREVIEW_BYTES, "", []).then((v) => [keyOf([name]), v] as const, () => null)),
      );
      if (live) (setRead({ at, head, views: new Map(lists.flatMap((l) => (l ? [l] : []))) }), setFailed(null));
    })().catch((e: unknown) => live && (setRead(null), setFailed(errorMessage(e))));
    return () => void (live = false);
  }, [tableId, list, index, edited, p.revision]);
  const getOf = (head: GridView, views: ReadonlyMap<string, GridView>): Get | null => {
    const row = head.rows[0];
    return row ? Object.assign((path: Step[]) => cellAt(head.columns, row.cells, views, path)?.text, { own, episode8 }) : null;
  };
  const tipOf = (head: GridView, views: ReadonlyMap<string, GridView>): Tooltip | null => {
    const get = getOf(head, views);
    return get && itemTooltip(get);
  };
  const get = useMemo(() => (read ? getOf(read.head, read.views) : null), [read, own, episode8]); // eslint-disable-line react-hooks/exhaustive-deps
  const tip = useMemo(() => get && itemTooltip(get), [get]);
  // The numbers beside the tooltip: the row's own fields as its form holds them, and what they were when saved.
  const before = p.was;
  const tiles = useMemo(() => {
    if (!get || info.schemaId !== "ITEM") return [];
    const fields = itemForm(get).flatMap((g) => g.fields);
    const now = (f: Field) => readField(f, get);
    return tilesOf(fields, now, (f) => before?.get(fieldId(f)) ?? now(f));
  }, [get, before, info.schemaId]);
  const failed = broke?.at === at ? broke.text : null; // of the row asked for: never another row's said for this one
  const stale = !failed && read?.at !== at;
  const mine = tip && !stale ? tip : null;
  const { onTip } = p;
  useEffect(() => onTip?.(mine), [mine]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => onTip?.(null), []); // eslint-disable-line react-hooks/exhaustive-deps

  // The saved row is asked for only while it is shown, and again after every edit: what counts as saved is worked
  // out from the unsaved steps.
  const typeName = read?.head.typeName ?? null;
  useEffect(() => {
    if (!p.saved || typeName === null) return void setWas(null);
    let live = true;
    api.tableSavedRow(tableId, list, index, PREVIEW_LISTS[typeName] ?? [], PREVIEW_BYTES).then(
      (row) => live && setWas({ at, row }),
      (e: unknown) => live && setWas({ at, failed: errorMessage(e) }),
    );
    return () => void (live = false);
  }, [p.saved, typeName, tableId, list, index, edited, p.revision]); // eslint-disable-line react-hooks/exhaustive-deps
  const wasMine = was?.at === at ? was : null;
  const savedTip = useMemo(() => (wasMine && "row" in wasMine && wasMine.row ? tipOf(wasMine.row.head, new Map(wasMine.row.views.map(([name, v]) => [keyOf([name]), v]))) : null), [wasMine, own, episode8]); // eslint-disable-line react-hooks/exhaustive-deps

  // The value being tried on this row (trialStore.ts), and the row's tooltip with it.
  const trying = useTrials((s) => (p.trying ? (s[tableId]?.tried ?? null) : null));
  const trialOf = useMemo(() => {
    if (!trying || !read || !get) return null;
    const field = trialFields(formGroups(read.head.typeName, get).groups, get, (path) => typeAt(read.head, read.views, path)).flatMap((g) => g.fields).find((f) => trialId(f) === trying.field);
    return field ? { field, value: trying.value } : null;
  }, [trying, read, get]);
  const trial = useMemo(() => (trialOf && get ? itemTooltip(tried(get, trialOf.field, trialOf.value)) : null), [trialOf, get]);

  if (!tip && !failed) return null;
  const pin = p.pinned && !p.saved ? p.pinned : null;
  const body = () => {
    if (failed) return <p role="alert" className="text-xs text-warn">The preview could not be read: {failed}</p>;
    if (!tip) return null;
    // A value tried on the row (TryEdit.tsx, over Properties): the tooltip with it beside the tooltip as the row is.
    // Nothing is written by it. Not while another row is read: the value was tried on the row before.
    if (trial && trialOf && !stale && !p.saved) {
      const d = tipDiff(tip, trial, true);
      return (
        <div data-preview-trial>
          <p role="status" data-trial-said className="mb-1.5 text-xs text-text-1">
            {trialSaid(trialOf.field.label, readField(trialOf.field, get!) ?? "", trialOf.value)}{` · ${diffSaid(d.count).toLowerCase()} in the tooltip`}
            <span className="text-text-3"> · tried, not written</span>
          </p>
          <div className={TWO}>
            <figure className="min-w-0">
              <figcaption className="mb-1 flex items-center gap-1.5 text-2xs font-semibold text-text-1"><MousePointer2 size={12} aria-hidden />As the row is</figcaption>
              <GameTooltip tip={tip} marks={d.a} />
            </figure>
            <figure className="min-w-0">
              <figcaption className="mb-1 flex items-center gap-1.5 text-2xs font-semibold text-text-1"><SlidersHorizontal size={12} aria-hidden />With {trialOf.field.label} {trialOf.value}</figcaption>
              <GameTooltip tip={trial} marks={d.b} />
            </figure>
          </div>
        </div>
      );
    }
    if (p.saved) {
      if (!wasMine || stale) return <p role="status" aria-busy="true" className="text-xs text-text-2">Reading the saved values…</p>;
      if ("failed" in wasMine) return <p role="alert" className="text-xs text-warn">The saved values could not be read: {wasMine.failed}</p>;
      if (!savedTip) return <p role="status" data-saved-none className="max-w-[460px] text-xs text-text-1">This row has no saved values to show: it was added or put back since the table was last saved, or what was saved is saved nowhere any more.</p>;
      const d = tipDiff(savedTip, tip, true);
      return (
        <div data-preview-saved>
          <p className="mb-1.5 text-xs text-text-1"><span role="status">{d.count === 0 ? "This row is as it was saved" : `${diffSaid(d.count)} between what was saved and what is typed now`}</span>{d.count > 0 && onlyButton}</p>
          <div className={d.count > 0 ? TWO : BOX}>
            <figure className="min-w-0">
              <figcaption className="mb-1 flex items-center gap-1.5 text-2xs font-semibold text-text-1"><History size={12} aria-hidden />As last saved</figcaption>
              <GameTooltip tip={savedTip} marks={d.a} only={only && d.count > 0} />
            </figure>
            {d.count > 0 && (
              <figure className="min-w-0">
                <figcaption className="mb-1 flex items-center gap-1.5 text-2xs font-semibold text-text-1"><PencilLine size={12} aria-hidden />As typed now</figcaption>
                <GameTooltip tip={tip} marks={d.b} only={only} />
              </figure>
            )}
          </div>
        </div>
      );
    }
    if (pin) {
      const d = tipDiff(tip, pin.tip, false);
      return (
        <div data-preview-pinned>
          <p className="mb-1.5 text-xs text-text-1"><span role="status">{diffSaid(d.count)}<span className="text-text-3"> · the pinned stats are as they were when pinned</span></span>{d.count > 0 && onlyButton}</p>
          <div className={TWO}>
            <figure className="min-w-0">
              <figcaption className="mb-1 flex items-center gap-1.5 text-2xs font-semibold text-text-1"><MousePointer2 size={12} aria-hidden />This row</figcaption>
              <GameTooltip tip={tip} marks={d.a} only={only && d.count > 0} />
            </figure>
            <figure className="min-w-0">
              <figcaption className="mb-1 flex items-center gap-1.5 text-2xs font-semibold text-text-1"><Pin size={12} aria-hidden />Pinned: <span className="truncate font-normal">{pin.name || "(no name)"}</span></figcaption>
              <GameTooltip tip={pin.tip} marks={d.b} only={only && d.count > 0} />
            </figure>
          </div>
        </div>
      );
    }
    return (
      <div className="flex flex-wrap items-start gap-3">
        <div className={BOX}><GameTooltip tip={tip} /></div>
        {/* The row's own numbers, each a way to its field in Properties (readout.ts). Not while the next row is read. */}
        {tiles.length > 0 && !stale && !p.big && (
          <div role="group" aria-label="This item's numbers" data-readout className="grid max-w-[372px] min-w-[224px] flex-1 grid-cols-[repeat(auto-fill,minmax(108px,1fr))] gap-1.5">
            {tiles.map((x) => (
              <button key={x.label} type="button" data-readout-tile={x.label} title={`${x.label}: ${x.value}${x.was !== null ? `, saved as ${x.was}` : ""}. Go to its field in Properties`} aria-label={`${x.label} ${x.value}${x.was !== null ? `, saved as ${x.was}` : ""}. Go to its field in Properties`} onClick={() => askField(tableId, x.part)}
                className={cx("flex min-w-0 flex-col items-start rounded-sm border px-2.5 py-1.5 text-left outline-none hover:bg-bg-3 focus-visible:border-gold", x.was !== null ? "border-gold/50 bg-gold/5" : "border-line bg-bg-1")}>
                <span className="max-w-full truncate text-2xs text-text-2">{x.label}</span>
                <span className="max-w-full truncate font-mono text-sm font-semibold text-text-0 tabular">{x.value}</span>
                {x.was !== null && <span data-readout-was className="max-w-full truncate font-mono text-2xs text-gold tabular">{x.moved ?? `was ${x.was}`}</span>}
              </button>
            ))}
          </div>
        )}
      </div>
    );
  };
  return (
    // Until the row's own tooltip is read, the one before it keeps the strip's height and is drawn pale: it is not this row's.
    <div data-game-preview aria-busy={stale || undefined} className={cx(p.big ? "min-h-[200px]" : "max-h-[38vh] overflow-auto px-4 pb-3", stale && "opacity-40")}>
      {body()}
    </div>
  );
}
