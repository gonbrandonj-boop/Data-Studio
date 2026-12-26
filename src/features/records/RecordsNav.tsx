// The Records list (Direction D v31's `records21`): the editors of a client's records and the studio's pages of work,
// in the place of the Clients list beside the page. A press opens the editor as its own document in the page beside
// the list: the design draws the editor inside its Records workspace, and here the editor is the table's own tab,
// with its one undo, its one save and its one review. The line of the table in front is lit.
import { useEffect, useMemo, useState, type KeyboardEvent } from "react";
import { Bell, Coins, History, Keyboard, Landmark, Languages, Layers, ScrollText, Search, Shield, ShoppingBag, SlidersHorizontal, Sparkles, Store, Unlink, X, Zap, type LucideIcon } from "lucide-react";
import { quickLabelOf } from "../../lib/legacy/quick";
import { useApp } from "../../stores/app";
import { cx, IconButton } from "../../components/ui/primitives";
import { useFrame } from "../../components/frame/frame";
import { clientName, useActiveClient } from "../../components/frame/railGo";
import { openEditor, tablesOf } from "./go";
import { GROUP_TITLE, editorCurrent, editorWhy, editorsFound, type Editor, type EditorGroup } from "./rules";

const ICON: Record<string, LucideIcon> = {
  quests: ScrollText, skills: Zap, shops: Store, grades: Coins, mall: ShoppingBag, sets: Shield, blessings: Sparkles, guild: Landmark, languages: Languages,
  repair: Unlink, snapshots: History, review: Layers, settings: SlidersHorizontal, notifications: Bell, commands: Keyboard,
};
const GROUPS: readonly EditorGroup[] = ["game", "workflow"];
const ROW = "nav-row flex h-7 w-full shrink-0 items-center gap-2.5 rounded-sm border border-transparent px-2.5 text-left text-sm font-medium";

/** Up and Down move between the lines, Home and End go to the first and the last. */
function lineKeys(e: KeyboardEvent<HTMLElement>) {
  if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key) || !(e.target instanceof HTMLButtonElement)) return;
  const lines = [...e.currentTarget.querySelectorAll<HTMLButtonElement>("button[data-editor]")];
  const at = lines.indexOf(e.target);
  if (at < 0) return;
  e.preventDefault();
  (e.key === "Home" ? lines[0] : e.key === "End" ? lines.at(-1) : lines[at + (e.key === "ArrowDown" ? 1 : -1)])?.focus();
}

export default function RecordsNav() {
  const client = useActiveClient();
  const name = useApp((s) => clientName(s, client));
  const [typed, setTyped] = useState("");
  const [pressed, setPressed] = useState<string | null>(null);
  // What the client has, read when the list is shown and when another client comes to the front. While it is being
  // read, and where it cannot be read, no line is off for it: a press says what is missing.
  const [has, setHas] = useState<Set<string> | null>(null);
  useEffect(() => {
    setHas(null);
    if (client === null) return;
    let live = true;
    tablesOf(client).then(
      (t) => live && setHas(t),
      () => undefined,
    );
    return () => void (live = false);
  }, [client]);
  // The commands' own reasons, as their menu lines say them, asked again whenever what is in front changes.
  const [commands, setCommands] = useState<typeof import("../commands") | null>(null);
  useEffect(() => {
    let live = true;
    void import("../commands").then(
      (m) => live && setCommands(m),
      () => undefined,
    );
    return () => void (live = false);
  }, []);
  const front = useApp((s) => `${s.activeTab}|${s.tabs.length}|${s.tablesRevision}|${Object.keys(s.archives).length}`);
  const whys = useMemo(() => new Map((commands?.commandsFound("") ?? []).map((c) => [c.id as string, c.off])), [commands, front]);
  // The table in front, when it is one of this client's that the list names.
  const label = useApp((s) => {
    const tab = s.tabs.find((t) => t.key === s.activeTab);
    const info = tab?.tableId === undefined ? undefined : s.tables[tab.tableId];
    return info && !info.file && info.archiveId === client ? quickLabelOf(info.title) : null;
  });
  const current = editorCurrent({ label }, pressed);
  const found = editorsFound(typed);
  const whyOf = (e: Editor) => editorWhy(e, name, e.table && has ? has.has(e.table.label) : null, e.command ? (whys.get(e.command) ?? null) : null);
  const run = (e: Editor) => {
    setPressed(e.id);
    void openEditor(e, client);
  };

  return (
    <section aria-label="Record editors" data-records className="flex min-h-0 flex-1 flex-col pb-2">
      <div className="flex shrink-0 items-center">
        <h2 className="nav-heading min-w-0 flex-1">Records</h2>
        <IconButton icon={X} label="Close the Records list: the Clients list takes its place back" className="mt-3" onClick={() => useFrame.setState({ records: false })} />
      </div>
      <p className="shrink-0 truncate px-2.5 pb-2 text-2xs text-text-2" title="The client in front, or the one last in front. Bring another client's tab to the front and the list speaks of that one.">
        {name ? <>Of <span className="font-medium text-text-1">{name}</span></> : "No client is open: the game data needs one"}
      </p>
      <label className="mb-1 flex h-8 shrink-0 items-center gap-2 rounded-sm border border-line bg-bg-1 px-2.5 text-sm focus-within:border-gold/60">
        <Search size={14} aria-hidden className="shrink-0 text-text-2" />
        <input
          type="text" role="searchbox" aria-label="Find an editor" placeholder="Find an editor" value={typed}
          onChange={(e) => setTyped(e.target.value)}
          onKeyDown={(e) => e.key === "Escape" && typed !== "" && (e.stopPropagation(), setTyped(""))}
          className="min-w-0 flex-1 bg-transparent text-text-0 outline-none placeholder:text-text-3"
        />
      </label>
      <div className="studio-links flex min-h-0 flex-1 flex-col overflow-y-auto" onKeyDown={lineKeys}>
        {GROUPS.map((group) => {
          const lines = found.filter((e) => e.group === group);
          if (!lines.length) return null;
          return (
            <div key={group} role="group" aria-label={GROUP_TITLE[group]} className="flex shrink-0 flex-col gap-px">
              <h3 className="nav-heading">{GROUP_TITLE[group]}</h3>
              {lines.map((e) => {
                const why = whyOf(e);
                const Icon = ICON[e.id]!;
                return (
                  // An off line keeps the focus and says why when pressed, as a command does in Find.
                  <button
                    key={e.id} type="button" data-editor={e.id} aria-current={current === e.id ? "true" : undefined} aria-disabled={why ? true : undefined}
                    title={why ?? e.what} onClick={() => run(e)}
                    className={cx(ROW, why ? "text-text-3" : "text-text-1 hover:bg-bg-3 hover:text-text-0")}
                  >
                    <Icon size={16} strokeWidth={1.75} aria-hidden className="shrink-0" />
                    <span className="min-w-0 flex-1 truncate">{e.label}</span>
                  </button>
                );
              })}
            </div>
          );
        })}
        {!found.length && <p className="px-2.5 pt-3 text-xs text-text-2">No editor is named that. Ctrl+K finds any command, file or record.</p>}
      </div>
    </section>
  );
}
