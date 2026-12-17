// "Add to category…" in the item rows' menu: puts the selected items in the user's categories, or takes them out. The
// items themselves do not change.
import { useEffect, useMemo, useRef } from "react";
import { Modal } from "../../components/Modal";
import { CHOICE_ROW } from "../legacy/OperationUI";
import { useAnnounce } from "./Announcer";
import { CategoryName, keep, NewCategory } from "./OwnParts";
import type { Category } from "./ownShown.ts";
import { useOwnNames } from "./ownTypes";
import { insideOf, insideWords } from "./ownWords.ts";

export default function AddToCategory({ archiveId, keys, onClose }: { archiveId: number; keys: number[]; onClose: () => void }) {
  const own = useOwnNames(archiveId);
  const announce = useAnnounce();
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => box.current?.focus(), []);
  const rows = useMemo(() => own.categories.map((c) => ({ c, ...insideOf(c, keys) })), [own, keys]);
  const toggle = async (c: Category, out: number[], byType: number) => {
    const all = out.length === 0;
    const change = all ? { removeItems: keys } : { addItems: out };
    if (await keep(archiveId, { act: "members", id: c.id, ...change })) announce(all && byType ? `${keys.length - byType} taken out of ${c.name}, ${byType} stay with their whole type` : `${all ? "Taken out of" : "Added to"} ${c.name}`);
  };
  return (
    <Modal title="Add to category" onClose={onClose} width={420}>
      <div ref={box} tabIndex={-1} className="flex flex-col gap-3 text-sm text-text-1 outline-none">
        <p className="text-xs text-text-2">Tick a category to put {keys.length === 1 ? "the item" : `the ${keys.length} items`} in it. Only the studio keeps this: no item is changed.</p>
        {own.readOnly && <p role="alert" className="text-xs text-warn">{own.readOnly}</p>}
        <ul className="flex max-h-[45vh] flex-col gap-1.5 overflow-auto">
          {rows.map(({ c, inside, byType, out }) => {
            const all = out.length === 0;
            // What is in by its whole type cannot go alone.
            const fixed = byType === keys.length;
            return (
              <li key={c.id}>
                <label className={CHOICE_ROW} title={all && byType > 0 ? `${fixed ? "In it with the whole type" : `${byType} of them are in it with their whole type and stay when you take the others out`}: change that in More, Categories and type names` : undefined}>
                  <input type="checkbox" checked={all} ref={(el) => void (el && (el.indeterminate = inside > 0 && !all))} disabled={fixed || own.readOnly !== null} onChange={() => void toggle(c, out, byType)} />
                  <CategoryName of={c} />
                  <span className="shrink-0 text-xs text-text-2">{fixed ? "by the whole type" : inside > 0 && !all ? `${inside} of ${keys.length} in it` : all && byType ? `${byType} by the whole type: they stay` : insideWords(c)}</span>
                </label>
              </li>
            );
          })}
        </ul>
        {!own.readOnly && <NewCategory archiveId={archiveId} items={keys} onMade={(_, name) => announce(`Added to ${name}`)} />}
      </div>
    </Modal>
  );
}
