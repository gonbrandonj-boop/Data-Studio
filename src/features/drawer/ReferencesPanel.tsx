// References of the selected row: the records its values name, each with its raw number and the name the table read
// for it, and how other files find rows of this list. Shown from what the table already holds; nothing is searched.
// "Go to" selects the named record, in this table or in the client's table of such records (followRef.ts).
import { useState } from "react";
import { ArrowUpRight, Link2 } from "lucide-react";
import { SectionLabel } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { followRef } from "./followRef";
import { TABLE_NAMED } from "../../lib/recordRules";
import { refsOut, type RefOut } from "./rules";

const TARGET: Record<string, string> = {
  item: "item", monster: "monster", npc: "NPC", quest: "quest", playerSkill: "skill", npcSkill: "monster skill", set: "item set", costume: "costume",
  map: "map", message: "message", meshFile: "mesh file", textureFile: "texture file", action: "action", grade: "grade",
};

export function ReferencesPanel({ tableId }: { tableId: number }) {
  const info = useApp((s) => s.tables[tableId]);
  const selection = useApp((s) => s.tableSelection[tableId]);
  if (!info) return null;
  const row = selection?.rows === 1 ? selection.row : undefined;
  const out = row && selection ? refsOut(selection.columns, row.cells) : [];
  // What is recorded is of the table's own lists: inside a row's list (a longer path) it would be the outer list's.
  const list = selection?.list.length === 1 ? info.lists.find((l) => l.field === selection.list[0]) : undefined;
  const [going, setGoing] = useState<string | null>(null);
  const go = (r: RefOut) => {
    if (!row || !selection || going) return;
    setGoing(r.key);
    void followRef(tableId, [...selection.list, row.step], r).finally(() => setGoing(null));
  };
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4">
      <SectionLabel className="mb-2">This row names</SectionLabel>
      {selection?.rows === 1 && !row ? (
        <p role="status" className="text-xs text-text-2">Reading the row…</p>
      ) : !row ? (
        <p className="text-xs text-text-2">Select one row in the table to see the records its values name.</p>
      ) : out.length === 0 ? (
        <p className="text-xs text-text-2">No value of this row is known to name another record.</p>
      ) : (
        <ul className="flex flex-col gap-1.5">
          {out.map((r) => (
            <li key={r.key} className="rounded-sm border border-line bg-bg-0 px-2.5 py-1.5 text-xs">
              <div className="flex items-center gap-1.5 text-text-2">
                <Link2 size={12} className="shrink-0" />
                <span className="min-w-0 flex-1 truncate" title={r.name}>{r.name}</span>
                <span className="shrink-0 text-2xs text-text-3">{TARGET[r.target] ?? r.target}</span>
              </div>
              <div className="mt-0.5 flex items-baseline gap-2" data-selectable>
                <span className="font-mono tabular text-text-0">{r.value}</span>
                <span className={r.label ? "min-w-0 flex-1 truncate text-text-1" : "flex-1 text-text-3"} title={r.label ?? undefined}>{r.label ?? "no name read for this number"}</span>
                {TABLE_NAMED[r.target] && (
                  <button type="button" onClick={() => go(r)} disabled={going !== null} aria-label={`Go to ${r.label ?? r.value} in ${TABLE_NAMED[r.target]}`} title={`Go to this record in ${TABLE_NAMED[r.target]}`} className="flex min-h-6 shrink-0 items-center gap-0.5 rounded-sm px-1.5 py-0.5 text-2xs text-text-2 hover:bg-bg-2 hover:text-gold disabled:opacity-50">
                    Go to
                    <ArrowUpRight aria-hidden size={12} />
                  </button>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
      {list && (
        <>
          <SectionLabel className="mt-5 mb-2">How rows of this list are found</SectionLabel>
          <p className="text-xs leading-snug text-text-1" data-selectable>{list.referencedBy || "Nothing is recorded about what names rows of this list."}</p>
          {"field" in list.identity && <p className="mt-1.5 text-2xs text-text-3">A row is known by its <span className="font-mono text-text-2">{list.identity.field}</span>. Change that value and whatever names the row no longer finds it.</p>}
        </>
      )}
    </div>
  );
}
