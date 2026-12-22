// The item table a merchant's record editor lists the items to sell from (MerchantGoods.tsx), as goods.ts `itemSource`
// says. Open as a table document while the editor holds it, and given back after unless it holds unsaved work
// (heldDoc.ts). The close is called here, not in lib/api.ts: the startup chunk does not carry it.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type TableInfo } from "../../lib/api";
import { useApp } from "../../stores/app";
import { isFile } from "../../lib/quickEdit";
import { itemSource, sourceWords, type ItemsOf } from "./goods.ts";
import { heldDoc } from "./heldDoc.ts";

const SDATA_ITEMS = "item\\item.sdata";
/** The open item table and what its items are (`table`: the table itself; `open`: in a tab of its own, at a row), or why there is none; null while it is looked for. */
export type ItemTable = { table: ItemsOf; source: string; open: (row: number, key: number) => void } | { why: string } | null;

/** `on`: the editor shows a merchant's goods of the NPC table `info`. Once found, the table is kept until the editor goes.
 *  `beside`: `info` is a table of the Item folder itself (goods.ts `itemSource`). */
export function useItemTable(on: boolean, info: Pick<TableInfo, "file" | "archiveId">, beside = false): ItemTable {
  const [at, setAt] = useState<ItemTable>(null);
  const [docs] = useState(() =>
    heldDoc({
      open: (archiveId, entry, file) => (file === undefined ? api.tableOpen(archiveId, entry) : api.tableOpenFile(file)).then((i) => i.tableId),
      inUse: (id) => api.tableInfo(id).then((i) => i.state.dirty || !!useApp.getState().tables[id]),
      close: (id) => invoke("table_close", { tableId: id, ifSaved: true }),
    }),
  );
  const wanted = on || at !== null;
  const source = itemSource(info, beside);
  const key = JSON.stringify(source);
  useEffect(() => {
    if (!wanted) return;
    if ("why" in source) return setAt({ why: source.why });
    let live = true;
    const ask = async () => {
      if ("file" in source) return { archiveId: 0, entry: 0, file: source.file };
      const page = await api.archiveEntries(source.archive, { text: "Item.SData", offset: 0, limit: 200 });
      const all = page.rows.filter((r) => isFile(r.name, SDATA_ITEMS));
      // The client's own is Item\Item.SData at the top; another copy deeper in is not taken by chance.
      const found = all.find((r) => r.name.replaceAll("/", "\\").toLowerCase() === SDATA_ITEMS) ?? (all.length === 1 ? all[0] : undefined);
      if (!found) throw new Error(all.length ? `No items are listed: this client has ${all.length} Item.SData files and none at Item\\Item.SData. Type the numbers.` : "No items are listed: this client has no Item\\Item.SData. Type the numbers.");
      return { archiveId: source.archive, entry: found.index };
    };
    // A data folder's own items or none: another item table would name other items.
    const failed = (e: unknown) => ("file" in source ? `No items are listed: ${source.file} could not be opened (${errorMessage(e)}), and no other item table is used. Type the numbers.` : errorMessage(e));
    docs.get(ask, () => live).then(async (got) => {
      if (!got) return;
      const table = await api.tableInfo(got.tableId);
      if (live) setAt({
        table, source: sourceWords(source),
        open: (row, key) => {
          docs.keep(); // its tab shows it from now on
          void useApp.getState().openTable(got.archiveId, got.entry, { path: ["items"], key, row }, got.file);
        },
      });
    }).catch((e: unknown) => live && setAt({ why: failed(e) }));
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `key` says what `source` does, which is made again each render
  }, [wanted, docs, key]);
  useEffect(() => () => docs.giveBack(), [docs]);
  return at;
}
