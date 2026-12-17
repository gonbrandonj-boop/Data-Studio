// Items of one table beside each other: one column an item, one row a field of their forms (compareRows.ts). Opened from
// the item grid's row menu, an item's record editor and a merchant's goods. Reads only: what is not saved yet counts, as
// the table holds it, and the record editor's own draft is laid over its row.

import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { ChevronsLeft, Plus, SquarePen, X } from "lucide-react";
import { api, errorMessage, type FieldEdit, type GridView, type RowView, type Step } from "../../lib/api";
import { isEpisode8 } from "../../lib/legacyTables";
import { useApp } from "../../stores/app";
import { Button, cx, IconButton, Switch } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { MOST_COMPARED } from "../table/menu.ts";
import { useAnnounce } from "../table/Announcer";
import { rowKey } from "../table/common";
import { IconSprite } from "../table/IconSprite";
import { ownOf, type OwnNames } from "../table/ownShown";
import { readOwn } from "../table/ownTypes";
import { cellAt, keyOf, type Get } from "./form.ts";
import { asText, cellWords, compareRows, itemNumber, type CompareCell, type Compared, type CompareRow } from "./compareRows.ts";
import { rowGroups } from "./FormFields";
import type { ItemsOf } from "./goods.ts";
import { NAME_COLORS } from "./item.ts";
import { ItemList } from "./ItemList";

const RECORD: Step[] = ["fixed_record"];
const BYTES = 200; // an item's record is 134 bytes
const NAMES_WIDTH = 200, ITEM_WIDTH = 176;
interface Loaded { key: number; index: number; row: RowView; number: string; item: Compared }

/** The items with these keys, wherever their rows are now; one that is gone is left out. */
async function readAll(table: ItemsOf, own: OwnNames, list: Step[], keys: number[], draft?: { key: number; edits: FieldEdit[] }): Promise<Loaded[]> {
  if (keys.length === 0) return [];
  const head = await api.tableView(table.tableId, list, 0, 500, `key@${keys.join("|")}`, []);
  const rows = keys.flatMap((key) => head.rows.find((r) => rowKey(head, r) === key) ?? []);
  return Promise.all(rows.map((row) => read(table, own, head, list, row, draft?.key === rowKey(head, row) ? draft.edits : [])));
}

/** One item, with `edits` laid over it. */
async function read({ tableId, archiveId }: ItemsOf, own: OwnNames, head: GridView, list: Step[], row: RowView, edits: FieldEdit[]): Promise<Loaded> {
  const at = [...list, row.step];
  const views = new Map<string, GridView>();
  if (head.columns.some((c) => c.key === RECORD[0])) views.set(keyOf(RECORD), await api.tableView(tableId, [...at, ...RECORD], 0, BYTES, "", []));
  // What the row would be: its name, icon and the names of what it points at.
  const now = edits.length ? (await api.tableDraft(tableId, at, edits)).row : row;
  const draft = new Map(edits.map((e) => [keyOf(e.path), e.text]));
  const get: Get = Object.assign((path: Step[]) => draft.get(keyOf(path)) ?? cellAt(head.columns, row.cells, views, path)?.text, { episode8: isEpisode8(useApp.getState(), { archiveId }) });
  return { key: rowKey(head, row), index: row.index, row: now, number: itemNumber(Number(get(["key"]) ?? 0), own), item: { groups: rowGroups(head, get), get, nameOf: (path) => cellAt(head.columns, now.cells, views, path)?.label } };
}

const nameOf = (l: Loaded) => l.row.name || l.row.label;

