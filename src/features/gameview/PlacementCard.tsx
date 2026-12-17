// The client placement clicked in the game view, as the view tool names it: read only. It is not added to
// the selection. Or a monster or NPC (list 255) the page could not select,
// with why (`words`): the picture is catching up with an edit, or the old-client page's rows are edited elsewhere.

import { X } from "lucide-react";
import type { GameViewHit } from "../../lib/api";
import { IconButton, KeyValue } from "../../components/ui/primitives";
import { fmtV3 } from "../world/mapModel";
import { ACTOR_LIST, type ActorRow } from "./actorPick";
import { hoverLabel, kindName, NO_ROW } from "./gameView";

export function PlacementCard({ hit, onClose, at, words }: { hit: GameViewHit; onClose: () => void; at?: ActorRow | null; words?: string | null }) {
  const [x, y, z] = hit.center, label = hoverLabel(hit, at), actor = hit.list === ACTOR_LIST;
  const row = actor ? (at ? String(at.row) : "unknown") : hit.row === NO_ROW ? "none" : String(hit.row);
  return (
    <section aria-label={`Placement: ${label}`} className="studio-hud w-72 max-w-full rounded-md p-3">
      <header className="mb-3 flex items-center justify-between gap-2 border-b border-line pb-2">
        <h3 className="truncate text-sm font-semibold text-text-0" title={label}>{label}</h3>
        <IconButton icon={X} label="Close" onClick={onClose} />
      </header>
      <KeyValue rows={[["Kind", actor && hit.kind === "npc" ? "NPC" : kindName(hit.kind)], ["Row", row], ["Model", hit.model], ["Centre", fmtV3({ x, y, z }, 1)]]} />
      <p className="mt-3 border-t border-line pt-2 text-xs text-text-2">{words ?? "Read only: named by the game's picture."}</p>
    </section>
  );
}
