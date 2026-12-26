// The scene's objects as a tree: found by name, selected, renamed, hidden, locked, left out of the game's file, put
// in another order, and hung on one another by dragging a row onto another. Each change is one step of the scene.

import { useEffect, useMemo, useRef, useState, type Dispatch, type KeyboardEvent, type SetStateAction } from "react";
import { ChevronDown, ChevronUp, Eye, EyeOff, Focus, Link2, Lock, LockOpen, Search, Upload } from "lucide-react";
import type { SceneCollection, SceneObject, SceneOp } from "../../../lib/legacy/sceneApi";
import { shown, useModelKeys } from "../../../lib/modelKeys";
import { IconButton, cx } from "../../../components/ui/primitives";
import { cannotHang, howPicked, listed, nameAsked, nameStep, picked, rowStep, stopOf } from "./sceneRules";

interface Props {
  objects: SceneObject[];
  collections: SceneCollection[];
  selection: number[];
  onSelect: (next: number[]) => void;
  /** The objects shown alone; null: none is. */
  only: number[] | null;
  setOnly: (only: number[] | null) => void;
  /** The object whose name is being typed; null: none. */
  renaming: number | null;
  setRenaming: Dispatch<SetStateAction<number | null>>;
  /** The names that were typed and not given, by object: an object's box opens with it again. The tab keeps them, so
   *  that one refused while another tab was in front is still there, and a tab that closes can say what it drops. */
  notGiven: Map<number, string>;
  busy: boolean;
  /** Makes a step; whether it was made. */
  ask: (op: SceneOp) => Promise<boolean>;
  say: (why: string) => void;
}

const FLAG = "h-6 w-6";

/** The object listed before `o` among those that hang where it hangs, and the one after it. */
function beside(objects: SceneObject[], o: SceneObject): { before: SceneObject | null; after: SceneObject | null; afterNext: SceneObject | null } {
  const same = objects.filter((x) => x.parent === o.parent);
  const at = same.findIndex((x) => x.id === o.id);
  return { before: same[at - 1] ?? null, after: same[at + 1] ?? null, afterNext: same[at + 2] ?? null };
}

