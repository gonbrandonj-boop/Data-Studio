// A merchant's goods in its record editor, as shStudio's Merchant Editor shows them: the items it sells, one row a slot
// (type, id, name, level), beside every item of the item table by the item grid's filters (ItemList.tsx); "<<", a double
// click or a drag puts the chosen one in the selected slot, or the first empty one. Nothing here writes: each change goes
// into the editor's draft (`form.fill`), slot by slot. Also the NPC form's lists after its first group (NpcLists).

import { lazy, Suspense, useEffect, useState } from "react";
import { ListTree, X } from "lucide-react";
import { api, type IconCell, type Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, cx, IconButton, TextInput } from "../../components/ui/primitives";
import { keyOf as pathKey, type Field, type Group } from "./form.ts";
import { FieldView, Groups, lockReason, type Form } from "./FormFields";
import { IconSprite } from "../table/IconSprite";
import { dropEvent, goodsEvent, goodsShown, growsSlot, hasItem, isEmpty, keyOf, slotsOf, type GoodsEvent, type Item } from "./goods.ts";
import { ItemList, type ListedItem } from "./ItemList";
import { useGoodsDrag } from "./useGoodsDrag";
import type { ItemTable } from "./useItemTable";

const CompareItems = lazy(() => import("./CompareItems"));

const GOODS = "Goods";
const ITEMS: Step[] = ["items"];
type Info = { name: string; level: string; icon?: IconCell };
type Known = ReadonlyMap<number, Info>;
const ICON = 24;
const NONE: Known = new Map();
const MISSING = "Not in the item table";

/** The NPC form's groups after its first: the goods as a merchant's, the others as every form shows them. */
/** `addSlot`: a new slot holding `item` at the end of the goods, written to the table at once (Undo takes it back); null
 *  for an NPC that is no merchant, whose goods the file cannot save. */
export function NpcLists({ form, groups, opened, items, addSlot, leave }: { form: Form; groups: Group[]; opened?: string; items: ItemTable; addSlot: AddSlot; leave: Leave }) {
  return groups.map((g) =>
    g.name === GOODS && g.fields.length === 1 && g.fields[0]!.control === "list" ? <Goods key={g.name} form={form} f={g.fields[0]!} items={items} addSlot={addSlot} leave={leave} /> : <Groups key={g.name} form={form} groups={[g]} opened={opened} />,
  );
}

/** Names, levels and icons of items by their key, from the open item table (`keys`: `a|b|c`). */
async function itemRows(tableId: number, keys: string): Promise<(Item & Info)[]> {
  const view = await api.tableView(tableId, ITEMS, 0, 500, `key@${keys}`, []);
  const at = (key: string) => view.columns.findIndex((c) => c.key === key);
  const [k, level] = [at("key"), at("required_level")];
  return view.rows.map((r) => {
    const key = Number(r.cells[k]?.text ?? r.label);
    return { type: key >> 8, id: key & 255, name: r.name ?? r.label, level: r.cells[level]?.text ?? "", icon: r.icon };
  });
}

type AddSlot = ((item: Item) => Promise<boolean>) | null;
/** Closes the editor, after asking about what is not applied, and then does `go`. */
type Leave = (go: () => void) => void;

