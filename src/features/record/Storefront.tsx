// An item mall product in its record editor: the product as a card (its icon, name, price, tab, text and the items it
// gives, with their icons and counts), its form, what is wrong with its code and goods id beside the other products of
// the table (cashProduct.ts), and its items slot by slot from the items of the same client (MerchantGoods.tsx
// `ItemSlots`). Nothing here writes but through the editor's draft; the other products are only read.

import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage, type GridView, type Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, cx } from "../../components/ui/primitives";
import { quote } from "../table/filters.ts";
import { IconSprite } from "../table/IconSprite";
import { bundleNote, bundleTotal, codeNotes, freeGoodsId, goodsIdNotes, nameNote, type Other } from "./cashProduct.ts";
import { keyOf, type Group } from "./form.ts";
import { Groups, lockReason, type Form } from "./FormFields";
import { MALL_TABS } from "./forms.ts";
import { hasItem, ITEM_ID_AND_COUNT, keyOf as itemKey, slotsOf } from "./goods.ts";
import { ItemSlots, type Known, type SlotWords } from "./MerchantGoods";
import type { ItemTable } from "./useItemTable";

const ITEMS: Step[] = ["items"];
const WORDS: SlotWords = {
  group: "Items in it", held: "What the product gives", slot: "Place", item: "with an item",
  none: "This product has no places for items.",
  noneYet: "No items yet: add one from the list.",
  full: ": a product has 24 places",
};
const NO_ITEMS: Known = new Map();
const PAGE = 500;
/** Products read for a free goods id: a table past this is not searched, and says so. */
const MOST_READ = 20000;
const WAIT_MS = 250;

/** The other products of `list` that answer `filter`, by the columns asked for. */
async function others(tableId: number, list: Step[], filter: string, own: number, limit = PAGE): Promise<{ rows: Other[]; count: number; more: boolean }> {
  const view: GridView = await api.tableView(tableId, list, 0, limit, filter, []);
  // A filter the table did not understand finds other rows than were asked for: no answer is better than a wrong one.
  if (view.filterProblems?.length) throw new Error(`The table could not look for it: ${view.filterProblems[0]?.message ?? "the filter was not understood"}`);
  const code = view.columns.findIndex((c) => c.key === "code");
  return { rows: view.rows.filter((r) => r.index !== own).map((r) => ({ row: r.index, name: r.name ?? "", code: r.cells[code]?.text ?? "" })), count: view.count, more: view.matched > view.rows.length };
}

/** The products with this product's code (capitals aside) and those with its goods id, read again after every change
 *  of the table and a moment after the last key. */
function useOthers(form: Form, list: Step[], code: string, id: string) {
  const revision = useApp((s) => s.tablesRevision);
  // `of`: what was asked. An answer about another code or id is not shown for this one.
  const [found, setFound] = useState<{ of: string; code: Other[]; more: boolean; id: Other[]; count: number } | { of: string; why: string } | null>(null);
  const key = JSON.stringify([form.tableId, list, form.row, code, id, revision]);
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      const all = others(form.tableId, list, "", form.row, 1); // for the count of products alone
      // "=" takes a text whatever its capitals, and only the whole of it: the products with this very code, however many others hold it inside theirs.
      const byCode = code === "" ? Promise.resolve({ rows: [] as Other[], more: false }) : others(form.tableId, list, `code=${quote(code)}`, form.row);
      const byId = /^\d+$/.test(id) ? others(form.tableId, list, `unknown08=${id}`, form.row) : Promise.resolve({ rows: [] as Other[] });
      Promise.all([all, byCode, byId]).then(
        ([a, c, i]) => live && setFound({ of: key, count: a.count, code: c.rows.filter((o) => o.code.toLowerCase() === code.toLowerCase()), more: c.more, id: i.rows }),
        (e: unknown) => live && setFound({ of: key, why: errorMessage(e) }),
      );
    }, WAIT_MS);
    return () => (clearTimeout(timer), void (live = false));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `key` says what the rest is
  }, [key]);
  return found?.of === key ? found : null;
}

export default function Storefront({ form, groups, opened, items, leave, list, episode8 }: {
  form: Form; groups: Group[]; opened?: string; items: ItemTable; leave: (go: () => void) => void;
  /** The list of products this one is a row of. */
  list: Step[]; episode8: boolean;
}) {
  const [known, setKnown] = useState<Known>(NO_ITEMS);
  const onKnown = useCallback((k: Known) => setKnown(k), []);
  const isItems = (g: Group) => g.fields.length === 1 && g.fields[0]!.control === "list" && keyOf(g.fields[0]!.at[0] as Step[]) === keyOf(ITEMS);
  return (
    <>
      {form.query === "" && <Card form={form} known={known} />}
      {groups.map((g) =>
        isItems(g) ? (
          <ItemSlots key={g.name} form={form} f={g.fields[0]!} items={items} addSlot={null} leave={leave} shape={ITEM_ID_AND_COUNT} words={WORDS} note={bundleNote} onKnown={onKnown} />
        ) : (
          <div key={g.name}>
            <Groups form={form} groups={[g]} opened={opened} />
            {g.fields.some((f) => keyOf(f.at[0] as Step[]) === keyOf(["code"])) && form.query === "" && <Checks form={form} list={list} episode8={episode8} />}
          </div>
        ),
      )}
    </>
  );
}

