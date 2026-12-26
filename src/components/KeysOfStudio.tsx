// F1 outside a table: the studio's own keys, filtered as you type. Reference only; Escape or Close goes back to where
// F1 was pressed. The lines come from the command list (features/commandRules.ts), so a key is written in one place.
import { useState } from "react";
import { COMMANDS, MENUS } from "../features/commandRules";
import { Modal } from "./Modal";
import { keysFound, studioKeys } from "./studioKeys";
import { TextInput } from "./ui/primitives";

export default function StudioKeys({ onClose }: { onClose: () => void }) {
  const [query, setQuery] = useState("");
  const groups = keysFound(studioKeys(COMMANDS, MENUS), query);
  return (
    <Modal title="Keyboard shortcuts of the studio" onClose={onClose} width={680}>
      <div className="flex flex-col gap-3 text-xs">
        <TextInput autoFocus value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Type to filter" aria-label="Filter shortcuts" />
        {groups.length === 0 && <p className="text-text-3">No shortcut matches “{query.trim()}”.</p>}
        {groups.map((g) => (
          <section key={g.group} aria-label={g.group}>
            <h3 className="mb-1 font-semibold text-text-1">{g.group}</h3>
            <ul className="flex flex-col gap-1">
              {g.items.map((s) => (
                <li key={`${s.keys} ${s.does}`} className="flex items-baseline gap-3">
                  <kbd className="w-40 shrink-0 font-mono text-gold">{s.keys}</kbd>
                  <span className="text-text-2">{s.does}</span>
                </li>
              ))}
            </ul>
          </section>
        ))}
        <p className="text-2xs text-text-3">Every command, with or without a key, is in Find (Ctrl+K) and in the menus. A table and the 3D map list their own keys.</p>
      </div>
    </Modal>
  );
}