function Goods({ form, f, items, addSlot, leave }: { form: Form; f: Field; items: ItemTable; addSlot: AddSlot; leave: Leave }) {
  const path = f.at[0] as Step[];
  const view = form.views.get(pathKey(path));
  const failed = form.failed.get(pathKey(path));
  const { load } = form;
  useEffect(() => {
    if (!view && failed === undefined && form.cell(path)) load(path);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `form` and `path` are made again each render; `view` and `failed` are what they hold at that path
  }, [view, failed, load]);
  const slots = slotsOf(path, (view?.rows ?? []).map((r) => r.step), form.get, (p) => form.typed.has(pathKey(p)));
  const hidden = view ? view.count - view.rows.length : 0;
  const [selected, setSelected] = useState<number | null>(null);
  const [words, setWords] = useState<string | null>(null); // why the last action wrote nothing
  const [known, setKnown] = useState<Known>(NONE);
  const tableId = items && "table" in items ? items.table.tableId : null;
  const revision = useApp((s) => s.tablesRevision);
  const sold = [...new Set(slots.filter(hasItem).map(keyOf))].sort((a, b) => a - b).join("|");
  useEffect(() => {
    if (tableId === null || sold === "") return;
    let live = true;
    itemRows(tableId, sold).then(
      (rows) => {
        if (!live) return;
        const missing = sold.split("|").map(Number).filter((k) => !rows.some((r) => keyOf(r) === k));
        setKnown((old) => new Map([...old, ...rows.map((r): [number, Info] => [keyOf(r), r]), ...missing.map((k): [number, Info] => [k, { name: MISSING, level: "" }])]));
      },
      () => undefined, // the names under the boxes still say what each slot holds
    );
    return () => void (live = false);
  }, [tableId, sold, revision]);

  const { drag, ghost, row: dragRow } = useGoodsDrag((from, place) => {
    const e = dropEvent(from, place);
    if (e && !locked) act(e); // the table may have been locked meanwhile
  });

  if (!form.cell(path) || !goodsShown(f, view, form.query)) return null;
  const locked = slots.length ? lockReason(form, [...path, slots[0]!.step, "type"]) : form.editable ? null : "It cannot be edited here";
  const at = selected !== null && selected < slots.length ? selected : null;
  // Every gesture is one goodsEvent (goods.ts): its words, the selection after it, and its writes into the draft.
  function act(e: GoodsEvent) {
    if (addSlot && e.kind === "add" && growsSlot({ path, slots, hidden }, e)) {
      setWords(null);
      void addSlot(e.item).then((ok) => ok && load(path));
      return;
    }
    const done = goodsEvent({ path, slots, hidden }, at, e);
    setWords(done.words);
    setSelected(done.selected);
    if (done.writes.length > 0) form.fill(done.writes);
  }
  // The boxes show the numbers; the name and level are in their own columns.
  const boxes: Form = { ...form, nameOf: () => undefined };

  return (
    <section data-group={GOODS} data-field="shop_items" className="@container scroll-mt-2 border-b border-line py-4">
      <div className="mb-3 flex items-center gap-3">
        <h3 className="text-[15px] font-semibold text-text-0">{GOODS}</h3>
        <span className="text-xs text-text-2">{view ? `${view.count} slots${hidden > 0 ? `, the first ${slots.length} shown` : ""}, ${slots.filter(hasItem).length} of those with an item` : ""}</span>
        <button type="button" title="Add or remove slots in the table" onClick={() => form.openList(path)} className="ml-auto inline-flex items-center gap-1 text-xs text-text-2 hover:text-gold-strong">
          <ListTree size={12} />
          Open in the table
        </button>
      </div>
      {f.hint && <p className="mb-2 text-2xs text-text-2">{f.hint}</p>}
      {failed !== undefined ? (
        <p className="text-xs text-text-2">{failed}</p>
      ) : !view ? (
        <p className="text-xs text-text-2">Loading…</p>
      ) : slots.length === 0 && !addSlot ? (
        <p className="text-xs text-text-2">This NPC sells nothing: only a merchant (Type 1) sells goods.</p>
      ) : (
        <div className="grid grid-cols-1 gap-4 @min-[760px]:grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)]">
          <div className="flex min-w-0 flex-col gap-2">
            <h4 className="text-sm font-semibold text-text-0">Sold items</h4>
            {hidden > 0 && <p className="text-xs text-warn">Slots 1 to {slots.length} are shown here; the other {hidden} are only in the table (Open in the table).</p>}
            <div data-slot="" className={cx("max-h-[420px] overflow-y-auto rounded-sm border", drag?.over === "" ? "border-gold" : "border-line")}>
              <table className="w-full border-collapse text-xs">
                <thead className="sticky top-0 z-[1] bg-bg-1 text-left text-text-2">
                  <tr>
                    <th className="w-12 px-2 py-1 font-normal">Slot</th>
                    <th className="w-[76px] py-1 font-normal">Type</th>
                    <th className="w-[76px] py-1 font-normal">ID</th>
                    <th className="py-1 pl-2 font-normal">Name</th>
                    <th className="w-12 py-1 font-normal">Level</th>
                    <th className="w-9 py-1"><span className="sr-only">Remove</span></th>
                  </tr>
                </thead>
                <tbody>
                  {slots.length === 0 && (
                    <tr>
                      <td colSpan={6} className="px-2 py-3 text-text-2">Nothing sold yet: add an item from the list. Each one goes into a new slot.</td>
                    </tr>
                  )}
                  {slots.map((s, i) => {
                    const info = known.get(keyOf(s));
                    const name = !hasItem(s) ? "" : (info?.name ?? form.nameOf([...path, s.step, "type_id"]) ?? form.nameOf([...path, s.step, "type"]) ?? "");
                    const cell = (key: string): Field => ({ label: `${key === "type" ? "Type" : "ID"} ${i + 1}`, at: [[...path, s.step, key]] });
                    return (
                      <tr
                        key={String(s.step)}
                        aria-selected={i === at}
                        data-slot={i}
                        {...(!locked && hasItem(s) && !s.typed && dragRow({ slot: i, held: { type: s.type, id: s.id } }, name))}
                        onClick={() => setSelected(i)}
                        className={cx("border-t border-line align-top select-none", drag?.over === String(i) ? "bg-gold/20" : i === at ? "bg-gold/10" : "hover:bg-bg-2")}
                      >
                        <td className="px-2 py-1">
                          <button type="button" aria-pressed={i === at} aria-label={`Slot ${i + 1}`} onClick={(e) => (e.stopPropagation(), setSelected(i === at ? null : i))} className={cx("h-7 w-8 rounded-sm border font-mono tabular", i === at ? "border-gold text-gold-strong" : "border-line-strong text-text-1")}>
                            {i + 1}
                          </button>
                        </td>
                        <td className="py-1 pr-1"><FieldView form={boxes} f={cell("type")} bare /></td>
                        <td className="py-1 pr-1"><FieldView form={boxes} f={cell("type_id")} bare /></td>
                        <td className={cx("py-1 pl-2", !hasItem(s) ? "text-text-3" : name === MISSING ? "text-warn" : "text-gold")}>
                          <div className="flex min-h-7 items-center gap-2">
                            {hasItem(s) && info?.icon && <IconSprite cell={info.icon} size={ICON} label="" />}
                            {!hasItem(s) ? "empty" : name || "…"}
                          </div>
                        </td>
                        <td className="py-2 text-text-1 tabular">{info?.level ?? ""}</td>
                        <td className="py-1">
                          {hasItem(s) && !locked && <IconButton icon={X} label={`Empty slot ${i + 1}`} onClick={(e) => (e.stopPropagation(), act({ kind: "empty", at: i }))} />}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
            {at !== null && !locked && <SlotTools at={at} count={slots.length} onEmpty={() => act({ kind: "empty", at })} onMove={(to) => act({ kind: "move", from: at, to })} empty={!hasItem(slots[at]!)} />}
            {words && <p role="alert" className="text-xs text-warn">{words}</p>}
          </div>
          <Available items={items} leave={leave} locked={locked} target={at !== null ? `slot ${at + 1}` : slots.some(isEmpty) || !addSlot ? "the first empty slot" : "a new slot"} onAdd={(item) => act({ kind: "add", item, at })} dragRow={dragRow} />
        </div>
      )}
      {drag && (
        <div ref={ghost} aria-hidden="true" style={{ translate: drag.translate }} className="pointer-events-none fixed top-0 left-0 z-50 max-w-64 truncate rounded-sm border border-gold bg-bg-1 px-2 py-1 text-xs text-text-0 shadow-xl">
          {drag.name}
        </div>
      )}
    </section>
  );
}

/** The selected slot's own actions: an explicit removal, and a move to an empty slot. */
function SlotTools({ at, count, empty, onEmpty, onMove }: { at: number; count: number; empty: boolean; onEmpty: () => void; onMove: (to: number) => void }) {
  const [to, setTo] = useState("");
  const n = Number(to);
  const valid = /^\d+$/.test(to.trim()) && n >= 1 && n <= count && n !== at + 1;
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs">
      <span className="text-text-1">Slot {at + 1}:</span>
      <Button className="h-7 text-xs" disabled={empty} onClick={onEmpty}>Empty this slot</Button>
      <label className="flex items-center gap-1.5 text-text-1">
        Move to slot
        <TextInput value={to} inputMode="numeric" onChange={(e) => setTo(e.target.value)} aria-label="Slot to move the item to" className="w-16" disabled={empty} />
      </label>
      <Button className="h-7 text-xs" disabled={empty || !valid} onClick={() => (onMove(n - 1), setTo(""))}>Move</Button>
      <span className="text-text-2">Only into an empty slot: no other slot moves.</span>
    </div>
  );
}

/** Every item there is to sell, by the item grid's own filters, to put in a slot. */
function Available({ items, leave, locked, target, onAdd, dragRow }: { items: ItemTable; leave: Leave; locked: string | null; target: string; onAdd: (item: Item) => void; dragRow: ReturnType<typeof useGoodsDrag>["row"] }) {
  const [pick, setPick] = useState<ListedItem | undefined>();
  const [comparing, setComparing] = useState<number[] | null>(null);
  const found = items && "table" in items ? items : null;
  return (
    <>
      <div className="flex items-start justify-center @min-[760px]:pt-24">
        <Button
          tone="primary"
          disabled={!pick || !!locked}
          title={locked ?? `Put the chosen item in ${target}`}
          aria-label={`Put the chosen item in ${target}`}
          onClick={() => pick && onAdd(pick)}
        >
          {"<< Add"}
        </Button>
      </div>
      <div className="flex min-w-0 flex-col gap-2">
        <h4 className="text-sm font-semibold text-text-0">Available items</h4>
        {found && <p className="text-2xs break-words text-text-2">{found.source}</p>}
        {!found ? (
          <p className="text-xs text-text-2" aria-live="polite">{items && "why" in items ? items.why : "Looking for the item table…"}</p>
        ) : (
          <>
            <ItemList
              key={found.table.tableId} id="goods" label="Available items" table={found.table} onPick={setPick} onAdd={(r) => !locked && onAdd(r)} onCompare={setComparing}
              rowProps={(r) => (locked ? {} : dragRow({ item: { type: r.type, id: r.id } }, r.name))}
            />
            <p className="text-2xs text-text-2">Double-click an item, drag it onto a slot, or choose it with the arrow keys and press Enter. Space marks it to compare.</p>
          </>
        )}
      </div>
      {comparing && found && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Compare items" />}><CompareItems table={found.table} list={ITEMS} keys={comparing} onClose={() => setComparing(null)} openLabel="Open in the item table" onOpen={(row, key) => (setComparing(null), leave(() => found.open(row, key)))} /></Suspense>
      )}
    </>
  );
}
