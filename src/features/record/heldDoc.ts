// The document of a table a record editor reads beside its own (a merchant's items): opened once for each copy, and given
// back when the editor goes, unless another editor holds it, it is in use (a tab shows it, or it holds what is not
// saved), or this editor opened its tab. The calls are given (lib/api.ts in the app). Pure.

/** A table: an entry of an archive; `file`: one on the disk instead. */
export type Where = { archiveId: number; entry: number; file?: string };
type Doc = Where & { tableId: number };
export interface Calls {
  open: (archiveId: number, entry: number, file?: string) => Promise<number>;
  /** A tab shows the document, or it holds what is not saved. */
  inUse: (tableId: number) => Promise<boolean>;
  /** Closes the document unless it holds unsaved work by then (`table_close` with `ifSaved`). */
  close: (tableId: number) => Promise<unknown>;
}

/** The editors that hold each document they opened, by its file or its archive and entry: the last one gives it back. */
const holders = new Map<string, number>();
const keyOf = (d: Where) => d.file ?? `${d.archiveId}:${d.entry}`;
/** How many editors hold the document of that file, or archive and entry. */
export const holding = (d: Where): number => holders.get(keyOf(d)) ?? 0;

/** One editor's document. */
export function heldDoc(calls: Calls) {
  let current: { key: string; open: Promise<Doc> } | null = null;
  let kept = false; // opened in its tab: never given back from here
  const release = (d: Doc) => {
    const k = keyOf(d);
    holders.set(k, holding(d) - 1);
    if (kept) return;
    void calls.inUse(d.tableId).then((used) => {
      if (holding(d) > 0 || used) return;
      holders.delete(k);
      return calls.close(d.tableId);
    }).catch(() => undefined);
  };
  const giveBack = (c: { open: Promise<Doc> } | null) => void c?.open.then(release, () => undefined);
  return {
    /** The document `ask` names, opened once for every lookup of the same copy; null when the editor went (or looked again)
     *  before `ask` answered: no holder is then taken, as nothing would give it back. */
    async get(ask: () => Promise<Where>, live: () => boolean): Promise<Doc | null> {
      const where = await ask();
      if (!live()) return null;
      const k = keyOf(where);
      if (current?.key !== k) {
        giveBack(current);
        holders.set(k, (holders.get(k) ?? 0) + 1);
        const open: Promise<Doc> = calls.open(where.archiveId, where.entry, where.file).then(
          (tableId) => ({ ...where, tableId }),
          (e: unknown) => {
            holders.set(k, (holders.get(k) ?? 1) - 1);
            if (current?.open === open) current = null; // the next lookup tries again
            throw e;
          },
        );
        current = { key: k, open };
      }
      return current.open;
    },
    /** The document is in a tab from now on. */
    keep: () => void (kept = true),
    /** The editor goes. */
    giveBack: () => {
      const c = current;
      current = null;
      giveBack(c);
    },
  };
}
