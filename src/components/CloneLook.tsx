// "Clone" in Quick edit, for an item: files of its own for the copy (cloneLookRules.ts). Each box ticked gives the copy a
// copy of that file of the original under the name typed; what the model list and the client get is said before
// anything is made.
import { boxWords, LOOK_WAITS, offerLine, type Look, type LookOffer, type LookPlan } from "./cloneLookRules";

const BOX = "h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-0 px-2 font-mono text-text-0 focus:border-gold/70 focus:outline-none disabled:opacity-50";

export default function CloneLook({ offer, look, plan, opening, problem, onChange }: {
  /** Null: still read. `why`: this row's model is no row of a list to copy. */
  offer: LookOffer | { why: string } | null;
  look: Look;
  /** What the table said the copy's look adds; none while nothing is ticked or it is still read. */
  plan: LookPlan | null;
  /** A box is ticked and the lists are still being opened for it. */
  opening: boolean;
  /** Why a list cannot take a model (it is read only, or could not be opened). */
  problem: string | null;
  onChange: (next: Look) => void;
}) {
  const set = (part: Partial<Look>) => onChange({ ...look, ...part });
  const file = (offer: LookOffer, kind: "texture" | "mesh") => {
    const on = look[kind];
    const name = kind === "texture" ? look.textureName : look.meshName;
    const words = boxWords(offer, kind);
    return (
      <div className="flex items-center gap-1.5">
        <label className="flex w-44 shrink-0 items-center gap-1.5">
          <input type="checkbox" checked={on} onChange={(e) => set({ [kind]: e.target.checked })} />
          <span className="text-text-0">{words.label}</span>
        </label>
        <input
          aria-label={words.typed}
          title={words.hint}
          value={name}
          disabled={!on}
          spellCheck={false}
          onChange={(e) => set(kind === "texture" ? { textureName: e.target.value } : { meshName: e.target.value })}
          className={BOX}
        />
      </div>
    );
  };
  return (
    <fieldset className="flex flex-col gap-1">
      <legend className="text-text-1">Give the copy files of its own</legend>
      {!offer && <p className="text-text-2">Reading the original's model…</p>}
      {offer && "why" in offer && <p className="break-words text-text-2">{offer.why}</p>}
      {offer && !("why" in offer) && (
        <>
          <p className="text-text-2">{offerLine(offer)} Unticked, the copy shares these files with it.</p>
          {offer.texture !== null && file(offer, "texture")}
          {file(offer, "mesh")}
          {offer.naming === "ending" && <p className="text-text-2">{boxWords(offer, look.texture && !look.mesh ? "texture" : "mesh").hint}.</p>}
          {offer.notes.map((note) => <p key={note} className="break-words text-text-2">{note}</p>)}
          <div role="status">
            {opening && <p className="text-text-2">{offer.lists.length === 1 ? "Opening the model list…" : `Opening the ${offer.lists.length} lists…`}</p>}
            {plan && (
              <ul className="list-disc pl-5 text-text-1">
                {plan.lines.map((line) => <li key={line} className="break-words">{line}</li>)}
              </ul>
            )}
          </div>
          {/* Said once, not with every reading of the lines above. */}
          {plan && <p className="pl-5 text-text-2">{LOOK_WAITS}</p>}
          {problem && <p role="alert" className="break-words text-err">{problem}</p>}
        </>
      )}
    </fieldset>
  );
}
