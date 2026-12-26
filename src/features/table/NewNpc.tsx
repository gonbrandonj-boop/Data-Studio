// "Create new NPC": the kinds to choose from, as shStudio's tabs group them (Merchants, Gate keepers, the standard NPCs by
// role). The kind is the NPC's group in NpcQuest (groups 1 to 13), so the new NPC is made in
// it with that type and the next type id (session/npcs.rs). Loaded when the button is pressed.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, type Step } from "../../lib/api";
import { ROLES } from "../record/forms.ts";
import { keepInside } from "./common";
import { kindKey } from "./create.ts";

const ITEM = "flex w-full items-center justify-between rounded-sm px-2 py-1 text-left hover:bg-bg-3";
/** NpcQuest's groups: 1 to 13. */
const GROUPS = 13;

export default function NewNpc({ tableId, path, onPick, onClose }: { tableId: number; path: Step[]; onPick: (like: number) => void; onClose: () => void }) {
  const panel = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => keepInside(panel.current));
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    panel.current?.focus();
    // The menu's own button (its parent's) toggles it: a press there is no press outside.
    const down = (e: MouseEvent) => {
      if (!panel.current?.parentElement?.contains(e.target as Node)) close.current();
    };
    document.addEventListener("mousedown", down);
    return () => document.removeEventListener("mousedown", down);
  }, []);
  // The place each kind's next NPC gets; without one (its group is full) creating it says why.
  const [next, setNext] = useState<Record<number, string>>({});
  useEffect(() => {
    let live = true;
    for (let kind = 1; kind <= GROUPS; kind++) api.tableNextNumber(tableId, path, null, kindKey(kind)).then((n) => live && setNext((all) => ({ ...all, [kind]: n.id })), () => undefined);
    return () => void (live = false);
    // The list is the one the menu was opened on.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tableId]);
  const kinds = ROLES.filter(([n]) => n >= 1 && n <= GROUPS);
  const item = ([n, name]: (typeof kinds)[number]) => (
    <button key={n} type="button" role="menuitem" className={ITEM} onClick={() => (onPick(kindKey(n)), onClose())}>
      <span>{name}</span>
      {next[n] && <span className="tabular text-text-2">NPC {next[n]}</span>}
    </button>
  );
  return (
    <div
      ref={panel}
      role="menu"
      aria-label="Kind of NPC"
      tabIndex={-1}
      onKeyDown={(e) => e.key === "Escape" && onClose()}
      className="absolute top-full right-0 z-30 mt-1 w-56 rounded-md border border-line-strong bg-bg-2 p-1 text-xs text-text-0 float-shadow focus:outline-none"
    >
      <p className="px-2 py-1 text-2xs text-text-2">The kind decides its group in NpcQuest: a merchant sells goods, a gate keeper has three destinations. Its number is the next place in that group, so it cannot be chosen.</p>
      {kinds.slice(0, 2).map(item)}
      <p className="mt-1 border-t border-line px-2 pt-1.5 pb-0.5 text-2xs text-text-2">Standard NPCs</p>
      {kinds.slice(2).map(item)}
    </div>
  );
}
