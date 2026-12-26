// Open documents (Direction D v31, C4; DESK-007): every open tab, found by typing a part of its name, its file, its
// client or its kind, and brought to the front, in the area it is in. A tab can be pinned or closed from its line.
// It lists what is open and opens nothing; closing goes through the tab's own close (stores/app.ts `closeTab`), so
// work that is not saved is asked about as it always is.
import { Pin, PinOff, X } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { unsavedTabs } from "../features/saveAll/documents";
import { useApp, type Tab } from "../stores/app";
import { Modal } from "./Modal";
import { AREA_NAMES, areaOf } from "./panes";
import { foundDocuments, type DocumentOf } from "./tabRules";
import { IconButton, TextInput, cx } from "./ui/primitives";

const KIND: Partial<Record<Tab["kind"], string>> = { dashboard: "Home", archive: "Client", table: "Table", scene: "3D scene", settings: "Settings", legacyfile: "File" };
const ASSET: Record<NonNullable<Tab["asset"]>["type"], string> = { texture: "Texture", sound: "Sound", model: "Model", effect: "Effect", world: "Map" };

interface Line extends DocumentOf {
  tab: Tab;
  /** Under the title: its client, what it is, and its area when it is not the first. */
  says: string;
  unsaved: boolean;
}

export default function OpenDocuments({ onClose }: { onClose: () => void }) {
  const tabs = useApp((s) => s.tabs);
  const active = useApp((s) => s.activeTab);
  const layout = useApp((s) => s.layout);
  const tables = useApp((s) => s.tables);
  const archives = useApp((s) => s.archives);
  const pending = useApp((s) => s.pending);
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLUListElement>(null);

  const lines = useMemo<Line[]>(() => {
    const unsaved = new Set(unsavedTabs({ tabs, tables, pending }).map((t) => t.key));
    return tabs.map((tab) => {
      const table = tab.tableId === undefined ? undefined : tables[tab.tableId];
      const clientId = tab.archiveId ?? (table && !table.file ? table.archiveId : undefined);
      const client = clientId === undefined ? undefined : archives[clientId]?.client?.name;
      const kind = tab.asset ? ASSET[tab.asset.type] : (KIND[tab.kind] ?? "Page");
      const area = areaOf(layout, tab.key);
      const file = tab.file ?? table?.file ?? undefined;
      const says = [client, kind, area !== 0 && `in the ${AREA_NAMES[area]} area`, tab.pinned && "pinned", unsaved.has(tab.key) && "not saved"].filter(Boolean).join(" · ");
      return { key: tab.key, title: tab.title, tab, says, unsaved: unsaved.has(tab.key), also: [says, file ?? "", table?.title ?? "", tab.asset ? `#${tab.asset.entry}` : ""] };
    });
  }, [tabs, tables, archives, layout, pending]);
  const found = useMemo(() => foundDocuments(lines, text), [lines, text]);
  const cur = Math.min(at, Math.max(0, found.length - 1));

  const go = (key: string) => {
    onClose();
    useApp.getState().activate(key);
  };
  const move = (to: number) => {
    setAt(to);
    list.current?.children[to]?.scrollIntoView({ block: "nearest" });
  };

  return (
    <Modal title="Open documents" onClose={onClose} width={560}>
      <TextInput
        autoFocus
        value={text}
        placeholder="A part of a name, a file, a client or a kind"
        aria-label="Find an open document"
        role="combobox"
        aria-expanded
        aria-controls="open-documents"
        aria-activedescendant={found[cur] ? `open-document-${cur}` : undefined}
        className="w-full"
        onChange={(e) => (setText(e.target.value), setAt(0))}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return;
          if (e.key === "ArrowDown") (e.preventDefault(), move(Math.min(found.length - 1, cur + 1)));
          else if (e.key === "ArrowUp") (e.preventDefault(), move(Math.max(0, cur - 1)));
          else if (e.key === "Home" && e.ctrlKey) (e.preventDefault(), move(0));
          else if (e.key === "End" && e.ctrlKey) (e.preventDefault(), move(found.length - 1));
          else if (e.key === "Enter" && found[cur]) (e.preventDefault(), go(found[cur].key));
        }}
      />
      <p className="mt-2 text-2xs text-text-3" role="status">
        {found.length === lines.length ? `${lines.length} open` : found.length ? `${found.length} of ${lines.length} open` : `None of the ${lines.length} open documents has “${text.trim()}” in its name, file, client or kind`}
      </p>
      <ul ref={list} id="open-documents" role="listbox" aria-label="Open documents" className="open-documents mt-2">
        {found.map((d, i) => (
          <li key={d.key} id={`open-document-${i}`} role="option" aria-selected={i === cur} data-front={d.key === active || undefined} className={cx("open-document", i === cur && "open-document-at")} onMouseMove={() => i !== cur && setAt(i)} onClick={() => go(d.key)}>
            <span className="min-w-0 flex-1">
              <b className="block truncate">{d.title}</b>
              <small className="block truncate">{d.says || "Page"}{d.key === active ? " · in front" : ""}</small>
            </span>
            {d.unsaved && <span className="open-document-dot" role="img" aria-label="Holds work that is not saved" />}
            {d.key !== "dashboard" && (
              <>
                <IconButton
                  icon={d.tab.pinned ? PinOff : Pin}
                  label={d.tab.pinned ? `Let ${d.title} go: it is pinned` : `Pin ${d.title}`}
                  aria-pressed={!!d.tab.pinned}
                  className={cx("h-6! w-6!", d.tab.pinned && "text-gold!")}
                  onClick={(e) => (e.stopPropagation(), useApp.getState().pinTab(d.key, !d.tab.pinned))}
                />
                <IconButton icon={X} label={`Close ${d.title}`} className="h-6! w-6!" onClick={(e) => (e.stopPropagation(), useApp.getState().closeTab(d.key))} />
              </>
            )}
          </li>
        ))}
      </ul>
      <p className="mt-3 text-2xs leading-relaxed text-text-3">Enter brings the document to the front, in the area it is in. Ctrl+Tab goes to the tab used before this one; held, it walks further back.</p>
    </Modal>
  );
}
