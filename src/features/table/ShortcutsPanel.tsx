import { useState } from "react";
import { TextInput } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { shortcutGroups } from "./shortcuts";

/** Every key the table editor handles, filtered as you type. Reference only; Escape or Close returns to where F1 was pressed. */
export default function ShortcutsPanel(p: { onClose: () => void }) {
  const [query, setQuery] = useState("");
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const groups = shortcutGroups()
    .map((g) => ({ ...g, items: g.items.filter((s) => words.every((w) => `${g.group} ${s.keys} ${s.does}`.toLowerCase().includes(w))) }))
    .filter((g) => g.items.length > 0);
  return (
    <Modal title="Keyboard shortcuts" onClose={p.onClose} width={680}>
      <div className="flex flex-col gap-3 text-xs">
        <TextInput autoFocus value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Type to filter" aria-label="Filter shortcuts" />
        {groups.length === 0 && <p className="text-text-3">No shortcut matches “{query.trim()}”.</p>}
        {groups.map((g) => (
          <section key={g.group} aria-label={g.group}>
            <h3 className="mb-1 font-semibold text-text-1">{g.group}</h3>
            <ul className="flex flex-col gap-1">
              {g.items.map((s, i) => (
                <li key={i} className="flex items-baseline gap-3">
                  <kbd className="w-56 shrink-0 font-mono text-gold">{s.keys}</kbd>
                  <span className="text-text-2">{s.does}</span>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </Modal>
  );
}