/** The product as the mall lists it. The words are the file's own; how the game lays them out is not copied here. */
function Card({ form, known }: { form: Form; known: Known }) {
  const view = form.views.get(keyOf(ITEMS));
  const slots = slotsOf(ITEMS, (view?.rows ?? []).map((r) => r.step), form.get, () => false, ITEM_ID_AND_COUNT);
  const held = slots.filter(hasItem);
  const total = bundleTotal(slots);
  const name = form.get(["name"]) ?? "", text = form.get(["text90"]) ?? "", price = form.get(["price"]) ?? "", tab = form.get(["category"]) ?? "";
  const icon = form.iconOf(["icon"]);
  const tabName = MALL_TABS.find(([n]) => String(n) === tab)?.[1];
  return (
    <section data-group="Storefront" data-preview className="scroll-mt-2 border-b border-line py-4">
      <h3 className="mb-3 text-[15px] font-semibold text-text-0">In the mall</h3>
      <div data-card className="flex max-w-[720px] gap-4 rounded-md border border-line-strong bg-bg-1 p-4">
        <div className="flex h-14 w-14 shrink-0 items-center justify-center rounded-sm border border-line-strong bg-bg-0">
          {icon ? <IconSprite cell={icon} size={40} label="" /> : <span className="text-2xs text-text-3">no icon</span>}
        </div>
        <div className="flex min-w-0 flex-1 flex-col gap-1.5">
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            <span className="min-w-0 text-[17px] font-semibold break-words text-text-0">{name || "(no name)"}</span>
            <span className="font-mono text-sm text-gold-strong tabular">{price || "0"} points</span>
            <span className={cx("rounded-sm border px-1.5 py-0.5 text-2xs", tab === "99" ? "border-warn/50 text-warn" : "border-line text-text-2")}>{tabName ?? `Tab ${tab}`}</span>
          </div>
          {text && <p className="text-sm break-words whitespace-pre-wrap text-text-1">{text}</p>}
          {held.length > 0 ? (
            <ul aria-label="Items the product gives" className="mt-1 flex flex-wrap gap-2">
              {held.map((s) => {
                const info = known.get(itemKey(s));
                return (
                  <li key={String(s.step)} className="flex items-center gap-1.5 rounded-sm border border-line bg-bg-0 py-1 pr-2 pl-1 text-xs">
                    {info?.icon && <IconSprite cell={info.icon} size={24} label="" />}
                    <span className="max-w-48 truncate text-gold">{info?.name ?? `${s.type}, ${s.id}`}</span>
                    <span className="font-mono text-text-1 tabular">x{s.along?.[0] ?? "0"}</span>
                  </li>
                );
              })}
            </ul>
          ) : (
            view && <p className="text-xs text-warn">It gives no item.</p>
          )}
          {held.length > 0 && <p role="status" className="text-2xs text-text-2">{total.items} {total.items === 1 ? "item" : "different items"}, {total.pieces} in all. The file has no discount and no duration: how long an item lasts is the item's own.</p>}
        </div>
      </div>
    </section>
  );
}

/** Under the product's own values: its name's length, and its code and goods id beside the table's other products. */
function Checks({ form, list, episode8 }: { form: Form; list: Step[]; episode8: boolean }) {
  const code = form.get(["code"]) ?? "", id = form.get(["unknown08"]) ?? "";
  const found = useOthers(form, list, code, id);
  const [busy, setBusy] = useState(false);
  const [why, setWhy] = useState<string | null>(null);
  const name = nameNote(form.get(["name"]) ?? "");
  const locked = lockReason(form, ["unknown08"]);
  // The form as it is when the answer comes: an id typed meanwhile is not written over.
  const latest = useRef(form);
  latest.current = form;
  const free = async () => {
    setBusy(true);
    setWhy(null);
    const asked = id;
    try {
      const used: number[] = [];
      for (let offset = 0; ; offset += PAGE) {
        const view = await api.tableView(form.tableId, list, offset, PAGE, "", []);
        const at = view.columns.findIndex((c) => c.key === "unknown08");
        used.push(...view.rows.filter((r) => r.index !== form.row).map((r) => Number(r.cells[at]?.text ?? 0)));
        if (offset + PAGE >= view.count) break;
        if (offset + PAGE >= MOST_READ) return setWhy(`This table has more than ${MOST_READ} products: no free id was looked for. Type one.`);
      }
      const now = latest.current;
      if (now.row !== form.row || (now.get(["unknown08"]) ?? "") !== asked || now.typed.size > 0) return setWhy("Something was typed while the products were read: no goods id was put in. Press again.");
      now.fill([{ path: ["unknown08"], text: String(freeGoodsId(used)) }]);
    } catch (e) {
      setWhy(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const notes = !found || "why" in found ? [] : [...codeNotes(code, found.code, found.more), ...goodsIdNotes(Number(id), /^\d+$/.test(id) ? found.id : [], found.count, episode8)];
  return (
    <div data-checks className="flex flex-col gap-1.5 border-b border-line pb-4 text-xs">
      {name && <p className="text-warn">{name}</p>}
      {found && "why" in found ? (
        <p className="text-warn">The other products could not be read ({found.why}): the code and the goods id are not checked.</p>
      ) : !found ? (
        <p className="text-text-2">Looking at the other products…</p>
      ) : notes.length === 0 ? (
        <p role="status" className="text-text-2">No other of the {found.count} products has this code{/^\d+$/.test(id) && (episode8 || id !== "0") ? " or this goods id" : ""}.</p>
      ) : (
        <ul role="status" className="flex flex-col gap-1 text-warn">{notes.map((n) => <li key={n}>{n}</li>)}</ul>
      )}
      {!locked && (
        <div className="flex flex-wrap items-center gap-2">
          <Button className="h-7 text-xs" disabled={busy} onClick={() => void form.wait(free())} title="The lowest id from 1 that no other product of this table has">Give it a free goods id</Button>
          <span className="text-text-2">Looked for when pressed, and checked again here after every change of the table.</span>
        </div>
      )}
      {why && <p role="alert" className="text-warn">{why}</p>}
    </div>
  );
}
