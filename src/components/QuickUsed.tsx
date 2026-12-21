// Quick edit's "Where it is used", for an item: the places of the client's own tables that name it (a merchant's
// goods, a quest, a cash shop product, a set), read when asked for (checks/used.rs). From a place: go to its record,
// or take the item out of a merchant's goods; and the item can be put into a merchant's goods. Each change is one
// undo step of the NPCs' table, where it waits for that table's Review changes. The rules are usedRules.ts.
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type RowView } from "../lib/api";
import { openTableOf, type Named } from "../lib/openRecord";
import { openTableBehind, useApp } from "../stores/app";
import { isMerchant, MOST_SLOTS, newSlot } from "../features/record/goods";
import { quote } from "../features/table/filters";
import { track } from "../features/table/pending";
import { seenAt } from "../features/table/seen";
import { recordOf, samePlace, tableName, takeOut, usedLine, useWords, type Used, type UsedPlace } from "./usedRules";
import { Button, cx } from "./ui/primitives";

const BOX = "h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-0 px-2 text-text-0 focus:border-gold/70 focus:outline-none";
/** The merchants a search lists. */
const LISTED = 30;

const read = (archiveId: number, key: number) => invoke<Used>("legacy_item_used", { id: archiveId, key });
const cell = (row: RowView, columns: { key: string }[], key: string): string => row.cells[columns.findIndex((c) => c.key === key)]?.text ?? "";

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
  const [adding, setAdding] = useState(false);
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
    setAdding(false);
    if (open) void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- read when opened, and for the item shown
  }, [open, archiveId, itemKey]);

  /** One change of the NPCs' table, said when done; a refusal changes nothing and is said. */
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
      if (!table || !out) throw new Error("This place is not a merchant's slot.");
      const { info } = await openTableBehind(archiveId, table.entry);
      if (!info.editable) throw new Error(`${tableName(table.title)} is read only${info.readOnlyReason ? `: ${info.readOnlyReason}` : ""}. Nothing was changed.`);
      const view = await api.tableView(info.tableId, [out.list], out.row, 1, "", []);
      const row = view.rows[0];
      // The table as it is now must still name the item at that place: the list here can be older than the table.
      const now = await read(archiveId, itemKey);
      const still = now.places.some((q) => samePlace(p, table, q, now.tables[q.table]!));
      // Nor may the table have changed while that was looked up: the slot is written as it was just read.
      const after = await api.tableView(info.tableId, [out.list], out.row, 1, "", []);
      if (!row || row.index !== out.row || !still || after.tableRevision !== view.tableRevision) throw new Error("The merchant's goods changed since they were read here: nothing was changed. They were read again.");
      const state = await track(info.tableId, api.tableSetFields(info.tableId, [out.list, row.step], out.edits, seenAt(view)));
      useApp.getState().setTableState(info.tableId, state);
      const slot = (useWords(p).slot ?? 0) + 1;
      return { text: `${name} was taken out of ${p.name || "the merchant"}'s goods (slot ${slot}; the slot stays, empty). One undo step of ${tableName(table.title)}, not saved yet.`, tableId: info.tableId, table: tableName(table.title) };
    });

  const add = (tableId: number, table: string, npc: RowView, npcKey: string, npcName: string) =>
    change(async () => {
      // The merchant was listed by a search that can be older than the table: its row must still be that merchant.
      const check = await api.tableView(tableId, ["npcs"], npc.index, 1, "", []);
      const same = check.rows[0];
      if (!same || same.index !== npc.index || cell(same, check.columns, "key") !== npcKey) throw new Error(`The NPCs' table changed since ${npcName} was found: nothing was changed. Find it once more.`);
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
      setAdding(false);
      return { text: `${name} was put into ${npcName}'s goods, in a new slot ${goods.count + 1}. One undo step of ${table}, not saved yet.`, tableId, table };
    });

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
                {words.kind === "merchant" && <Button className="h-6 text-xs" disabled={busy} title="Empties this slot of the merchant's goods: one undo step of the NPCs' table" onClick={() => void remove(p)}>Take out</Button>}
                {record ? (
                  <Button tone="ghost" className="h-6 text-xs" onClick={() => onGo(record, p.name ?? "", record.target === "npc" ? "NPC" : "Quest")}>Show</Button>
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
          {adding ? <AddToMerchant archiveId={archiveId} busy={busy} onAdd={add} onClose={() => setAdding(false)} onProblem={setProblem} /> : used && <div><Button className="h-6 text-xs" disabled={busy} onClick={() => setAdding(true)}>Put it into a merchant's goods…</Button></div>}
        </div>
      )}
    </div>
  );
}

