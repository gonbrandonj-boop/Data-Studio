// The panel beside a server map in 3D: the selected row's values and what can be done with it, or the counts and problems of
// the map. What the grid does not let you change is shown only, with the grid's reason.

import { lazy, Suspense, useEffect, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { Pencil, RotateCcw, X } from "lucide-react";
import { api, errorMessage, type CellView, type ColumnView, type FieldEdit, type GridView, type Issue, type ServerMapView, type Step, type TableState } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { Badge, Button, cx, IconButton } from "../../components/ui/primitives";
import { useAnnounce } from "../table/Announcer";
import { listOf } from "../table/common";
import { gridKey } from "../table/keys";
import { typedSet } from "../table/useCellEdit";
import { runningChange, WAIT } from "../table/useChange";
import type { StageProps } from "../table/useStage";
import type { Refusal, Save } from "./draft";
import { RowRefs } from "./InspectSections";
import { MapField, type Drafts } from "./MapField";
import { pathKey } from "./rowChanges";
import { useRowChanges } from "./useRowChanges";
import { beside, type Kind, type Layer, type Shape } from "./shapes";
import { countOf } from "./tools/serverRows";

const RefPicker = lazy(() => import("../table/RefPicker"));

/** One row of each kind, and all of them. */
export const TITLES: Record<Kind, [one: string, all: string]> = {
  monster_areas: ["Monster area", "Monster areas"], npcs: ["NPC", "NPCs"], portals: ["Portal", "Portals"],
  respawn_areas: ["Respawn area", "Respawn areas"], ladders: ["Ladder", "Ladders"], named_areas: ["Named area", "Named areas"],
};
const INNER: Partial<Record<Kind, string>> = { monster_areas: "monsters", npcs: "points", respawn_areas: "boxes" };
const LABELS: Record<string, string> = {
  x0: "X from", x1: "X to", z0: "Z from", z1: "Z to", y0: "Height from", y1: "Height to", x: "X", y: "Height", z: "Z", angle: "Angle", type: "Type", id: "Id",
  map: "To map", to_x: "To X", to_y: "To height", to_z: "To Z", min_level: "Level from", max_level: "Level to", faction: "For", name: "Name number",
  b1: "First byte", b2: "Second byte", w: "Last number", unread: "Not read",
};
const SIDES = ["x0", "x1", "z0", "z1"], HEIGHTS = ["y0", "y1"];
/** The values of a row that go under "More". */
const MORE = [...HEIGHTS, "b1", "b2", "w", "unread"];
const WHO: [string, string][] = [["1", "Light"], ["2", "Fury"], ["0", "Light and Fury"]];
const shown = (key: string, text: string) => (key === "faction" && WHO.find(([v]) => v === text)?.[1]) || text;
/** Less than this under the ground, an NPC only has its feet in the grass. One of type 0 is not in the game at all. */
const SUNK = 0.3;
/** No list inside a row of the game's maps comes near this. */
const MOST = 300;
/** A portal to this map leads to a room made for the one who goes in: there is no file to open. */
const SESSION = "200";

const GROUP = "flex flex-col gap-2 px-5 pb-5", GROUP_TITLE = "text-base font-semibold text-text-0";
const steps = (n: number) => formatCount(n < 10 ? Number(n.toFixed(1)) : Math.round(n));
const plural = (n: number, one: string) => `${formatCount(n)} ${one}${n === 1 ? "" : "s"}`;
/** Why a row, or a part of it, is shown only. What the studio will do about it one day is no reason here. */
export const lockOf = ({ identity, columns }: GridView) =>
  (identity?.by === "shownOnly" ? identity.why : columns.find((c) => !c.editable && c.kind !== "list" && c.key !== "unread")?.note)?.split(": ")[0];

/** The first click of a double click only: what is under the pointer by the second one is another row's button. */
const once = (act: () => Promise<void>) => (x: MouseEvent) => void (x.detail < 2 && act());

/** The selected row and the list in it, read together. */
interface Row { list: Kind; row: number; revision: number; outer: GridView; inner: GridView | null }

function useRow(tableId: number, list: Kind, row: number, revision: number) {
  const tables = useApp((s) => s.tablesRevision);
  const [found, setFound] = useState<Row | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let live = true; // the latest answer wins
    const inner = INNER[list];
    Promise.all([api.tableView(tableId, [list], row, 1, "", []), inner ? api.tableView(tableId, [list, row, inner], 0, MOST, "", []) : null]).then(
      ([outer, inner]) => {
        if (!live) return;
        setFound({ list, row, revision, outer, inner });
        setProblem(null);
      },
      (e: unknown) => live && setProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [tableId, list, row, revision, tables]);
  return { found, problem };
}

interface PanelProps {
  tableId: number;
  e: StageProps;
  view: ServerMapView;
  layers: Layer[];
  /** `view` is the table as it is now. */
  fresh: boolean;
  drafts: Drafts;
  /** Every typed value is saved. One that is not keeps its field, which has the focus then. */
  settled: () => Promise<boolean>;
  /** Selects a row and looks at it. */
  goTo: (list: Kind, row: number) => void;
  focusMap: () => void;
  /** How many steps under the ground the game puts the selected NPC. */
  below: number;
}

export function MapPanel(p: PanelProps & { list: Kind }) {
  const { e, list } = p;
  /** Ctrl+S in a field or drop-down, which the editor's own keys leave alone: the typed values first, then the file. */
  const onKey = async (x: KeyboardEvent) => {
    const at = x.target as HTMLElement;
    if (gridKey(x)?.type !== "save" || !at.matches("input, select") || at.closest('[role="dialog"]')) return;
    x.preventDefault();
    if (!(await p.settled())) return;
    await runningChange(p.tableId)?.catch(() => undefined);
    e.save();
  };
  return (
    <aside aria-label="Selected in the map" onKeyDown={(x) => void onKey(x)} className="flex min-h-0 flex-1 flex-col overflow-y-auto bg-bg-0">
      {/* A row an undo took out (the copy just made) is no row: its old values are not shown as if it were there. */}
      {e.row === null || (p.fresh && e.row >= countOf(p.view, list)) ? <Overview {...p} /> : <Selected key={`${list}|${e.row}`} {...p} row={e.row} />}
    </aside>
  );
}

function Head({ title, children }: { title: string; children: ReactNode }) {
  return (
    <header className="px-5 pt-5 pb-4">
      <h2 className="text-xl leading-tight font-semibold text-text-0">{title}</h2>
      <p className="mt-0.5 text-sm wrap-anywhere text-text-2">{children}</p>
    </header>
  );
}

// ---- nothing selected -------------------------------------------------------------------------------------------------

function Overview({ view, layers, fresh, settled, goTo }: PanelProps) {
  const go = async (list: Kind, row: number) => {
    if (await settled()) goTo(list, row);
  };
  const line = (i: Issue) => {
    const path = listOf(i.path), list = path[0] as Kind, row = typeof path[1] === "number" ? path[1] : i.path[path.length];
    const text = <span className="min-w-0 wrap-anywhere">{i.message}</span>;
    if (!(list in TITLES) || typeof row !== "number") return text;
    return (
      <button type="button" aria-disabled={!fresh} onClick={() => fresh && void go(list, row)} className={cx("min-w-0 text-left wrap-anywhere", fresh ? "hover:text-gold" : "text-text-3")}>
        {i.message}
      </button>
    );
  };
  return (
    <>
      <Head title="Nothing selected">Click an area or a mark in the map</Head>
      <section className={GROUP}>
        <h3 className={GROUP_TITLE}>On this map</h3>
        <dl className="grid grid-cols-[1fr_auto] gap-y-1 text-sm">
          {layers.map((l) => (
            <div key={l.list} className="contents">
              <dt className="text-text-1">{TITLES[l.list][1]}</dt>
              <dd className="text-right font-mono text-text-0 tabular">{formatCount(l.count)}</dd>
            </div>
          ))}
        </dl>
      </section>
      <section className={GROUP}>
        <h3 className={GROUP_TITLE}>{view.issues.length === 0 ? "No problems" : plural(view.issues.length, "problem")}</h3>
        {view.issues.some((i) => i.severity === "error") && <p className="text-xs text-text-2">Errors block saving.</p>}
        <ul className="flex flex-col gap-2 text-sm text-text-1">
          {view.issues.map((i, n) => (
            <li key={n} className="flex items-start gap-2">
              <Badge tone={i.severity === "error" ? "err" : "warn"}>{i.severity}</Badge>
              {line(i)}
            </li>
          ))}
        </ul>
      </section>
    </>
  );
}

// ---- a selected row ---------------------------------------------------------------------------------------------------

function Selected(p: PanelProps & { list: Kind; row: number }) {
  const { tableId, e, view, layers, list, row, drafts, settled } = p;
  const info = useApp((s) => s.tables[tableId]);
  const toast = useApp((s) => s.toast), announce = useAnnounce();
  const { found, problem } = useRow(tableId, list, row, e.revision);
  const changed = useRowChanges(tableId, list, row, e.revision);
  // The button the picker of monsters hangs from, and the monster of the area it picks another for (none: it adds one).
  const [picking, setPicking] = useState<{ from: HTMLElement; entry: { step: Step } | null } | null>(null);
  const mouse = useRef(false); // the drop-down was used with the mouse
  const name = `${TITLES[list][0]} ${row}`, at = layers.find((l) => l.list === list)?.shapes.find((s) => s.row === row) ?? null;
  const cells = found?.outer.rows[0], count = found?.outer.count, first = useRef(count);
  useEffect(() => {
    first.current ??= count;
    // Rows came or went in an editor whose tab was left meanwhile: the number may be another row's now.
    if (count !== first.current) e.show(list, null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [count]);
  if (!found || !info || cells?.index !== row) return <Head title={name}>{problem ?? (found ? "This row is gone" : "Loading…")}</Head>;
  const { outer, inner } = found, fresh = found.revision === e.revision && !e.busy;
  const innerPath: Step[] = [list, row, INNER[list] ?? ""];
  const canAdd = info.editable && (inner?.growable ?? false), canGrow = info.editable && outer.growable && view.editable.includes(list);

  /** A typed value, written only while the lists have the rows they had when they were read. */
  const save = (path: Step[], inside: boolean): Save => async (text) => {
    let refused: Refusal | null = null;
    const ok = await e.run(async () => {
      try {
        return await typedSet(tableId, { path, rows: { list: [list], count: outer.count } }, text, undefined, typedSet(tableId, { path, rows: inside && inner ? { list: innerPath, count: inner.count } : undefined }, text))();
      } catch (x) {
        refused = { why: errorMessage(x), kept: !!(x as { sticky?: boolean } | null)?.sticky };
        throw x;
      }
    }, undefined, undefined, true);
    return ok ? null : (refused ?? { why: WAIT, kept: false });
  };
  /** A change of rows, after every typed value. It gets the row as it is then. */
  const change = async (write: (now: GridView) => Promise<{ state: TableState }>, moves = false): Promise<boolean> => {
    if (!(await settled())) return false;
    return e.run(async () => {
      const now = await api.tableView(tableId, [list], row, 1, "", []);
      const inside = inner && (await api.tableView(tableId, innerPath, 0, 1, "", [])).count;
      if (now.count !== outer.count || (inner && inside !== inner.count)) throw new Error("Rows were added or removed meanwhile: nothing was changed");
      return (await write(now)).state;
    }, undefined, !moves);
  };

  const addMonster = async (hit: { key: number | string; name: string }) => {
    const edits: FieldEdit[] = [{ path: ["mob_id"], text: String(hit.key) }, { path: ["count"], text: "1" }];
    if (await change(() => api.tableInsertRow(tableId, innerPath, null, null, edits))) announce(`${hit.name} added`);
  };
  const removeMonster = async (index: number, monster: string) => {
    if (await change(() => api.tableRemoveRows(tableId, innerPath, [index]))) announce(`${monster} removed`);
  };
  /** The copy goes to the end of the list, so that no other area gets another number. */
  const duplicate = async () => {
    let copy: number | null = null;
    const done = await change(async (now) => {
      const number = (key: string) => Number(now.rows[0]?.cells[now.columns.findIndex((c) => c.key === key)]?.text);
      const [x0, x1] = [number("x0"), number("x1")], by = beside({ x0, x1 }, view.size);
      const edits = Number.isFinite(by) ? [{ path: ["x0"], text: String(x0 + by) }, { path: ["x1"], text: String(x1 + by) }] : [];
      const made = await api.tableInsertRow(tableId, [list], now.count, row, edits);
      copy = made.value;
      return made;
    }, true);
    if (!done || copy === null) return;
    e.show(list, copy);
    toast("info", `Duplicated as monster area ${copy}`);
    p.focusMap();
  };
  const remove = async () => {
    if (!(await change(() => api.tableRemoveRows(tableId, [list], [row]), true))) return;
    toast("ok", `Removed ${name.toLowerCase()}`);
    p.focusMap();
  };
  const openMap = async (map: string) => {
    if (info.file && (await settled())) await useApp.getState().openTableFile(info.file.replace(/[^\\/]*$/, `${map}.svmap`));
  };

  /** A changed value put back to what the file holds (rowChanges.ts): one undo step, after every typed value. */
  const putBack = (path: Step[], label: string) => {
    const c = changed.by.get(pathKey(path));
    if (!c || !info.editable) return null;
    const back = async () => {
      if (!(await settled())) return;
      if (await e.run(async () => api.tableRevert(tableId, changed.seen, { kind: c.kind, path: c.path }))) announce(`${label} put back to ${c.was === "" ? "empty" : c.was}`);
    };
    return <IconButton icon={RotateCcw} label={`Put ${label} back to the saved value (${c.was === "" ? "empty" : c.was})`} disabled={!fresh || changed.seen !== e.revision} onClick={() => void back()} className="absolute top-0 right-0 h-5! w-5!" />;
  };
  const value = (key: string, column: ColumnView, cell: CellView, path: Step[], inside: boolean, label = LABELS[key] ?? key, bare = false) =>
    cell.editable && info.editable ? (
      <div key={key} className={cx("relative min-w-0", bare && "w-16 shrink-0")}>
        <MapField label={label} bare={bare} column={column} cell={cell} revision={found.revision} fresh={fresh} drafts={drafts} save={save(path, inside)} leave={p.focusMap} />
        {!bare && putBack(path, label)}
      </div>
    ) : (
      <div key={key} className="flex min-w-0 flex-col gap-1" title={column.note || undefined}>
        <span className={bare ? "sr-only" : "text-xs text-text-2"}>{label}</span>
        <span className="font-mono text-sm wrap-anywhere text-text-0" data-selectable>{shown(key, cell.text)}</span>
      </div>
    );
  /** The values `keys` of a row of `grid`. */
  const values = (grid: GridView, index: number, keys: string[], base: Step[]) =>
    keys.flatMap((key) => {
      const c = grid.columns.findIndex((x) => x.key === key), column = grid.columns[c], cell = grid.rows[index]?.cells[c];
      return column && cell ? [value(key, column, cell, [...base, column.step ?? key], grid === inner)] : [];
    });
  const own = (keys: string[]) => values(outer, 0, keys, [list, row]);
  const text = (key: string) => cells.cells[outer.columns.findIndex((c) => c.key === key)]?.text ?? "";
  const pairs = "grid grid-cols-2 gap-2";
  const more = (fields: ReactNode[]) =>
    fields.length > 0 && (
      <details>
        <summary className="w-fit cursor-pointer text-xs text-text-2 hover:text-text-0">More</summary>
        <div className={`${pairs} mt-2`}>{fields}</div>
      </details>
    );
  /** The places in a row: an NPC's points, a respawn area's boxes. They are other fields once there are more or fewer. */
  const places = (keys: string[], title: string) =>
    inner?.rows.map((r) => (
      <section key={`${inner.count}|${r.index}`} className={GROUP}>
        <h3 className={GROUP_TITLE}>{inner.count > 1 ? `${title} ${r.index + 1} of ${inner.count}` : title}</h3>
        <div className={pairs}>{values(inner, r.index, keys, [...innerPath, r.step])}</div>
        {more(values(inner, r.index, HEIGHTS, [...innerPath, r.step]))}
      </section>
    ));
  const who = text("faction"), whoColumn = outer.columns.findIndex((c) => c.key === "faction");
  const lock = lockOf(outer), why = !info.editable ? info.readOnlyReason : lock ? `${list === "portals" ? "The rest is shown only" : "Shown only"}: ${lock}.` : null;

  return (
    <>
      <Head title={name}>{subtitle(list, at, view)}</Head>
      {p.below > SUNK && text("type") !== "0" && <p className="px-5 pb-4 text-sm text-warn">The game puts this NPC {steps(p.below)} {steps(p.below) === "1" ? "step" : "steps"} below the ground</p>}

      {list === "monster_areas" && inner && (
        <section className={GROUP}>
          <h3 className={GROUP_TITLE}>Monsters</h3>
          <ul className="divide-y divide-line border-b border-line">
            {inner.rows.map((r) => {
              const [id, count] = ["mob_id", "count"].map((key) => inner.columns.findIndex((c) => c.key === key)) as [number, number];
              const mob = r.cells[id], cut = mob?.label?.lastIndexOf(", level ") ?? -1, monster = cut > 0 ? mob!.label!.slice(0, cut) : (mob?.label ?? `Monster ${mob?.text}`);
              return (
                <li key={`${inner.count}|${r.index}`} className="flex items-start gap-2 py-1.5">
                  <div className="min-w-0 flex-1 text-sm" title={`Monster ${mob?.text}`}>
                    <p className="wrap-anywhere text-text-0">{monster}</p>
                    <p className="text-xs text-text-2">{cut > 0 ? mob!.label!.slice(cut + 2) : "no level known"}</p>
                  </div>
                  {value("count", inner.columns[count]!, r.cells[count]!, [...innerPath, r.step, "count"], true, `How many: ${monster}`, true)}
                  {mob?.editable && info.editable && (
                    <IconButton icon={Pencil} label={`Choose another monster in place of ${monster}`} disabled={!fresh} onClick={({ currentTarget }) => void settled().then((ok) => ok && setPicking({ from: currentTarget, entry: { step: r.step } }))} />
                  )}
                  {canAdd && <IconButton icon={X} label={`Remove ${monster}`} onClick={once(() => removeMonster(r.index, monster))} />}
                </li>
              );
            })}
          </ul>
          {inner.count === 0 && <p className="text-sm text-text-2">None</p>}
          {inner.count > inner.rows.length && <p className="text-xs text-text-2">{formatCount(inner.count - inner.rows.length)} more in Table</p>}
          {canAdd && <Button className="self-start" onClick={({ currentTarget }) => void settled().then((ok) => ok && setPicking({ from: currentTarget, entry: null }))}>Add a monster</Button>}
        </section>
      )}
      {list === "respawn_areas" && (
        <section className={GROUP}>
          {outer.columns[whoColumn] && cells.cells[whoColumn]?.editable && info.editable ? (
            <label className="flex flex-col gap-1 text-xs text-text-2" title={outer.columns[whoColumn].note}>
              For
              <select
                className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none"
                value={who}
                onPointerDown={() => void (mouse.current = true)}
                onKeyDown={() => void (mouse.current = false)}
                onChange={(x) => {
                  void save([list, row, "faction"], false)(x.target.value);
                  if (mouse.current) p.focusMap(); // Ctrl+Z does not work from a drop-down
                }}
              >
                {WHO.map(([v, side]) => <option key={v} value={v}>{side}</option>)}
                {!WHO.some(([v]) => v === who) && <option value={who}>{who === "3" ? "Light and Fury (3)" : `Nobody (${who})`}</option>}
              </select>
            </label>
          ) : own(["faction"])}
        </section>
      )}
      {list === "npcs" && <section className={GROUP}><div className={pairs}>{own(["type", "id"])}</div></section>}
      {list === "portals" && (
        <section className={GROUP}>
          <div className={pairs}>{own(["min_level", "max_level"])}</div>
          {info.schemaId === "vGAM" && text("map") !== SESSION && <Button className="self-start" onClick={() => void openMap(text("map"))}>Open map {text("map")}</Button>}
        </section>
      )}
      {list === "named_areas" && <section className={GROUP}><div className={pairs}>{own(["name"])}</div></section>}

      {list === "npcs" || list === "respawn_areas" ? (
        places(list === "npcs" ? ["x", "z", "y", "angle"] : SIDES, "Place")
      ) : (
        <section className={GROUP}>
          <h3 className={GROUP_TITLE}>Place</h3>
          <div className={pairs}>{own([...SIDES, "x", "z", "y"])}</div>
          {more(own(MORE))}
        </section>
      )}
      {list === "portals" && <section className={GROUP}><h3 className={GROUP_TITLE}>Where it leads</h3><div className={pairs}>{own(["map", "faction", "to_x", "to_z", "to_y"])}</div></section>}

      {list === "monster_areas" && canGrow && (
        <section className={GROUP}>
          <h3 className={GROUP_TITLE}>Area</h3>
          <div className="flex flex-wrap gap-2">
            <Button onClick={once(duplicate)}>Duplicate</Button>
            <Button onClick={once(remove)}>Remove</Button>
          </div>
        </section>
      )}
      {why && <p className={`${GROUP} text-xs text-text-2`}>{why}</p>}
      <RowRefs view={view} list={list} row={row} />
      {picking && inner && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the monsters" />}>
          <RefPicker
            tableId={tableId} column={{ ...inner.columns.find((c) => c.key === "mob_id")!, refers: "monster" }} rowPath={[...innerPath, picking.entry ? picking.entry.step : inner.count]} count={inner.count} anchor={picking.from.getBoundingClientRect()} run={e.run} announce={announce}
            // Another monster for an entry is written by the picker itself, as on the Table page: one undo step, the count stays.
            onPick={picking.entry ? undefined : (hit) => void addMonster(hit)}
            onClose={() => (setPicking(null), picking.from.focus())}
          />
        </Suspense>
      )}
    </>
  );
}

/** The line under the title. */
function subtitle(list: Kind, shape: Shape | null, view: ServerMapView): string {
  const box = shape?.boxes[0], size = box ? `${steps(box.x1 - box.x0)} by ${steps(box.z1 - box.z0)} steps` : "";
  if (list === "monster_areas") return [size, shape && plural(view.areas[shape.row]?.count ?? 0, "monster")].filter(Boolean).join(", ");
  return [size, shape?.text].filter(Boolean).join(", ");
}
