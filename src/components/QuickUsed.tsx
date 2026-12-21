// Quick edit's "Where it is used", for an item: the places of the client's own tables that name it (a merchant's
// goods, a quest, a cash shop product, a set), read when asked for (checks/used.rs). From a place: go to its record,
// or take the item out of a merchant's goods, a quest's rewards or a product; and the item can be put into one of
// those (QuickUsedAdd.tsx finds which). Each change is one undo step of the table it is in, where it waits for that
// table's Review changes. The rules are usedRules.ts.
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type RowView } from "../lib/api";
import type { Named } from "../lib/openRecord";
import { openTableBehind, useApp } from "../stores/app";
import { MOST_SLOTS, newSlot } from "../features/record/goods";
import { track } from "../features/table/pending";
import { seenAt } from "../features/table/seen";
import AddTo, { cell, type AddKind, type Found } from "./QuickUsedAdd";
import { cashId, freePlace, recordOf, samePlace, tableName, takeOut, usedLine, useWords, whyKept, type Fixed, type Used, type UsedPlace } from "./usedRules";
import { Button } from "./ui/primitives";

const read = (archiveId: number, key: number) => invoke<Used>("legacy_item_used", { id: archiveId, key });
/** The words under each "Put it into…" button's kind. */
const PUT: [AddKind, string][] = [["merchant", "a merchant's goods"], ["quest", "a quest's rewards"], ["cash", "a cash shop product"]];