/** The merchants a name finds, to put the item into the goods of one. */
function AddToMerchant({ archiveId, busy, onAdd, onClose, onProblem }: {
  archiveId: number;
  busy: boolean;
  onAdd: (tableId: number, table: string, npc: RowView, key: string, name: string) => void;
  onClose: () => void;
  onProblem: (why: string) => void;
}) {
  const [text, setText] = useState("");
  const [at, setAt] = useState<{ tableId: number; table: string } | null>(null);
  const [found, setFound] = useState<{ for: string; rows: { row: RowView; key: string }[]; more: boolean } | null>(null);
  useEffect(() => {
    let live = true;
    openTableOf(archiveId, "npc").then(
      (t) => live && setAt(t),
      (e: unknown) => live && (onProblem(errorMessage(e)), onClose()),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per client
  }, [archiveId]);
  useEffect(() => {
    const q = text.trim();
    if (!at || !q) return setFound(null);
    let live = true;
    const timer = setTimeout(() => {
      api.tableView(at.tableId, ["npcs"], 0, 400, `name~${quote(q)}`, []).then(
        (view) => {
          const merchants = view.rows.map((row) => ({ row, key: cell(row, view.columns, "key") })).filter((m) => isMerchant(m.key));
          if (live) setFound({ for: q, rows: merchants.slice(0, LISTED), more: merchants.length > LISTED || view.matched > view.rows.length });
        },
        (e: unknown) => live && onProblem(errorMessage(e)),
      );
    }, 150);
    return () => ((live = false), clearTimeout(timer));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [at, text]);
  const shown = found?.for === text.trim() ? found : null;
  return (
    <div className="flex flex-col gap-1 rounded-sm border border-line-strong bg-bg-2 p-2" onKeyDown={(e) => (e.stopPropagation(), e.key === "Escape" && onClose())}>
      <label className="flex items-center gap-2">
        <span className="shrink-0 text-text-1">Merchant</span>
        <input autoFocus aria-label="Find a merchant by name" placeholder={at ? "Type a part of its name" : "Opening the NPCs' table…"} disabled={!at} value={text} spellCheck={false} onChange={(e) => setText(e.target.value)} className={BOX} />
        <Button tone="ghost" className="h-6 text-xs" onClick={onClose}>Cancel</Button>
      </label>
      {shown?.rows.map(({ row: r, key }) => (
        <button key={r.index} type="button" disabled={busy} className={cx("flex items-center gap-2 rounded-sm px-2 py-0.5 text-left hover:bg-bg-3", busy && "opacity-60")} onClick={() => at && onAdd(at.tableId, at.table, r, key, r.name || r.label)}>
          <span className="min-w-0 flex-1 truncate text-text-0">{r.name || "No name"}</span>
          <span className="font-mono text-2xs text-text-2">{r.label}</span>
        </button>
      ))}
      {shown && shown.rows.length === 0 && <p className="text-text-2">No merchant has that in its name.</p>}
      {shown?.more && <p className="text-text-2">More merchants match: type more of the name.</p>}
      <p className="text-text-2">It goes into the merchant's first empty slot, or into a new slot after the last. No other slot is written.</p>
    </div>
  );
}
