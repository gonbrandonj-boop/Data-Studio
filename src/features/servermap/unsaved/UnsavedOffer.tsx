// The offer of a map's edits that were not saved when the studio last stopped, over the picture: each half brought
// back or dropped (useUnsaved.ts). It stays until it is answered.

import { Button } from "../../../components/ui/primitives";
import { clientWords, serverWords } from "./unsaved";
import type { UnsavedOfferState } from "./useUnsaved";

export default function UnsavedOffer({ offer, sha }: { offer: UnsavedOfferState; sha: string | null }) {
  const { left, busy, back, drop } = offer;
  if (!left) return null;
  const line = (half: "client" | "server", words: string, readable: boolean) => (
    <div key={half} className="flex flex-wrap items-center gap-2">
      <span className="min-w-0 flex-1 basis-64" data-selectable>{words}</span>
      {readable && (
        <Button disabled={busy} onClick={() => back(half)} title="They are this tab's edits again, not saved: Save writes them, Undo takes them back">
          Bring them back
        </Button>
      )}
      <Button tone="danger" disabled={busy} onClick={() => drop(half)} title="Removes what was kept from the disk. The map's files stay as they are">
        Drop them
      </Button>
    </div>
  );
  return (
    // Below the walked mark, which is drawn over the picture's top and is never hidden (proof/ProofTools.tsx).
    <div role="group" aria-label="Edits that were not saved" className="mt-16 flex max-w-2xl flex-col gap-1.5 rounded-sm border border-gold-dim bg-bg-0/95 px-2 py-1.5 text-xs text-text-1">
      {left.client && line("client", clientWords(left.client, sha), true)}
      {left.clientProblem && line("client", `What was kept of the client's map's unsaved edits cannot be read, so it cannot be brought back: ${left.clientProblem}`, false)}
      {left.server && line("server", serverWords(left.server), true)}
      {left.serverProblem && line("server", `What was kept of the server map's unsaved edits cannot be brought back: ${left.serverProblem}`, false)}
      <p className="text-text-2">Until each is answered, this tab's new edits of that half are not kept on the disk.</p>
    </div>
  );
}