export default function CompareItems({ table, list, keys, draft, onOpen, openLabel = "Open in the record editor", onClose }: {
  table: ItemsOf;
  list: Step[];
  /** The items' keys. One alone starts with the search for others. */
  keys: number[];
  /** What is typed in the record editor and not applied yet, and its item. */
  draft?: { key: number; edits: FieldEdit[] };
  onOpen?: (index: number, key: number) => void;
  openLabel?: string;
  onClose: () => void;
}) {
  const [order, setOrder] = useState(keys);
  const [loaded, setLoaded] = useState<ReadonlyMap<number, Loaded>>(new Map());
  const [error, setError] = useState<string | null>(null);
  const [gone, setGone] = useState<{ key: number; name: string }[]>([]); // not in the table now; one that comes back has its column again
  const [onlyDiffers, setOnlyDiffers] = useState(true);
  const [adding, setAdding] = useState(keys.length < 2);
  const revision = useApp((s) => s.tablesRevision);
  const toast = useApp((s) => s.toast);
  const announce = useAnnounce();
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    box.current?.focus();
    return () => opener?.focus();
  }, []);
  useEffect(() => {
    let live = true;
    readOwn(table.archiveId).then((own) => readAll(table, own, list, order, draft)).then(
      (all) => {
        if (!live) return;
        const now = new Map(all.map((l) => [l.key, l]));
        const name = (k: number) => (loaded.has(k) ? nameOf(loaded.get(k)!) : (gone.find((g) => g.key === k)?.name ?? itemNumber(k, ownOf(table.archiveId))));
        setGone(order.filter((k) => !now.has(k)).map((key) => ({ key, name: name(key) })));
        setLoaded(now);
        setError(null);
      },
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the editor's draft cannot change under this window, and `loaded` and `gone` only name what is gone
  }, [table.tableId, order, revision]);

  const items = useMemo(() => order.flatMap((k) => loaded.get(k) ?? []), [order, loaded]);
  const all = useMemo(() => compareRows(items.map((l) => l.item)), [items]);
  const differ = all.filter((r) => r.differs).length;
  const shown = onlyDiffers && items.length > 1 ? all.filter((r) => r.differs) : all;
  const here = order.filter((k) => !gone.some((g) => g.key === k));
  const full = here.length >= MOST_COMPARED;
  const add = (key: number, name: string) => {
    if (here.includes(key)) return announce(`${name} is already here`);
    if (full) return announce(`${MOST_COMPARED} items at most`);
    setOrder([...here, key]); // what is gone is not waited for any more
    announce(`${name} added`);
  };
  const copy = () =>
    void navigator.clipboard.writeText(asText(items.map((l) => ({ name: nameOf(l), number: l.number })), shown)).then(
      () => toast("ok", `Copied ${shown.length} rows`),
      (e: unknown) => toast("error", errorMessage(e)),
    );

  return (
    <Modal title="Compare items" onClose={onClose} width={Math.min(1240, window.innerWidth - 48)}>
      <div ref={box} tabIndex={-1} className="flex flex-col gap-3 outline-none">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <Switch on={onlyDiffers} onChange={setOnlyDiffers}>Only differences</Switch>
          <p aria-live="polite" className="text-xs text-text-2">{items.length > 1 ? `${differ} of ${all.length} values differ` : "Add an item to compare with"}</p>
          <div className="ml-auto flex gap-2">
            <Button icon={Plus} aria-pressed={adding} disabled={full && !adding} title={full ? `${MOST_COMPARED} items at most` : undefined} onClick={() => setAdding((on) => !on)}>{adding ? "Close the search" : "Add an item…"}</Button>
            <Button disabled={shown.length === 0} title="Tab separated, for a spreadsheet: the rows shown here" onClick={copy}>Copy as text</Button>
          </div>
        </div>
        {gone.length > 0 && <p role="status" className="text-sm text-text-1">{gone.map((g) => g.name).join(", ")}: no longer in the table</p>}
        {error && <p role="alert" className="text-sm text-err">{error}</p>}
        {adding && (
          <section aria-label="Add an item" className="flex flex-col gap-2 rounded-sm border border-line p-3">
            <ItemList key={table.tableId} id="compare" label="Items to add" table={table} onAdd={(r) => add(r.key, r.name)} height="h-[min(300px,34vh)]" />
            <p className="text-2xs text-text-2">Double-click an item to add it, or choose it with the arrow keys and press Enter.</p>
          </section>
        )}
        {items.length > 0 && (
          <div role="region" aria-label="The items beside each other" tabIndex={0} className="max-h-[calc(85vh-150px)] overflow-auto rounded-sm border border-line outline-none focus-visible:border-gold">
            <table className="w-full table-fixed border-separate border-spacing-0 text-xs" style={{ minWidth: NAMES_WIDTH + items.length * ITEM_WIDTH }}>
              <thead>
                <tr>
                  <th scope="col" className="sticky top-0 left-0 z-[3] border-r border-b border-line bg-bg-1 px-2 py-2 text-left align-bottom font-normal text-text-2" style={{ width: NAMES_WIDTH }}>Value</th>
                  {items.map((l, i) => (
                    <th key={l.key} scope="col" className="sticky top-0 z-[2] border-b border-line bg-bg-1 px-2 py-2 text-left align-top font-normal">
                      <div className="flex items-start gap-2">
                        {l.row.icon && <IconSprite cell={l.row.icon} size={32} label="" />}
                        <div className="min-w-0 flex-1">
                          <div className="font-semibold wrap-anywhere text-text-0">{nameOf(l)}</div>
                          <div className="text-text-2">{l.number}</div>
                          {draft?.key === l.key && draft.edits.length > 0 && <div className="text-gold-strong">With what is not applied yet</div>}
                        </div>
                      </div>
                      <div className="mt-1 flex items-center">
                        {i === 0 ? <span className="px-1 text-text-2">The others are compared with this one</span> : <IconButton icon={ChevronsLeft} label={`Put ${nameOf(l)} first`} onClick={() => setOrder([l.key, ...order.filter((x) => x !== l.key)])} />}
                        <span className="ml-auto flex">
                          {onOpen && <IconButton icon={SquarePen} label={`${openLabel}: ${nameOf(l)}`} onClick={() => onOpen(l.index, l.key)} />}
                          <IconButton icon={X} label={`Remove ${nameOf(l)} from here`} disabled={items.length < 2} onClick={() => setOrder(order.filter((x) => x !== l.key))} />
                        </span>
                      </div>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {shown.map((r, i) => (
                  <Fragment key={r.id}>
                    {shown[i - 1]?.group !== r.group && (
                      <tr><th scope="colgroup" colSpan={items.length + 1} className="border-b border-line bg-bg-1 p-0 text-left font-semibold text-text-0"><span className="sticky left-0 inline-block px-2 py-1.5">{r.group}</span></th></tr>
                    )}
                    <Row r={r} icons={items.map((l) => l.row)} />
                  </Fragment>
                ))}
              </tbody>
            </table>
            {shown.length === 0 && <p className="p-3 text-sm text-text-1">Every value is the same.</p>}
          </div>
        )}
      </div>
    </Modal>
  );
}

function Row({ r, icons }: { r: CompareRow; icons: RowView[] }) {
  return (
    <tr>
      <th scope="row" title={r.hint} className="sticky left-0 z-[1] border-r border-b border-line bg-bg-0 px-2 py-1.5 text-left align-top font-normal text-text-1">
        <span className="flex gap-1.5">
          <span className="w-3 shrink-0 text-center font-semibold text-gold-strong" title={r.differs ? "The items differ" : undefined}>{r.differs && <><span aria-hidden>≠</span><span className="sr-only">Differs: </span></>}</span>
          <span>{r.label}{r.unit && <span className="text-text-2"> ({r.unit})</span>}</span>
        </span>
      </th>
      {r.cells.map((c, i) => {
        const other = r.differs && i > 0 && cellWords(c) !== cellWords(r.cells[0]!);
        return (
          <td key={i} data-selectable className={cx("border-b border-line px-2 py-1.5 align-top wrap-anywhere whitespace-pre-line", other ? "bg-gold/10 font-semibold text-text-0" : "text-text-1", !c && "text-text-3")}>
            <Value c={c} control={r.control} row={icons[i]!} />
          </td>
        );
      })}
    </tr>
  );
}

function Value({ c, control, row }: { c: CompareCell | null; control: CompareRow["control"]; row: RowView }) {
  if (!c) return <><span aria-hidden>–</span><span className="sr-only">this kind of item has none</span></>;
  if (c.raw === "") return <span className="text-text-3">(empty)</span>;
  return (
    <span className="inline-flex flex-wrap items-center gap-x-2">
      {control === "icon" && row.icon && <IconSprite cell={row.icon} size={24} label="" />}
      {control === "color" && NAME_COLORS[Number(c.raw)] && <span aria-hidden className="h-3 w-3 rounded-full ring-1 ring-line-strong" style={{ background: NAME_COLORS[Number(c.raw)] }} />}
      <span className="tabular">{cellWords(c)}</span>
      {c.delta && <span className="font-normal text-text-2 tabular">{c.delta}</span>}
    </span>
  );
}
