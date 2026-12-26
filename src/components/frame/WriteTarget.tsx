// Where a save of the document in front writes: the one place, in words, before anything is saved. It stands at the
// right end of the bottom bar, where Direction D v31 has its write indicator, at every width of the window. A press
// goes to where the place is set (Shell.tsx `follow`).
import { Check, Lock, TriangleAlert, type LucideIcon } from "lucide-react";
import { frontClient } from "../../features/legacy/shownRoots";
import { isMapTab, useApp } from "../../stores/app";
import { pageTarget, sceneTarget, writeTarget, type Go, type Tone } from "../statusRules";
import { cx } from "../ui/primitives";

// Never by colour alone: each destination has its mark as well as its words.
const MARK: Partial<Record<Tone, LucideIcon>> = { ok: Check, warn: TriangleAlert, plain: Lock };
const TEXT: Partial<Record<Tone, string>> = { ok: "text-ok", warn: "font-medium", plain: "text-text-2" };

export function WriteTarget({ follow }: { follow: (go: Go, client: number | null) => void }) {
  const tab = useApp((s) => s.tabs.find((t) => t.key === s.activeTab));
  const id = useApp(frontClient);
  const client = useApp((s) => (id === null ? undefined : s.archives[id]?.client));
  const table = useApp((s) => {
    const info = tab?.tableId === undefined ? undefined : s.tables[tab.tableId];
    return info && tab && !isMapTab(tab, s.tables) ? info : undefined;
  });
  if (!tab || tab.kind === "dashboard") return null;
  const page = tab.kind === "archive" ? "archive" : tab.kind === "asset" || tab.kind === "legacyfile" ? "file" : null;
  const to = table
    ? writeTarget({ title: table.title, file: table.file, editable: table.editable, why: table.readOnlyReason }, client ? { name: client.name } : null)
    : tab.kind === "scene" && tab.scene
      ? sceneTarget(tab.title, tab.scene.file ?? null)
      : page && client && tab.archiveId !== undefined
        ? pageTarget(page, { name: client.name, folder: client.folder })
        : null;
  const Mark = to ? MARK[to.tone] : undefined;
  if (!to) return null;
  // A scene's file is set on its own page: the words stand here, and nothing is pressed.
  if (to.go === "here")
    return (
      <span title={to.title} className={cx("status-item write-target flex min-w-0 shrink items-center truncate", to.tone === "warn" && "studio-warn", TEXT[to.tone])}>
        {Mark && <Mark size={12} aria-hidden className="shrink-0" />}
        {to.text}
      </span>
    );
  return (
    <button type="button" title={to.title} aria-label={`${to.text}. ${to.title}`} onClick={() => follow(to.go, id)}
      className={cx("status-item write-target flex min-w-0 shrink items-center truncate", to.tone === "warn" ? "studio-warn hover:brightness-110" : "hover:bg-bg-3", TEXT[to.tone])}>
      {Mark && <Mark size={12} aria-hidden className="shrink-0" />}
      {to.text}
    </button>
  );
}
