// The pages of a client as tabs over its page (Direction D v31's client page: "Files & folders", "Maps", "Items",
// "Monsters", "Models"). The first five are the pages the Clients list names under the client. Items, Monsters and
// Models are the client's records as a list with a preview (ClientRecords.tsx), read from the client's own table,
// which the page opens behind the client's tab.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Box, Folder, FolderTree, Map as MapIcon, Sparkles, Table2, type LucideIcon } from "lucide-react";
import type { ClientTables } from "../../lib/legacy/quick";
import { formatCount } from "../../lib/format";
import { cx } from "../../components/ui/primitives";
import { RailMark } from "../../components/frame/RailMark";
import { RECORD_PAGES, type RecordsPage } from "./recordsPageRules";
import { PAGE_TABS, type Beside } from "./shownRoots";

const ICON: Record<string, LucideIcon> = { files: FolderTree, folder: Folder, tables: Table2, maps: MapIcon, effects: Sparkles };
const TAB = "relative flex h-9 shrink-0 items-center gap-1.5 px-3 @max-[860px]:px-2 text-sm whitespace-nowrap outline-none focus-visible:bg-bg-3";

/** Left and Right move between the tabs, Home and End go to the first and the last; the tab with the focus is chosen
 *  with Enter or Space, as a button is. */
function tabKeys(e: KeyboardEvent<HTMLElement>) {
  if (!["ArrowRight", "ArrowLeft", "Home", "End"].includes(e.key) || !(e.target instanceof HTMLButtonElement)) return;
  const all = [...e.currentTarget.querySelectorAll<HTMLButtonElement>("button")];
  const at = all.indexOf(e.target);
  e.preventDefault();
  (e.key === "Home" ? all[0] : e.key === "End" ? all.at(-1) : all[(at + (e.key === "ArrowRight" ? 1 : all.length - 1)) % all.length])?.focus();
}

/** `shown`: the page on screen (null: the archive's own files). `show`: asks the page for another, as its menus do. */
export function ClientPageTabs({ archiveId, shown, show }: { archiveId: number; shown: Beside; show: (to: Beside) => void }) {
  // How many tables the client has, read once for the tab's count; unread, the tab has no count.
  const [tables, setTables] = useState<number | null>(null);
  useEffect(() => {
    let live = true;
    setTables(null);
    invoke<ClientTables>("legacy_client_tables", { id: archiveId }).then(
      (l) => live && setTables(l.tables.length),
      () => undefined,
    );
    return () => void (live = false);
  }, [archiveId]);
  // Where the tabs are wider than the page, the one shown is in sight.
  const bar = useRef<HTMLDivElement>(null);
  useEffect(() => void bar.current?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" }), [shown]);
  return (
    <div ref={bar} className="flex h-9 shrink-0 items-stretch overflow-x-auto border-b border-line bg-bg-0 pl-1.5 [scrollbar-width:none]" onKeyDown={tabKeys}>
      <div role="tablist" aria-label="Pages of this client" className="flex items-stretch">
        {PAGE_TABS.map(({ to, label, title }) => {
          const on = shown === to;
          const Icon = ICON[to ?? "files"]!;
          return (
            <button key={label} type="button" role="tab" aria-selected={on} tabIndex={on ? 0 : -1} title={`${label}: ${title}`} onClick={() => show(to)}
              className={cx(TAB, on ? "font-semibold text-text-0 after:absolute after:inset-x-0 after:bottom-0 after:h-0.5 after:bg-gold" : "text-text-1 hover:bg-bg-2 hover:text-text-0")}>
              <Icon size={15} strokeWidth={1.75} aria-hidden className={on ? "text-gold" : "text-text-2"} />
              {/* In a narrow page only the tab shown keeps its words; the others keep their picture and say their name under the pointer. */}
              <span className={cx(!on && "@max-[640px]:sr-only")}>{label}</span>
              {to === "tables" && tables !== null && <span className={cx("font-mono text-2xs font-normal text-text-2 tabular", !on && "@max-[640px]:hidden")}>{formatCount(tables)}</span>}
            </button>
          );
        })}
        <span aria-hidden className="mx-1.5 my-2 w-px shrink-0 bg-line" />
        {(Object.keys(RECORD_PAGES) as RecordsPage[]).map((id) => {
          const on = shown === id;
          return (
            <button key={id} type="button" role="tab" data-page-records={id} aria-selected={on} tabIndex={on ? 0 : -1} title={`${RECORD_PAGES[id].label}: ${RECORD_PAGES[id].title}`} onClick={() => show(id)}
              className={cx(TAB, on ? "font-semibold text-text-0 after:absolute after:inset-x-0 after:bottom-0 after:h-0.5 after:bg-gold" : "text-text-1 hover:bg-bg-2 hover:text-text-0")}>
              <span className={cx("flex h-4 w-4 shrink-0 items-center justify-center [&>svg]:h-4 [&>svg]:w-4", on ? "text-gold" : "text-text-2")}>{id === "models" ? <Box strokeWidth={1.75} aria-hidden /> : <RailMark page={id === "items" ? "item" : "monster"} />}</span>
              <span className={cx(!on && "@max-[640px]:sr-only")}>{RECORD_PAGES[id].label}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