export function Outliner(p: Props) {
  const [search, setSearch] = useState("");
  const [keep, setKeep] = useState(true);
  const [over, setOver] = useState<number | "top" | null>(null);
  const [name, setName] = useState("");
  const bound = useModelKeys();
  const { rows, found } = useMemo(() => listed(p.objects, search), [p.objects, search]);
  const inCollection = useMemo(() => {
    const names = new Map<number, string[]>();
    for (const c of p.collections) for (const id of c.objects) names.set(id, [...(names.get(id) ?? []), c.name]);
    return names;
  }, [p.collections]);
  const active = p.selection[p.selection.length - 1];
  const dragged = useRef<number[]>([]);
  const box = useRef<HTMLInputElement>(null);
  // Tab goes to one row and its buttons, and the arrow keys from there to the others.
  const tree = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState<number | null>(null);
  const ids = rows.map((o) => o.id);
  const stop = stopOf(ids, at, active);
  const toRow = (id: number) => tree.current?.querySelector<HTMLElement>(`[data-object="${id}"]`)?.focus();

  const typed = useRef("");
  typed.current = name;
  /** The name each object is being given now, so that Enter and the leaving of the box after it give it once. */
  const giving = useRef(new Map<number, string>());
  const notGiven = p.notGiven;
  const was = useRef<number | null>(null);
  /** The box was last left by Enter or Escape, and not by going to another control, which keeps the keyboard. */
  const byKey = useRef(false);
  useEffect(() => {
    // The box of a name is gone by a key pressed in it: the keyboard is on its row again.
    if (p.renaming === null && was.current !== null && byKey.current && document.activeElement === document.body) toRow(was.current);
    was.current = p.renaming;
    byKey.current = false;
    if (p.renaming === null) return;
    setName(giving.current.get(p.renaming) ?? notGiven.get(p.renaming) ?? p.objects.find((o) => o.id === p.renaming)?.name ?? "");
    queueMicrotask(() => box.current?.select());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.renaming]);

  /** Gives the object the name typed. The box stays until the step is made, and keeps the name when it is not. */
  const rename = (o: SceneObject) => {
    const next = nameAsked(name);
    const what = nameStep(name, o.name, giving.current.get(o.id));
    const shut = () => p.setRenaming((id) => (id === o.id ? null : id));
    if (what === "wait") return;
    notGiven.delete(o.id);
    if (next === null) return (shut(), p.say("A name is something: the name was left as it is."));
    if (what === "same") return shut();
    giving.current.set(o.id, next);
    void p.ask({ op: "rename", object: o.id, name: next }).then((made) => {
      // Another name may have been typed for it since, which is given after this one.
      const last = giving.current.get(o.id) === next;
      if (last) giving.current.delete(o.id);
      if (last && !made) notGiven.set(o.id, name);
      if (made && typed.current === name) shut();
    });
  };
  const onNameKey = (e: KeyboardEvent<HTMLInputElement>, o: SceneObject) => {
    if (e.key !== "Enter" && e.key !== "Escape") return;
    byKey.current = true;
    if (e.key === "Enter") return rename(o);
    notGiven.delete(o.id);
    p.setRenaming(null);
  };
  const onRowKey = (e: KeyboardEvent<HTMLDivElement>, id: number) => {
    // A key pressed in the row's box or on one of its buttons is theirs.
    if (e.target !== e.currentTarget) return;
    const to = e.ctrlKey || e.metaKey || e.altKey ? null : rowStep(ids, id, e.key);
    if (to !== null) toRow(to);
    else if ((e.key === "Enter" || e.key === " ") && !e.altKey) p.onSelect(picked(p.selection, id, howPicked(e)));
    else return;
    e.preventDefault();
  };
  const hang = (parent: number | null) => {
    const ids = dragged.current;
    setOver(null);
    const why = cannotHang(p.objects, ids, parent);
    if (why) return p.say(why);
    void p.ask({ op: "reparent", objects: ids, parent, keep });
  };
  const flags = (o: SceneObject, ids: number[], tabIndex: number) => (
    <span className="flex shrink-0 items-center">
      {o.linked.length > 0 && (
        <span title={`Shares its mesh with ${o.linked.length} other object${o.linked.length === 1 ? "" : "s"}: an edit of the mesh shows in all of them`} className="flex h-6 items-center gap-0.5 px-1 text-2xs text-gold">
          <Link2 size={12} />
          {o.linked.length + 1}
        </span>
      )}
      <IconButton tabIndex={tabIndex} className={FLAG} icon={Upload} label={o.exported ? "Goes into the game's file: click to leave it out" : "Left out of the game's file: click to put it in"} style={{ opacity: o.exported ? 1 : 0.35 }} disabled={p.busy} onClick={(e) => (e.stopPropagation(), p.ask({ op: "export", objects: ids, exported: !o.exported }))} />
      <IconButton tabIndex={tabIndex} className={FLAG} icon={o.locked ? Lock : LockOpen} label={o.locked ? "Locked: it cannot be moved or changed. Click to unlock" : "Lock it against moves and changes"} style={{ opacity: o.locked ? 1 : 0.35 }} disabled={p.busy} onClick={(e) => (e.stopPropagation(), p.ask({ op: "lock", objects: ids, locked: !o.locked }))} />
      <IconButton tabIndex={tabIndex} className={FLAG} icon={o.hidden ? EyeOff : Eye} label={o.hidden ? "Hidden in the view (it still goes into the game's file unless it is left out). Click to show" : `Hide it in the view (${shown(bound.hide)})`} style={{ opacity: o.hidden ? 0.45 : 1 }} disabled={p.busy} onClick={(e) => (e.stopPropagation(), p.ask({ op: "hide", objects: ids, hidden: !o.hidden }))} />
    </span>
  );

  return (
    <section aria-label="Objects" className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center gap-1 border-b border-line px-2 py-1.5">
        <label className="flex h-7 min-w-0 flex-1 items-center gap-1.5 rounded-sm border border-line-strong bg-bg-2 px-1.5 text-text-2 focus-within:border-gold">
          <Search size={13} />
          <input type="search" aria-label="Find an object by name" placeholder="Find an object…" className="w-full min-w-0 bg-transparent text-xs text-text-0 outline-none placeholder:text-text-3" value={search} onChange={(e) => setSearch(e.target.value)} />
        </label>
        <IconButton icon={Focus} active={p.only !== null} label={p.only !== null ? "Everything is shown again" : `Show only what is selected (${shown(bound.isolate)}). Nothing of the scene is changed by it`} disabled={p.only === null && !p.selection.length} onClick={() => p.setOnly(p.only !== null ? null : p.selection)} />
      </div>
      <div ref={tree} role="tree" aria-label="The scene's objects" aria-multiselectable onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setAt(null)} className="min-h-0 flex-1 overflow-y-auto py-1 text-xs">
        {rows.length === 0 && <p className="px-3 py-2 text-text-2">{p.objects.length ? "No object has that in its name." : "The scene is empty. Add a shape or a mesh file at the right."}</p>}
        {rows.map((o) => {
          const selected = p.selection.includes(o.id);
          // A click on a flag of a selected row changes every selected one.
          const chosen = selected ? p.selection : [o.id];
          const near = beside(p.objects, o);
          const tabIndex = o.id === stop ? 0 : -1;
          return (
            <div
              key={o.id}
              role="treeitem"
              aria-level={o.depth + 1}
              aria-selected={selected}
              tabIndex={tabIndex}
              onFocus={() => setAt(o.id)}
              onKeyDown={(e) => onRowKey(e, o.id)}
              data-object={o.id}
              draggable={!p.busy && p.renaming !== o.id}
              onDragStart={(e) => {
                dragged.current = selected ? p.selection : [o.id];
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData("text/plain", o.name);
              }}
              onDragOver={(e) => (e.preventDefault(), setOver(o.id))}
              onDragLeave={() => setOver((was) => (was === o.id ? null : was))}
              onDrop={(e) => (e.preventDefault(), hang(o.id))}
              onClick={(e) => {
                p.onSelect(picked(p.selection, o.id, howPicked(e)));
                // Picked with the mouse, the keyboard goes to the drawn view: the scene's keys (Tab into the mesh)
                // act on what was picked. Picked with the keyboard (no mouse press in the event), the row keeps it.
                if (e.detail > 0) e.currentTarget.closest("[data-scene-tab]")?.querySelector<HTMLElement>("[data-scene-viewport]")?.focus({ preventScroll: true });
              }}
              onDoubleClick={() => p.setRenaming(o.id)}
              className={cx("group flex h-7 cursor-default items-center gap-1 pr-1 focus-visible:-outline-offset-2", selected ? (o.id === active ? "bg-gold/20 text-text-0" : "bg-gold/10 text-text-0") : "text-text-1 hover:bg-bg-2", over === o.id && "outline outline-1 -outline-offset-1 outline-gold", found && !found.has(o.id) && "text-text-3")}
              style={{ paddingLeft: 8 + o.depth * 14 }}
            >
              {p.renaming === o.id ? (
                <input ref={box} aria-label={`Name of ${o.name}`} className="h-6 min-w-0 flex-1 rounded-sm border border-gold bg-bg-2 px-1 text-xs text-text-0 outline-none" value={name} maxLength={120} onChange={(e) => setName(e.target.value)} onClick={(e) => e.stopPropagation()} onBlur={() => ((byKey.current = false), rename(o))} onKeyDown={(e) => onNameKey(e, o)} />
              ) : (
                <span className={cx("min-w-0 flex-1 truncate", o.mesh === null && !o.curve && "italic")} title={`${o.name}${o.mesh === null && !o.curve ? " (holds other objects; it has no mesh)" : `: ${o.from}`}${o.modifiers.length ? `, with ${o.modifiers.length} modifier${o.modifiers.length === 1 ? "" : "s"}` : ""}${inCollection.has(o.id) ? `. In ${inCollection.get(o.id)!.join(", ")}` : ""}`}>
                  {o.name}
                </span>
              )}
              <span className="hidden shrink-0 items-center group-focus-within:flex group-hover:flex">
                <IconButton tabIndex={tabIndex} className={FLAG} icon={ChevronUp} label="List it before the one above it" disabled={p.busy || !near.before} onClick={(e) => (e.stopPropagation(), near.before && p.ask({ op: "order", object: o.id, before: near.before.id }))} />
                <IconButton tabIndex={tabIndex} className={FLAG} icon={ChevronDown} label="List it after the one below it" disabled={p.busy || !near.after} onClick={(e) => (e.stopPropagation(), p.ask({ op: "order", object: o.id, before: near.afterNext?.id ?? null }))} />
              </span>
              {flags(o, chosen, tabIndex)}
            </div>
          );
        })}
      </div>
      <div onDragOver={(e) => (e.preventDefault(), setOver("top"))} onDragLeave={() => setOver(null)} onDrop={(e) => (e.preventDefault(), hang(null))} className={cx("flex items-center justify-between gap-2 border-t border-line px-2 py-1.5 text-2xs text-text-2", over === "top" && "bg-gold/10 text-text-0")}>
        <span>Drag a row onto another to hang it there, or here to hang it on nothing.</span>
        <label className="flex shrink-0 items-center gap-1" title="On: it stays where it stands in the scene, and its own numbers change. Off: its own numbers stay, and it moves with what it now hangs on.">
          <input type="checkbox" checked={keep} onChange={(e) => setKeep(e.target.checked)} />
          Stays in place
        </label>
      </div>
    </section>
  );
}
