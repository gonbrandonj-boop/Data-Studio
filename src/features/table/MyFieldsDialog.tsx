// "Customize properties" (Direction D v31): which fields of the row's form are "My fields", and in what order
// (myFields.ts has the rules). The form itself is not changed: every field stays in its group.

import { useRef, useState } from "react";
import { ChevronDown, ChevronUp, Search, Square, SquareCheck, X } from "lucide-react";
import { Modal } from "../../components/Modal";
import { Button, IconButton, TextInput, cx } from "../../components/ui/primitives";
import { chosenOf, choices, moved, toggled } from "./myFields.ts";
import type { ShownGroup } from "./recordForm.ts";

/** `groups`: the form of the row shown. `chosen`: the list as it is kept. `onApply`: the new list, to keep and show. */
export function MyFieldsDialog({ groups, chosen, onApply, onClose }: { groups: readonly ShownGroup[]; chosen: readonly string[]; onApply: (list: string[]) => void; onClose: () => void }) {
  const [list, setList] = useState<string[]>(() => [...chosen]);
  const [query, setQuery] = useState("");
  const all = choices(groups);
  const here = all.map((c) => c.key);
  const shown = list.filter((k) => here.includes(k));
  const needle = query.trim().toLowerCase();
  const found = all.filter((c) => !needle || `${c.label} ${c.group}`.toLowerCase().includes(needle));
  const labelOf = (key: string) => all.find((c) => c.key === key)?.label ?? key;
  // The keyboard stays in the list: a row taken out hands it to the row now in its place (the search when none is
  // left), and a row moved to an end, where its own arrow goes off, to its other arrow.
  const rows = useRef<HTMLDivElement>(null);
  const find = useRef<HTMLInputElement>(null);
  const after = (pick: (box: HTMLDivElement) => HTMLElement | null | undefined) => requestAnimationFrame(() => (rows.current && pick(rows.current))?.focus());
  const drop = (key: string, at: number) => {
    setList(toggled(list, key));
    after((box) => { const left = box.querySelectorAll<HTMLButtonElement>("[data-my-drop]"); return left[Math.min(at, left.length - 1)] ?? find.current; });
  };
  const move = (key: string, by: number) => {
    setList(moved(list, key, by, here));
    after((box) => [...box.querySelectorAll<HTMLElement>("[data-my-row]")].find((r) => r.dataset.myKey === key)?.querySelector<HTMLButtonElement>(`[data-my-move="${by}"]:enabled, [data-my-move]:enabled`));
  };
  return (
    <Modal
      title="Customize properties"
      width={640}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" className="mr-auto" title="The six the studio starts with: level, lowest and highest attack, slots, the two prices" onClick={() => setList(chosenOf(null))}>Use the first set</Button>
          <Button tone="ghost" onClick={onClose}>Cancel</Button>
          <Button tone="primary" data-my-apply disabled={shown.length === 0} onClick={() => onApply(list)}>Apply</Button>
        </>
      }
    >
      <p className="mb-3 text-sm text-text-1">Choose the fields you use most, and their order. Every property stays where it is: "All properties" shows them all again.</p>
      <div className="grid grid-cols-2 gap-4">
        <div className="flex min-w-0 flex-col gap-2">
          <div className="relative flex items-center">
            <Search size={14} className="pointer-events-none absolute left-2 text-text-3" />
            <TextInput ref={find} autoFocus value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Find a field" aria-label="Filter the fields that can be chosen" className="w-full pl-7" />
          </div>
          <div role="group" aria-label="Fields of this row" className="flex max-h-[46vh] flex-col overflow-y-auto rounded-sm border border-line">
            {found.map((c) => {
              const on = list.includes(c.key);
              return (
                <button key={c.key} type="button" data-my-choice={c.label} aria-pressed={on} onClick={() => setList(toggled(list, c.key))}
                  className={cx("flex min-h-7 items-center gap-2 px-2 py-1 text-left text-sm outline-none hover:bg-bg-3 focus-visible:bg-bg-3", on ? "text-text-0" : "text-text-1")}>
                  {on ? <SquareCheck size={14} aria-hidden className="shrink-0 text-gold" /> : <Square size={14} aria-hidden className="shrink-0 text-text-3" />}
                  <span className="min-w-0 flex-1 truncate">{c.label}</span>
                  <span className="shrink-0 text-2xs text-text-3">{c.group}</span>
                </button>
              );
            })}
            {found.length === 0 && <p role="status" className="px-2 py-3 text-xs text-text-2">No matching fields.</p>}
          </div>
        </div>
        <div className="flex min-w-0 flex-col gap-2">
          <b className="flex h-7 items-center text-sm font-semibold text-text-0">My fields · {shown.length}</b>
          <div ref={rows} role="list" aria-label="My fields, in their order" className="flex max-h-[46vh] flex-col overflow-y-auto rounded-sm border border-line">
            {shown.map((key, i) => (
              <div key={key} role="listitem" data-my-row={labelOf(key)} data-my-key={key} className="flex min-h-8 items-center gap-1 px-2 text-sm text-text-0">
                <span className="min-w-0 flex-1 truncate">{labelOf(key)}</span>
                <IconButton icon={ChevronUp} label={`Move ${labelOf(key)} up`} data-my-move="-1" disabled={i === 0} onClick={() => move(key, -1)} />
                <IconButton icon={ChevronDown} label={`Move ${labelOf(key)} down`} data-my-move="1" disabled={i === shown.length - 1} onClick={() => move(key, 1)} />
                <IconButton icon={X} label={`Remove ${labelOf(key)}`} data-my-drop onClick={() => drop(key, i)} />
              </div>
            ))}
            {shown.length === 0 && <p role="status" className="px-2 py-3 text-xs text-text-2">Choose at least one field.</p>}
          </div>
          {list.length > shown.length && <p className="text-xs text-text-2">{list.length - shown.length} more {list.length - shown.length === 1 ? "is" : "are"} kept for the rows that have {list.length - shown.length === 1 ? "it" : "them"}: this row's form does not.</p>}
        </div>
      </div>
    </Modal>
  );
}
