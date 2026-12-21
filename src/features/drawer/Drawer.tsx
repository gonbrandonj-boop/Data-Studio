// The right drawer: Properties, References, Changes and Problems of the tab in front (rules.ts has them). It
// stands where the file inspector stood, and a client's file details are its Properties.
import { useId, useRef } from "react";
import { cx } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { Inspector } from "../Inspector";
import { unsavedTabs } from "../saveAll/documents";
import { ChangesPanel } from "./ChangesPanel";
import { DRAWER_LABEL, DRAWER_TABS, tabByKey, type DrawerTab, type Subject } from "./rules";
import { ProblemsPanel } from "./ProblemsPanel";
import { PropertiesPanel } from "./PropertiesPanel";
import { ReferencesPanel } from "./ReferencesPanel";

/** What a client's page says where a table would list a row's references. */
function OfATable({ what }: { what: string }) {
  return <p className="p-4 text-xs text-text-2">{what} Open a table of this client and select a row.</p>;
}

export default function Drawer({ subject }: { subject: Subject }) {
  const tab = useApp((s) => s.drawer.tab);
  const setDrawer = useApp((s) => s.setDrawer);
  const tableId = useApp((s) => (subject === "table" ? (s.tabs.find((t) => t.key === s.activeTab)?.tableId ?? null) : null));
  const archiveId = useApp((s) => (subject === "client" ? (s.tabs.find((t) => t.key === s.activeTab)?.archiveId ?? null) : null));
  // A number, not the list: a list made anew at every look would draw the drawer without end.
  const unsaved = useApp((s) => unsavedTabs(s).length);
  const id = useId();
  const tabs = useRef<HTMLDivElement>(null);
  const choose = (to: DrawerTab, focus = false) => {
    setDrawer({ tab: to });
    if (focus) tabs.current?.querySelector<HTMLElement>(`[data-tab="${to}"]`)?.focus();
  };
  return (
    <aside aria-label="Details" className="flex h-full w-[clamp(340px,24vw,370px)] shrink-0 flex-col border-l border-line bg-bg-1">
      {/* The four tabs fill the row; the button above the drawer, in the top row, hides it (Ctrl+Alt+B). */}
      <header className="flex h-[41px] shrink-0 items-end border-b border-line px-2">
        <div ref={tabs} role="tablist" aria-label="Details of what is in front" className="flex min-w-0 flex-1 items-end overflow-x-auto [scrollbar-width:none]">
          {DRAWER_TABS.map((t) => (
            <button
              key={t}
              type="button"
              role="tab"
              id={`${id}-${t}`}
              data-tab={t}
              aria-selected={tab === t}
              aria-controls={`${id}-panel`}
              tabIndex={tab === t ? 0 : -1}
              onClick={() => choose(t)}
              onKeyDown={(e) => {
                const to = tabByKey(tab, e.key);
                if (to === null) return;
                e.preventDefault();
                e.stopPropagation();
                choose(to, true);
              }}
              className={cx("-mb-px flex h-8 shrink-0 items-center gap-1.5 border-b-2 px-1.5 text-xs font-semibold", tab === t ? "border-gold text-text-0" : "border-transparent text-text-2 hover:text-text-0")}
            >
              {DRAWER_LABEL[t]}
              {t === "changes" && unsaved > 0 && <span className="rounded-xs bg-gold/10 px-1 text-2xs font-medium text-gold" title={`${unsaved} open ${unsaved === 1 ? "document has" : "documents have"} unsaved work`}>{unsaved}</span>}
            </button>
          ))}
        </div>
      </header>
      <div role="tabpanel" id={`${id}-panel`} aria-labelledby={`${id}-${tab}`} tabIndex={0} className="flex min-h-0 flex-1 flex-col">
        {tab === "properties" && (tableId !== null ? <PropertiesPanel tableId={tableId} /> : <Inspector embedded />)}
        {tab === "references" && (tableId !== null ? <ReferencesPanel tableId={tableId} /> : <OfATable what="References are of a table's row." />)}
        {tab === "changes" && <ChangesPanel tableId={tableId} />}
        {tab === "problems" && <ProblemsPanel tableId={tableId} archiveId={archiveId} />}
      </div>
    </aside>
  );
}
