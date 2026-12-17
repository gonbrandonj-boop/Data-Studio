// One of the user's own categories in its window (OwnCategories.tsx): name, color, icon, and what is in it.
import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { api, errorMessage, type IconCell, type TableInfo } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, Field, IconButton, TextInput } from "../../components/ui/primitives";
import { typeWords } from "../record/item.ts";
import { ItemList, type ListedItem } from "../record/ItemList";
import { useAnnounce } from "./Announcer";
import { rowKey } from "./common";
import { IconSprite } from "./IconSprite";
import { keep, useSaved } from "./OwnParts";
import type { Category, OwnNames } from "./ownShown.ts";
import { insideWords, TYPES } from "./ownWords.ts";

const ROWS = 500;
const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none";
type Found = { name: string; icon?: IconCell | null };

/** The items of the table with these keys, read again when they or the tables change; null while they are read first. */
function useItems(info: TableInfo, keys: number[]): ReadonlyMap<number, Found> | null {
  const [found, setFound] = useState<ReadonlyMap<number, Found> | null>(null);
  const revision = useApp((s) => s.tablesRevision);
  const list = JSON.stringify(info.mainPath), wanted = keys.join("|");
  useEffect(() => {
    let live = true;
    const read = async () => {
      const out = new Map<number, Found>();
      for (let from = 0, all = wanted ? 1 : 0; from < all; from += ROWS) {
        const view = await api.tableView(info.tableId, JSON.parse(list), from, ROWS, `key@${wanted}`, []);
        all = view.matched;
        for (const r of view.rows) out.set(rowKey(view, r), { name: r.name ?? r.label, icon: r.icon });
      }
      if (live) setFound(out);
    };
    read().catch((e: unknown) => live && useApp.getState().toast("error", errorMessage(e)));
    return () => void (live = false);
  }, [info.tableId, list, wanted, revision]);
  return found;
}

export function CategoryFields({ info, own, of, onGone }: { info: TableInfo; own: OwnNames; of: Category; onGone: () => void }) {
  const { archiveId } = info;
  const announce = useAnnounce();
  const save = (c: { name?: string; color?: string; icon?: [IconCell | null] }) => keep(archiveId, { act: "category", id: of.id, ...c });
  const change = async (c: { addTypes?: number[]; removeTypes?: number[]; addItems?: number[]; removeItems?: number[] }, said: string) => {
    if (await keep(archiveId, { act: "members", id: of.id, ...c })) announce(said);
  };
  const name = useSaved(of.name, (text) => save({ name: text }));
  const color = useSaved(of.color, (text) => save({ color: text }));
  const items = useItems(info, of.items);
  /** What the item list is open for. */
  const [picking, setPicking] = useState<"items" | "icon" | null>(null);
  const [picked, setPicked] = useState<ListedItem | undefined>();
  const take = (item: ListedItem) => {
    if (picking === "icon") return void (item.icon && save({ icon: [item.icon] }).then((ok) => ok && setPicking(null)));
    if (of.items.includes(item.key)) announce(`${item.name} is already in it`);
    else void change({ addItems: [item.key] }, `${item.name} added`);
  };
  const toggle = (what: "items" | "icon") => setPicking((p) => (p === what ? null : what));
  const remove = () =>
    useApp.getState().askConfirm({
      title: "Delete category",
      text: `Delete the category ${of.name} (${insideWords(of)})? The items stay as they are.`,
      yes: "Delete",
      onYes: () => void keep(archiveId, { act: "remove", id: of.id }).then((ok) => ok && onGone()),
    });
  return (
    <section aria-label={of.name} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-end gap-3">
        <div className="min-w-40 flex-1"><Field label="Name"><TextInput {...name} maxLength={60} /></Field></div>
        <Field label="Color"><input type="color" {...color} value={color.value || "#888888"} className="block h-7 w-12 rounded-sm border border-line bg-bg-0" /></Field>
        {of.color && <Button tone="ghost" onClick={() => void save({ color: "" })}>No color</Button>}
        <Button tone="ghost" onClick={remove}>Delete category…</Button>
      </div>
      <div className="flex flex-wrap items-center gap-3">
        {of.icon && <IconSprite cell={of.icon} size={28} label="Its icon" quiet />}
        <Button aria-pressed={picking === "icon"} onClick={() => toggle("icon")}>{picking === "icon" ? "Close the items" : "Icon of an item…"}</Button>
        {of.icon && <Button tone="ghost" onClick={() => void save({ icon: [null] })}>No icon</Button>}
      </div>
      <h3 className="text-sm font-medium text-text-0">Whole types</h3>
      <div className="flex flex-wrap items-center gap-1.5">
        {of.types.map((t) => (
          <span key={t} className="flex items-center gap-1 rounded-xs border border-line-strong/70 bg-bg-2 pl-2 text-xs text-text-0">
            {t} · {typeWords(t, own)}
            <IconButton icon={X} label={`Take type ${t} out`} onClick={() => void change({ removeTypes: [t] }, `Type ${t} taken out`)} />
          </span>
        ))}
        <select aria-label="Add a whole type" className={SELECT} value="" onChange={(e) => void change({ addTypes: [Number(e.target.value)] }, `Type ${e.target.value} added`)}>
          <option value="">Add a type…</option>
          {TYPES.filter((t) => !of.types.includes(t)).map((t) => <option key={t} value={t}>{t} · {typeWords(t, own)}</option>)}
        </select>
      </div>
      <div className="flex items-center gap-3">
        <h3 className="text-sm font-medium text-text-0">Single items ({of.items.length})</h3>
        <Button aria-pressed={picking === "items"} onClick={() => toggle("items")}>{picking === "items" ? "Close the items" : "Add items…"}</Button>
      </div>
      {of.items.length > 0 && (
        <ul className="grid max-h-44 grid-cols-2 gap-x-3 overflow-auto rounded-sm border border-line bg-bg-1 p-1 text-xs">
          {of.items.map((k) => {
            const item = items?.get(k), number = `${k >> 8}:${k & 255}`;
            const said = item?.name ?? (items ? "Not in this table" : "…");
            return (
              <li key={k} className="flex min-w-0 items-center gap-1.5 rounded-sm px-1 hover:bg-bg-3">
                {item?.icon && <IconSprite cell={item.icon} size={20} label="" quiet />}
                <span className="min-w-0 flex-1 truncate text-text-0" title={said}>{said}</span>
                <span className="shrink-0 font-mono text-text-2">{number}</span>
                <IconButton icon={X} label={`Take ${said} (${number}) out`} onClick={() => void change({ removeItems: [k] }, `${said} taken out`)} />
              </li>
            );
          })}
        </ul>
      )}
      {picking && (
        <div className="flex flex-col gap-2 rounded-sm border border-line bg-bg-1 p-3">
          <ItemList key={info.tableId} id="categories" label={picking === "icon" ? "Items to take the icon of" : "Items to add"} table={info} onPick={setPicked} onAdd={take} height="h-[min(260px,30vh)]" />
          <div className="flex items-center gap-3">
            <Button disabled={!picked || (picking === "icon" && !picked.icon)} onClick={() => picked && take(picked)}>{picking === "icon" ? "Use its icon" : "Add it"}</Button>
            <p className="text-2xs text-text-2">Or double-click an item, or press Enter on it.</p>
          </div>
        </div>
      )}
    </section>
  );
}
