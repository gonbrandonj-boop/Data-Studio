// The Details panel's card of a thing the page shows and does not edit, chosen in the list of everything placed: a
// zone of the client's world\\TacticsZone.zon, a piece of the map's dungeon. Its values as its file holds them, where
// it is edited, and the editor's own label and folder for it.

import { X } from "lucide-react";
import { IconButton, KeyValue } from "../../components/ui/primitives";
import { OwnFields, type OwnProps } from "./ClientCard";

export function ReadCard({ what, title, rows, note, own, onClose }: { /** "Zone of the client's TacticsZone.zon" */ what: string; title: string; rows: [string, string][]; note: string; own: OwnProps | null; onClose: () => void }) {
  return (
    <section aria-label={`${what}: ${title}`} className="max-h-[60%] shrink-0 overflow-y-auto border-b border-line p-3 text-xs text-text-1" data-selectable>
      <header className="mb-2 flex items-center justify-between gap-2">
        <h3 className="truncate text-sm font-semibold text-text-0" title={title}>{title}</h3>
        <IconButton icon={X} label="Close" onClick={onClose} />
      </header>
      <KeyValue rows={rows} />
      <p className="mt-2 text-2xs text-text-2">{note}</p>
      {own && <OwnFields own={own} />}
    </section>
  );
}
