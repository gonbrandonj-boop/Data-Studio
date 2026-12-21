// "Put it into…" of Quick edit's "Where it is used" (QuickUsed.tsx): finds, by a part of its name, the merchant, the
// quest or the cash shop product the item goes into, and asks what the place needs besides (a count; for a quest,
// which of its rewards). It writes nothing: the row found is handed back, and is read again before any write.
import { useEffect, useState } from "react";
import { api, errorMessage, type RowView } from "../lib/api";
import { openQuickTable, openTableOf } from "../lib/openRecord";
import { isMerchant } from "../features/record/goods";
import { quote } from "../features/table/filters";
import { countOf, MOST_COUNT } from "./usedRules";
import { Button, cx } from "./ui/primitives";

export type AddKind = "merchant" | "quest" | "cash";
/** A row found: its table, the row as it was listed, an NPC's key, and its name in words. */
export interface Found { tableId: number; table: string; row: RowView; key: string; name: string }

export const cell = (row: RowView, columns: { key: string }[], key: string): string => row.cells[columns.findIndex((c) => c.key === key)]?.text ?? "";

const BOX = "h-7 min-w-0 rounded-sm border border-line-strong bg-bg-0 px-2 text-text-0 focus:border-gold/70 focus:outline-none";
/** The rows a search lists. */
const LISTED = 30;
/** The rewards a quest has in the clients known (record/quest.ts `NOMINAL`); the quest's own count is checked on the write. */
const REWARDS = [1, 2, 3, 4, 5, 6];

const KINDS: Record<AddKind, { label: string; list: string; many: string; opening: string; open: (archiveId: number) => Promise<{ tableId: number; table: string }>; count: boolean; note: string }> = {
  merchant: {
    label: "Merchant", list: "npcs", many: "merchants", opening: "Opening the NPCs' table…", open: (id) => openTableOf(id, "npc"), count: false,
    note: "It goes into the merchant's first empty slot, or into a new slot after the last. No other slot is written.",
  },
  quest: {
    label: "Quest", list: "quests", many: "quests", opening: "Opening the quests' table…", open: (id) => openTableOf(id, "quest"), count: true,
    note: "It goes into the first empty item of that reward, which gives three items at most. No other place of the quest is written.",
  },
  cash: {
    label: "Product", list: "products", many: "products", opening: "Opening the item mall's table…", open: (id) => openQuickTable(id, "Item mall"), count: true,
    note: "It goes into the product's first empty place. No other place is written, and the product's price stays as it is.",
  },
};

export default function AddTo({ archiveId, kind, busy, onAdd, onClose, onProblem }: {
  archiveId: number;
  kind: AddKind;
  busy: boolean;
  onAdd: (found: Found, count: number, reward: number) => void;
  onClose: () => void;
  onProblem: (why: string) => void;
}) {
  const of = KINDS[kind];
  const [text, setText] = useState("");
  const [count, setCount] = useState("1");
  const [reward, setReward] = useState(1);
  const [at, setAt] = useState<{ tableId: number; table: string } | null>(null);
  const [found, setFound] = useState<{ for: string; rows: { row: RowView; key: string }[]; more: boolean } | null>(null);
  useEffect(() => {
    let live = true;
    of.open(archiveId).then(
      (t) => live && setAt(t),
      (e: unknown) => live && (onProblem(errorMessage(e)), onClose()),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per client and kind (the parent keys this by kind)
  }, [archiveId]);
  useEffect(() => {
    const q = text.trim();
    if (!at || !q) return setFound(null);
    let live = true;
    const timer = setTimeout(() => {
      api.tableView(at.tableId, [of.list], 0, 400, `name~${quote(q)}`, []).then(
        (view) => {
          const rows = view.rows.map((row) => ({ row, key: cell(row, view.columns, "key") })).filter((m) => kind !== "merchant" || isMerchant(m.key));
          if (live) setFound({ for: q, rows: rows.slice(0, LISTED), more: rows.length > LISTED || view.matched > view.rows.length });
        },
        (e: unknown) => live && onProblem(errorMessage(e)),
      );
    }, 150);
    return () => ((live = false), clearTimeout(timer));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [at, text]);
  const shown = found?.for === text.trim() ? found : null;
  const many = of.count ? countOf(count) : 1;
  return (
    <div className="flex flex-col gap-1 rounded-sm border border-line-strong bg-bg-2 p-2" onKeyDown={(e) => (e.stopPropagation(), e.key === "Escape" && onClose())}>
      <div className="flex flex-wrap items-center gap-2">
        <label className="flex min-w-40 flex-1 items-center gap-2">
          <span className="shrink-0 text-text-1">{of.label}</span>
          <input autoFocus aria-label={`Find a ${of.label.toLowerCase()} by name`} placeholder={at ? "Type a part of its name" : of.opening} disabled={!at} value={text} spellCheck={false} onChange={(e) => setText(e.target.value)} className={cx(BOX, "flex-1")} />
        </label>
        {kind === "quest" && (
          <label className="flex items-center gap-1.5">
            <span className="shrink-0 text-text-1">Reward</span>
            <select aria-label="Which reward of the quest" value={reward} onChange={(e) => setReward(Number(e.target.value))} className={BOX}>
              {REWARDS.map((n) => <option key={n} value={n}>{n}</option>)}
            </select>
          </label>
        )}
        {of.count && (
          <label className="flex items-center gap-1.5">
            <span className="shrink-0 text-text-1">Count</span>
            <input aria-label="How many of the item" aria-invalid={many === null} inputMode="numeric" value={count} spellCheck={false} onChange={(e) => setCount(e.target.value)} className={cx(BOX, "w-14", many === null && "border-err")} />
          </label>
        )}
        <Button tone="ghost" className="h-6 text-xs" onClick={onClose}>Cancel</Button>
      </div>
      {many === null && <p role="alert" className="text-err">A count is a whole number from 1 to {MOST_COUNT}.</p>}
      {shown?.rows.map(({ row: r, key }) => (
        <button key={r.index} type="button" disabled={busy || many === null} className={cx("flex items-center gap-2 rounded-sm px-2 py-0.5 text-left hover:bg-bg-3", (busy || many === null) && "opacity-60")} onClick={() => at && many !== null && onAdd({ ...at, row: r, key, name: r.name || r.label }, many, reward)}>
          <span className="min-w-0 flex-1 truncate text-text-0">{r.name || "No name"}</span>
          <span className="font-mono text-2xs text-text-2">{r.label}</span>
        </button>
      ))}
      {shown && shown.rows.length === 0 && <p className="text-text-2">No {of.label.toLowerCase()} has that in its name.</p>}
      {shown?.more && <p className="text-text-2">More {of.many} match: type more of the name.</p>}
      <p className="text-text-2">{of.note}</p>
    </div>
  );
}
