// The bottom bar's first entries (Direction D v31's dock names them before Jobs and Output): References, History,
// Changes and Problems. Each is one of the studio's own commands (features/commandRules.ts), run as its menu line
// runs it: what it shows stands where the studio shows it (Details beside the page, the table's History window, the
// review of what is changed). One that cannot run now is drawn off and says why; a press on it says the same, since
// the command is asked again when it runs. The commands' code is Find's chunk: it is read a moment after the studio
// starts, and until then an entry is drawn as it would be with a table in front.
import { useEffect, useState } from "react";
import { CircleAlert, History, Layers, Network, type LucideIcon } from "lucide-react";
import { unsavedTabs, untabbed } from "../../features/saveAll/documents";
import { useApp } from "../../stores/app";
import { DOCK_COMMANDS, type DockCommandId } from "./dockEntries.ts";
import { runCommand } from "./run";

const ICON: Record<DockCommandId, LucideIcon> = { "view.references": Network, "table.history": History, "review.changes": Layers, "view.problems": CircleAlert };
/** After the first paint: the commands are not part of the studio's start. */
const AFTER_START = 1500;

export function DockCommands() {
  // What a command's "why not" depends on here: the tab in front and how much is unsaved.
  const front = useApp((s) => s.activeTab);
  const unsaved = useApp((s) => unsavedTabs(s).length + untabbed(s).length);
  const [off, setOff] = useState<Partial<Record<DockCommandId, string | null>>>({});
  const [ready, setReady] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setReady(true), AFTER_START);
    return () => clearTimeout(t);
  }, []);
  useEffect(() => {
    if (!ready) return;
    let live = true;
    import("../../features/commands").then(
      ({ commandsFound }) => {
        if (!live) return;
        const all = commandsFound("");
        setOff(Object.fromEntries(DOCK_COMMANDS.map((d) => [d.id, all.find((c) => c.id === d.id)?.off ?? null])));
      },
      () => undefined, // not read: the entries stay as they are, and a press says what happened
    );
    return () => void (live = false);
  }, [ready, front, unsaved]);
  return (
    <div role="group" aria-label="Panels of what is in front" className="flex items-center gap-0.5">
      {DOCK_COMMANDS.map((d) => {
        const Icon = ICON[d.id];
        const why = off[d.id] ?? null;
        return (
          <button key={d.id} type="button" data-dock-command={d.id} aria-label={d.label} aria-disabled={why ? true : undefined} title={why ? `${d.title}. ${why}` : d.title} onClick={() => void runCommand(d.id)}
            className="dock-tab aria-disabled:opacity-45">
            <Icon size={16} strokeWidth={1.7} aria-hidden />
            <span className="dock-word">{d.label}</span>
          </button>
        );
      })}
    </div>
  );
}