export default function QuickUsed({ archiveId, itemKey, name, onGo, onReview, run }: {
  archiveId: number;
  /** `type << 8 | id`. */
  itemKey: number;
  name: string;
  /** Shows another record of the client in Quick edit. */
  onGo: (named: Named, name: string, kind: string) => void;
  /** Opens Review changes of a table. */
  onReview: (tableId: number) => void;
  run: (what: () => Promise<unknown>) => void;
}) {
  const [open, setOpen] = useState(false);
  const [used, setUsed] = useState<Used | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<{ text: string; tableId: number; table: string } | null>(null);
  const [adding, setAdding] = useState<AddKind | null>(null);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => void (live.current = false);
  }, []);
  // The read asked for last: an answer for another item, or an older one, is dropped.
  const asked = useRef(0);

  /** Reads the places again. A refusal said before stays: it is cleared by the next thing done. */
  const load = () => {
    const mine = ++asked.current;
    const now = () => live.current && mine === asked.current;
    return read(archiveId, itemKey).then(
      (u) => now() && setUsed(u),
      (e: unknown) => now() && setProblem(errorMessage(e)),
    );
  };
  useEffect(() => {
    asked.current += 1;
    setUsed(null);
    setDone(null);
    setProblem(null);
    setAdding(null);
    if (open) void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- read when opened, and for the item shown
  }, [open, archiveId, itemKey]);

  /** One change of one table, said when done; a refusal changes nothing and is said. */
  const change = async (what: () => Promise<{ text: string; tableId: number; table: string }>) => {
    if (busy) return;
    setBusy(true);
    setProblem(null);
    setDone(null);
    try {
      const said = await what();
      if (!live.current) return;
      setDone(said);
      useApp.getState().toast("ok", said.text);
    } catch (e) {
      if (live.current) setProblem(errorMessage(e));
    } finally {
      if (live.current) setBusy(false);
      void load();
    }
  };

  const remove = (p: UsedPlace) =>
    change(async () => {
      const table = used?.tables[p.table];
      const out = takeOut(p);
      if (!table || !out) throw new Error("The item is not taken out of this place from here.");
      const { info } = await openTableBehind(archiveId, table.entry);
      if (!info.editable) throw new Error(`${tableName(table.title)} is read only${info.readOnlyReason ? `: ${info.readOnlyReason}` : ""}. Nothing was changed.`);
      const view = await api.tableView(info.tableId, [out.list], out.row, 1, "", []);
      const row = view.rows[0];
      // The table as it is now must still name the item at that place: the list here can be older than the table.
      const now = await read(archiveId, itemKey);
      const still = now.places.some((q) => samePlace(p, table, q, now.tables[q.table]!));
      // Nor may the table have changed while that was looked up: the slot is written as it was just read.
      const after = await api.tableView(info.tableId, [out.list], out.row, 1, "", []);
      if (!row || row.index !== out.row || !still || after.tableRevision !== view.tableRevision) throw new Error("The table changed since this place was read here: nothing was changed. The places were read again.");
      const state = await track(info.tableId, api.tableSetFields(info.tableId, [out.list, row.step], out.edits, seenAt(view)));
      useApp.getState().setTableState(info.tableId, state);
      return { text: `${name} was taken out of ${out.where}. One undo step of ${tableName(table.title)}, not saved yet.`, tableId: info.tableId, table: tableName(table.title) };
    });

  /** The row found by a search that can be older than the table, read again: it must still be that row. */
  const again = async (f: Found, list: string) => {
    const check = await api.tableView(f.tableId, [list], f.row.index, 1, "", []);
    const same = check.rows[0];
    if (!same || same.index !== f.row.index || same.label !== f.row.label || (same.name ?? "") !== (f.row.name ?? "") || (list === "npcs" && cell(same, check.columns, "key") !== f.key)) throw new Error(`${f.table} changed since ${f.name} was found: nothing was changed. Find it once more.`);
    return { check, same };
  };
  /** The places of a list of fixed length at `path`, read while the table stood as `revision`. */
  const fixed = async (f: Found, path: (string | number)[], revision: number, holds: (r: RowView, key: (k: string) => number) => Omit<Fixed, "step">) => {
    const view = await api.tableView(f.tableId, path, 0, 64, "", []);
    if (view.tableRevision !== revision) throw new Error(`${f.table} changed while ${f.name} was read: nothing was changed. Do it once more.`);
    return { view, free: freePlace(view.rows.map((r) => ({ step: r.step, ...holds(r, (k) => Number(cell(r, view.columns, k))) }))) };
  };

  const addGoods = (f: Found) =>
    change(async () => {
      const { tableId, table, name: npcName } = f;
      const { check, same } = await again(f, "npcs");
      const path = ["npcs", same.step, "shop_items"];
      const goods = await api.tableView(tableId, path, 0, MOST_SLOTS + 1, "", []);
      if (goods.tableRevision !== check.tableRevision) throw new Error(`The NPCs' table changed while ${npcName}'s goods were read: nothing was changed. Do it once more.`);
      const [type, id] = [itemKey >> 8, itemKey & 255];
      const held = (r: RowView) => [Number(cell(r, goods.columns, "type")), Number(cell(r, goods.columns, "type_id"))] as const;
      const has = goods.rows.findIndex((r) => held(r)[0] === type && held(r)[1] === id);
      if (has >= 0) throw new Error(`${npcName} sells ${name} already (slot ${has + 1}). Nothing was changed.`);
      const empty = goods.rows.find((r) => held(r)[0] === 0 && held(r)[1] === 0);
      const seen = seenAt(goods);
      if (empty) {
        const edits = [{ path: ["shop_items", empty.step, "type"], text: String(type) }, { path: ["shop_items", empty.step, "type_id"], text: String(id) }];
        useApp.getState().setTableState(tableId, await track(tableId, api.tableSetFields(tableId, ["npcs", same.step], edits, seen)));
        return { text: `${name} was put into ${npcName}'s goods, in the empty slot ${empty.index + 1}. One undo step of ${table}, not saved yet.`, tableId, table };
      }
      if (goods.count >= MOST_SLOTS) throw new Error(`${npcName} has ${goods.count} goods already: the game keeps ${MOST_SLOTS} for a merchant. Nothing was changed.`);
      const made = await track(tableId, api.tableInsertRow(tableId, path, null, null, newSlot({ type, id }), undefined, undefined, seen));
      useApp.getState().setTableState(tableId, made.state);
      setAdding(null);
      return { text: `${name} was put into ${npcName}'s goods, in a new slot ${goods.count + 1}. One undo step of ${table}, not saved yet.`, tableId, table };
    });

  const addProduct = (f: Found, count: number) =>
    change(async () => {
      const { check, same } = await again(f, "products");
      const id = cashId(itemKey);
      const { view, free } = await fixed(f, ["products", same.step, "items"], check.tableRevision, (_, n) => ({ empty: n("item_id") === 0, same: n("item_id") === id }));
      if ("has" in free) throw new Error(`${f.name} holds ${name} already (place ${free.has + 1}). Nothing was changed.`);
      if ("full" in free) throw new Error(`${f.name} holds ${free.full} items already, all it has room for. Nothing was changed.`);
      const edits = [{ path: ["items", free.step, "item_id"], text: String(id) }, { path: ["items", free.step, "count"], text: String(count) }];
      useApp.getState().setTableState(f.tableId, await track(f.tableId, api.tableSetFields(f.tableId, ["products", same.step], edits, seenAt(view))));
      return { text: `${count} × ${name} was put into ${f.name}, in place ${free.at + 1}. One undo step of ${f.table}, not saved yet.`, tableId: f.tableId, table: f.table };
    });

  const addReward = (f: Found, count: number, reward: number) =>
    change(async () => {
      const { check, same } = await again(f, "quests");
      const results = await api.tableView(f.tableId, ["quests", same.step, "results"], 0, 64, "", []);
      const result = results.rows[reward - 1];
      if (!result) throw new Error(`${f.name} has ${results.count} ${results.count === 1 ? "reward" : "rewards"}: there is no reward ${reward}. Nothing was changed.`);
      const [type, id] = [itemKey >> 8, itemKey & 255];
      const { view, free } = await fixed(f, ["quests", same.step, "results", result.step, "reward_items"], check.tableRevision, (_, n) => ({ empty: n("type") === 0 && n("type_id") === 0, same: n("type") === type && n("type_id") === id }));
      if ("has" in free) throw new Error(`Reward ${reward} of ${f.name} gives ${name} already (item ${free.has + 1}). Nothing was changed.`);
      if ("full" in free) throw new Error(`Reward ${reward} of ${f.name} gives ${free.full} items already, all a reward holds. Nothing was changed.`);
      const at = ["results", result.step, "reward_items", free.step];
      const edits = [{ path: [...at, "type"], text: String(type) }, { path: [...at, "type_id"], text: String(id) }, { path: [...at, "count"], text: String(count) }];
      useApp.getState().setTableState(f.tableId, await track(f.tableId, api.tableSetFields(f.tableId, ["quests", same.step], edits, seenAt(view))));
      return { text: `${count} × ${name} was put into reward ${reward} of ${f.name}, as its item ${free.at + 1}. One undo step of ${f.table}, not saved yet.`, tableId: f.tableId, table: f.table };
    });

  const put = (f: Found, count: number, reward: number) => (adding === "merchant" ? addGoods(f) : adding === "cash" ? addProduct(f, count) : addReward(f, count, reward));

  const several = (used?.tables.length ?? 0) > 1;
  return (
    <div className="mt-1 border-t border-line pt-1">
      <button type="button" aria-expanded={open} className="flex w-full items-center gap-1.5 px-2.5 py-1 text-left text-xs text-text-1 hover:text-text-0" onClick={() => setOpen(!open)}>
        <span className="font-medium">Where it is used</span>
        <span className="min-w-0 flex-1 truncate text-text-2">{open ? (used ? usedLine(used) : problem ? "" : "Reading the client's tables…") : "merchants, quests, the cash shop"}</span>
        <span aria-hidden className="text-text-3">{open ? "▾" : "▸"}</span>
      </button>
      {open && (
        <div className="flex flex-col gap-1 px-2.5 pb-1 text-xs">
          {used?.places.map((p) => {
            const table = used.tables[p.table]!;
            const words = useWords(p);
            const record = recordOf(p);
            return (
              <div key={`${p.table} ${p.path.join("/")}`} className="flex items-center gap-1.5">
                <span className="min-w-0 flex-1 truncate" title={`${table.title}: ${p.path.join(" / ")}`}>
                  <span className="text-text-0">{p.name || (p.key ? `Row ${p.key}` : "A row with no name")}</span> <span className="text-text-2">{words.what}{several ? ` · ${tableName(table.title)}` : ""}</span>
                </span>
                {takeOut(p) && <Button className="h-6 text-xs" disabled={busy} title={`Empties this place and no other: one undo step of ${tableName(table.title)}`} onClick={() => void remove(p)}>Take out</Button>}
                {record ? (
                  <Button tone="ghost" className="h-6 text-xs" title={whyKept(p) ?? undefined} onClick={() => onGo(record, p.name ?? "", record.target === "npc" ? "NPC" : "Quest")}>Show</Button>
                ) : (
                  <Button tone="ghost" className="h-6 text-xs" onClick={() => run(async () => useApp.getState().openTable(archiveId, table.entry))}>Open its table</Button>
                )}
              </div>
            );
          })}
          {used && used.unread.length > 0 && <p className="break-words text-warn">Not read, so what they name is not known: {used.unread.map((u) => `${tableName(u.title)} (${u.why})`).join("; ")}</p>}
          {problem && <p role="alert" className="break-words text-err">{problem}</p>}
          {done && (
            <p className="flex items-center gap-1.5 text-ok" aria-live="polite">
              <span className="min-w-0 flex-1">{done.text}</span>
              <Button className="h-6 shrink-0 text-xs" onClick={() => onReview(done.tableId)}>Review {done.table}</Button>
            </p>
          )}
          {adding ? (
            <AddTo key={adding} archiveId={archiveId} kind={adding} busy={busy} onAdd={(f, count, reward) => void put(f, count, reward)} onClose={() => setAdding(null)} onProblem={setProblem} />
          ) : (
            used && (
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="text-text-2">Put it into</span>
                {PUT.map(([kind, words]) => (
                  <Button key={kind} className="h-6 text-xs" disabled={busy} onClick={() => setAdding(kind)}>{words}…</Button>
                ))}
              </div>
            )
          )}
        </div>
      )}
    </div>
  );
}
