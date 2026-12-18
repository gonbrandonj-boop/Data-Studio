// The card of the client place chosen on a server map's page, read only: its kind, its row, its name and its values.
// Moving and turning it are the handles' and the keys'. Lazy: the page loads it with the first place chosen.

import { LocateFixed, X } from "lucide-react";
import { Button, IconButton, KeyValue } from "../../components/ui/primitives";
import type { ClientCardData } from "./clientKinds";

export default function ClientCard({ card, onLook, onClose }: { card: ClientCardData; onLook: () => void; onClose: () => void }) {
  const title = `${card.kind}, row ${card.row}`;
  const rows: [string, string][] = [["Kind", card.kind], ["Row", String(card.row)], ["Name", card.name], ...card.values];
  return (
    <section aria-label={`Client's place: ${title}`} className="w-72 rounded-md border border-line bg-bg-0/95 p-3" data-selectable>
      <header className="mb-2 flex items-center justify-between gap-2">
        <h3 className="truncate text-sm font-semibold text-text-0" title={`${title}: ${card.name}`}>{card.name}</h3>
        <IconButton icon={X} label="Close" onClick={onClose} />
      </header>
      <KeyValue rows={rows} />
      <div className="mt-2 flex items-center justify-between gap-2">
        <p className="text-2xs text-text-2">Drag the handles or use the arrows (Shift: 10). End puts it on the ground; Ctrl snaps.</p>
        <Button icon={LocateFixed} onClick={onLook}>Look at it</Button>
      </div>
    </section>
  );
}
