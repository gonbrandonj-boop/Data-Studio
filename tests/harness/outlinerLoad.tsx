// A load harness for the World Outliner, run inside the real program's own window: the real list component
// (src/features/servermap/PlaceList.tsx) drawn over the page with made-up rows, to see it with more things than any
// map of a client at hand holds. Nothing of the game's is read or written, and no build includes this file: the
// development server serves it when a test asks for it, from the window's console:
//
//   const h = await import("/tests/harness/outlinerLoad.tsx"); await h.mount(120000);  ...  h.unmount();
//
// The rows are spread over one kind for each of the list's categories, the first holding most of them.

import { useMemo, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import PlaceList, { type Placed } from "../../src/features/servermap/PlaceList";
import { CATEGORIES, kindKey, thingKey, type GroupBy, type PlaceKind } from "../../src/features/servermap/placeLines";
import type { Folder, Kept } from "../../src/features/servermap/outline";
import type { OutlineState } from "../../src/features/servermap/useOutline";

const NAMES = 400; // made-up files: the rows of a kind share them, as a map's rows share its models

function kindsOf(count: number): PlaceKind[] {
  const small = Math.max(1, Math.floor(count / 200)), big = count - small * (CATEGORIES.length - 1);
  return CATEGORIES.map((category, k): PlaceKind => {
    const n = k === 0 ? big : small, rows = Array.from({ length: n }, (_, i) => i);
    return { id: `load:${k}`, client: k % 2 === 0, name: `${category} (made up)`, colour: `hsl(${(k * 47) % 360} 55% 60%)`, category, rows, names: rows.map((i) => `made_up_${k}_${i % NAMES}.smod`), total: n, at: (i) => [i % 2048, (i * 7) % 2048] };
  });
}

function Load({ count }: { count: number }) {
  const kinds = useMemo(() => kindsOf(count), [count]);
  const [chosen, setChosen] = useState<Placed | null>(null), [picked, setPicked] = useState<ReadonlySet<string>>(new Set()), [hidden, setHidden] = useState<ReadonlySet<string>>(new Set());
  const [group, setGroup] = useState<GroupBy>("category"), [closed, setClosed] = useState<ReadonlySet<string>>(new Set());
  const [folders, setFolders] = useState<Folder[]>([]), [by, setBy] = useState<ReadonlyMap<string, Kept>>(new Map());
  const keep = (kind: PlaceKind, i: number, change: Partial<Kept>, into: Map<string, Kept>) => {
    const key = thingKey(kind, kind.rows[i]!), was = into.get(key);
    into.set(key, { list: kindKey(kind), row: kind.rows[i]!, name: kind.names[i]!, at: [...(kind.at(i) ?? [])], folder: was?.folder ?? null, label: was?.label ?? "", ...change });
  };
  const outline: OutlineState = {
    ready: true, problem: null, folders, by, lost: 0, group, closed, setGroup,
    toggle: (key) => setClosed((c) => { const n = new Set(c); (n.has(key) ? n.delete(key) : n.add(key)); return n; }),
    open: (keys) => setClosed((c) => new Set([...c].filter((k) => !keys.includes(k)))),
    closeAll: (keys) => setClosed(new Set(keys)),
    addFolder: (name) => (setFolders((f) => [...f, { id: f.length + 1, name }]), null),
    nameFolder: (id, name) => (setFolders((f) => f.map((x) => (x.id === id ? { ...x, name } : x))), null),
    removeFolder: (id) => setFolders((f) => f.filter((x) => x.id !== id)),
    putIn: (things, id) => setBy((b) => { const n = new Map(b); for (const t of things) keep(t.kind, t.i, { folder: id }, n); return n; }),
    label: (t, text) => (setBy((b) => { const n = new Map(b); keep(t.kind, t.i, { label: text.trim() }, n); return n; }), null),
    forgetLost: () => undefined,
  };
  const keyOf = (p: Placed) => thingKey(p.kind, p.row);
  return (
    <div data-load-harness style={{ position: "fixed", left: 40, top: 60, width: 340, height: 640, zIndex: 9999, display: "flex", flexDirection: "column", background: "var(--color-bg-0, #111)", border: "2px solid #e2bf76" }}>
      <PlaceList
        kinds={kinds} chosen={chosen && { key: kindKey(chosen.kind), row: chosen.row }} picked={picked} hidden={hidden} locked={new Set()} missing={(kind, i) => kind.id === "load:0" && i % 5000 === 7} outline={outline}
        onPick={(kind, row) => (setChosen({ kind, row }), setPicked(new Set([thingKey(kind, row)])))}
        onAdd={(things, how) => setPicked((p) => { const n = new Set(how === "range" ? [] : p); for (const t of things) (how === "toggle" && n.has(keyOf(t)) ? n.delete(keyOf(t)) : n.add(keyOf(t))); return n; })}
        onHide={(things, hide) => setHidden((h) => { const n = new Set(h); for (const t of things) (hide ? n.add(keyOf(t)) : n.delete(keyOf(t))); return n; })}
      />
    </div>
  );
}

let root: Root | null = null, host: HTMLDivElement | null = null;

/** Draws the list with `count` made-up things; how long the first drawing took, in milliseconds. */
export async function mount(count: number): Promise<number> {
  unmount();
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  const from = performance.now();
  root.render(<Load count={count} />);
  await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  return Math.round(performance.now() - from);
}

export function unmount() {
  root?.unmount();
  host?.remove();
  (root = null), (host = null);
}
