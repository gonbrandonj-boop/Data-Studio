// "Scale several columns": the ticked number columns of the selected rows times one percent, as one undo step. What
// would change is read first, by column; a level range narrows the rows, and on a client's monsters so does one map
// (the monsters its file holds); a scale can be kept as a recipe by name.
// Opened from Batch edit. The rules are scale.ts, the arithmetic the backend's (session/scale.rs).
import { lazy, Suspense, useEffect, useMemo, useRef, useState } from "react";
import { errorMessage, type ColumnView, type Step } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { Button, TextInput } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { ChangeSample } from "./ChangeSample";
import { sameRows } from "./batchMany";
import { columnName } from "./common";
import { columnLine, mapLine, mapWords, NO_FIRST, onMap, percentOf, readRecipes, recipesFor, ROUNDINGS, scalable, scaleLine, STORED, withinOf, withoutRecipe, withRecipe, writeRecipes, type MapMonsters, type Recipe, type Rounding, type Scale, type ScalePreview } from "./scale";
import { scaleApi } from "./scaleApi";
import type { Run } from "./useChange";
import { viewKey } from "./views";
import { mustSee, type Seen } from "./seen";
import { askReview } from "../review/ask";
import { useDbChoice } from "../../lib/legacy/dbChoice";
import { useSetups } from "../../lib/legacy/setupApi";
import { chosenConnection } from "../legacy/dbPairs";

// The part only the old server's database has, on the monsters' table (ScaleServer.tsx).
const ScaleServer = lazy(() => import("./ScaleServer"));

const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0";
/** How long after the last change of the choices their preview is read. */
const PREVIEW_DELAY = 200;

/** The kept recipes, or why they cannot be read; they are then left as they are. */
function kept(): { all: Recipe[]; why: string | null } {
  try {
    return { all: readRecipes(localStorage.getItem(STORED)), why: null };
  } catch (e) {
    return { all: [], why: errorMessage(e) };
  }
}

export default function ScaleDialog({
  columns, count, busy, tableId, path, rowIndexes, names, seen, run, toast, onClose, onBack,
}: {
  /** The columns a batch may change: never one that identifies the rows. */
  columns: ColumnView[];
  count: number;
  busy: boolean;
  tableId: number;
  path: Step[];
  rowIndexes: (names?: string, at?: Seen) => Promise<number[]>;
  names: string | undefined;
  seen: () => Seen | undefined;
  run: Run;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
  onClose: () => void;
  /** Back to Batch edit. */
  onBack: () => void;
}) {
  const numbers = useMemo(() => scalable(columns), [columns]);
  const whole = useMemo(() => numbers.filter((c) => c.kind === "integer"), [numbers]);
  const info = useApp((s) => s.tables[tableId]);
  const of = viewKey(info?.schemaId ?? "", path);
  // A client's monsters: EXP, gold and drops are in its server's database alone.
  const server = info?.schemaId === "MONS" && info.archiveId > 0 && path.length === 1 ? info.archiveId : null;
  const revision = useApp((s) => s.tables[tableId]?.state.revision);
  const [by] = useState(names); // as the dialog opened
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const [find, setFind] = useState("");
  const [percent, setPercent] = useState("");
  const [rounding, setRounding] = useState<Rounding>("nearest");
  const [range, setRange] = useState<{ column: string; from: string; to: string }>({ column: "", from: "", to: "" });
  const [store, setStore] = useState(kept);
  const [name, setName] = useState("");
  const [storeWhy, setStoreWhy] = useState<string | null>(null);

  const pct = percentOf(percent);
  const within = withinOf(range.column || null, range.from, range.to);
  const picked = numbers.filter((c) => ticked.has(c.key)).map((c) => c.key);
  const scale: Scale | null = "percent" in pct && "within" in within && picked.length ? { columns: picked, percent: pct.percent, rounding, within: within.within } : null;
  // One map's monsters only: each map's are read once, as their files were last saved.
  const [maps, setMaps] = useState<MapMonsters[] | string | null>(null);
  const [mapNo, setMapNo] = useState<number | null>(null);
  useEffect(() => {
    if (server === null) return;
    let on = true;
    scaleApi.mapMonsters(server).then((all) => on && setMaps(all), (e: unknown) => on && setMaps(errorMessage(e)));
    return () => void (on = false);
  }, [server]);
  const map = (Array.isArray(maps) && mapNo !== null && maps.find((m) => m.number === mapNo)) || null;
  const unread = Array.isArray(maps) ? maps.filter((m) => m.problem !== null) : [];
  // Which row is which monster is the database's to prove when one is connected (the one the server's part reads).
  const database = chosenConnection(useSetups((s) => (server === null ? undefined : s[server])), useDbChoice((s) => (server === null ? undefined : s.pick[server])))?.index ?? null;
  /** The rows a scale takes before its range: the selected ones, of the chosen map; `first`: the number of the
   *  table's first row, by which they were told. Refused when nothing proves that number. */
  const narrowed = async (at?: Seen): Promise<{ rows: number[]; first: number }> => {
    const rows = await rowIndexes(by, at);
    if (!map) return { rows, first: 0 };
    const first = await scaleApi.firstMonster(tableId, database);
    if (first === null) throw new Error(NO_FIRST);
    return { rows: onMap(rows, map, first), first };
  };
  const rowsNow = async (at?: Seen) => (await narrowed(at)).rows;
  const [taken, setTaken] = useState<{ map: number; rows: number; first: number } | null>(null);
  const choice = scale ? JSON.stringify([scale, mapNo, database]) : "";
  const why = !picked.length ? (server === null ? "Tick the columns to scale." : "No column of the table is ticked: Scale changes the table's own columns, and the server's values are kept below.") : "why" in pct ? (percent.trim() ? pct.why : "") : "why" in within ? within.why : "";

  const [plan, setPlan] = useState<{ choice: string; said: ScalePreview | string; rows?: number[] } | null>(null);
  const [again, setAgain] = useState(0); // after a refused Apply: what it would change now
  const latest = useRef(0);
  useEffect(() => {
    const id = ++latest.current;
    if (!scale) return;
    const timer = setTimeout(() => {
      const show = (said: ScalePreview | string, rows?: number[]) => id === latest.current && setPlan({ choice, said, rows });
      rowsNow()
        .then(async (rows) => show(await scaleApi.preview(tableId, path, rows, scale), rows))
        .catch((e: unknown) => show(errorMessage(e)));
    }, PREVIEW_DELAY);
    return () => clearTimeout(timer);
    // The table's revision: a change made elsewhere makes the preview one of the table as it was.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [choice, again, revision]);
  useEffect(() => () => void latest.current++, []);
  useEffect(() => {
    if (!map) return;
    let on = true;
    narrowed().then((n) => on && setTaken({ map: map.number, rows: n.rows.length, first: n.first }), () => on && setTaken(null));
    return () => void (on = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [map, revision, database]);
  const said = scale && plan?.choice === choice ? plan.said : null;
  const preview = said && typeof said === "object" ? said : null;

  const apply = async () => {
    if (!scale || !preview) return;
    const ok = await run(async () => {
      // The rows are named and changed on one read of the table: Rust refuses both once other rows may be there.
      const at = mustSee(seen());
      const r = await scaleApi.apply(tableId, path, sameRows(plan?.rows ?? [], await rowsNow(at)), scale, at);
      toast("ok", `Scaled to ${scale.percent} %: ${formatCount(r.value)} ${r.value === 1 ? "value" : "values"} in ${formatCount(preview.inRange)} rows changed (one undo step)`);
      return r.state;
    });
    if (ok) onClose();
    else setAgain((n) => n + 1);
  };

  const offered = recipesFor(store.all, of, columns);
  const use = (r: Recipe) => {
    setTicked(new Set(r.columns));
    setPercent(r.percent);
    setRounding(r.rounding);
    setRange(r.within ? { column: r.within.column, from: String(r.within.from), to: String(r.within.to) } : { column: "", from: "", to: "" });
    setName(r.name);
  };
  /** Reads the kept recipes again, changes them and keeps the result; a store that cannot be read or written is said. */
  const change = (how: (all: Recipe[]) => Recipe[]) => {
    try {
      const all = how(readRecipes(localStorage.getItem(STORED)));
      localStorage.setItem(STORED, writeRecipes(all));
      setStore({ all, why: null });
      setStoreWhy(null);
    } catch (e) {
      setStoreWhy(errorMessage(e));
    }
  };
  const shown = numbers.filter((c) => !find.trim() || columnName(c).toLowerCase().includes(find.trim().toLowerCase()));
  const tick = (keys: string[], on: boolean) => setTicked((t) => new Set(on ? [...t, ...keys] : [...t].filter((k) => !keys.includes(k))));
  const title = (key: string) => columnName(numbers.find((c) => c.key === key) ?? ({ key } as ColumnView));

  return (
    <Modal
      title={`Scale ${formatCount(count)} rows`}
      width={600}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" className="mr-auto" onClick={onBack}>Back to Batch edit</Button>
          <Button tone="ghost" onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={busy || !preview?.changes} onClick={() => void apply()}>
            {preview?.changes ? `Scale ${formatCount(preview.changes)} ${preview.changes === 1 ? "value" : "values"}` : "Scale"}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-xs">
        {(offered.length > 0 || store.why) && (
          <div className="flex flex-col gap-1">
            <span className="font-medium text-text-1">Recipes</span>
            {store.why && <p className="text-warn">{store.why}</p>}
            <ul className="flex flex-wrap gap-1.5">
              {offered.map(({ recipe, missing }) => (
                <li key={recipe.name} className="flex items-center gap-0.5">
                  <Button className="h-6 text-xs" disabled={missing.length > 0} title={missing.length ? `This list has no ${missing.join(", ")}` : `${recipe.columns.join(", ")} to ${recipe.percent} %`} onClick={() => use(recipe)}>
                    {recipe.name}
                  </Button>
                  <button type="button" aria-label={`Remove the recipe ${recipe.name}`} title="Remove this recipe" className="px-1 text-text-3 hover:text-err" onClick={() => change((all) => withoutRecipe(all, recipe))}>×</button>
                </li>
              ))}
            </ul>
          </div>
        )}
        <div className="flex flex-col gap-1">
          <div className="flex items-center gap-2">
            <span className="font-medium text-text-1">Columns</span>
            <span className="text-text-2">{picked.length} ticked of {numbers.length}</span>
            <TextInput aria-label="Find a column" placeholder="Find a column" value={find} onChange={(e) => setFind(e.target.value)} className="ml-auto h-6 w-44 text-xs" autoFocus />
            <button type="button" className="text-text-2 hover:text-text-0" onClick={() => tick(shown.map((c) => c.key), true)}>Tick shown</button>
            <button type="button" className="text-text-2 hover:text-text-0" onClick={() => setTicked(new Set())}>None</button>
          </div>
          <div className="grid max-h-36 grid-cols-2 gap-x-3 overflow-y-auto rounded-sm border border-line p-1.5" role="group" aria-label="The columns to scale">
            {shown.map((c) => (
              <label key={c.key} className="flex min-w-0 items-center gap-1.5 py-0.5" title={c.note || undefined}>
                <input type="checkbox" checked={ticked.has(c.key)} onChange={(e) => tick([c.key], e.target.checked)} />
                <span className="truncate text-text-0">{columnName(c)}</span>
              </label>
            ))}
            {!shown.length && <p className="col-span-2 text-text-2">{numbers.length ? "No column matches" : "This list has no number column that can be scaled"}</p>}
          </div>
        </div>
        <div className="flex flex-wrap items-end gap-3">
          <label className="flex flex-col gap-1">
            <span className="font-medium text-text-1">Percent</span>
            <TextInput aria-label="Percent" value={percent} onChange={(e) => setPercent(e.target.value)} placeholder="110" className="w-24" />
          </label>
          <label className="flex min-w-0 flex-1 flex-col gap-1">
            <span className="font-medium text-text-1">A result that is not whole goes</span>
            <select className={SELECT} value={rounding} onChange={(e) => setRounding(e.target.value as Rounding)}>
              {ROUNDINGS.map((r) => <option key={r.id} value={r.id}>{r.words}</option>)}
            </select>
          </label>
        </div>
        {whole.length > 0 && (
          <div className="flex flex-wrap items-end gap-2">
            <label className="flex min-w-0 flex-1 flex-col gap-1">
              <span className="font-medium text-text-1">Only the rows where</span>
              <select className={SELECT} aria-label="The column of the range" value={range.column} onChange={(e) => setRange({ ...range, column: e.target.value })}>
                <option value="">(every selected row)</option>
                {whole.map((c) => <option key={c.key} value={c.key}>{columnName(c)}</option>)}
              </select>
            </label>
            <label className="flex flex-col gap-1">
              <span className="font-medium text-text-1">is from</span>
              <TextInput aria-label="From" disabled={!range.column} value={range.from} onChange={(e) => setRange({ ...range, from: e.target.value })} className="w-20" />
            </label>
            <label className="flex flex-col gap-1">
              <span className="font-medium text-text-1">to</span>
              <TextInput aria-label="To" disabled={!range.column} value={range.to} onChange={(e) => setRange({ ...range, to: e.target.value })} className="w-20" />
            </label>
          </div>
        )}
        {typeof maps === "string" && <p className="text-warn">The maps' monsters could not be read, so the rows cannot be narrowed to one map: {maps}</p>}
        {Array.isArray(maps) && maps.length > 0 && (
          <div className="flex flex-col gap-1">
            <label className="flex flex-col gap-1">
              <span className="font-medium text-text-1">Only the monsters of map</span>
              <select className={SELECT} aria-label="The map whose monsters are scaled" value={mapNo ?? ""} onChange={(e) => setMapNo(e.target.value === "" ? null : Number(e.target.value))}>
                <option value="">(every selected row)</option>
                {maps.map((m) => <option key={m.number} value={m.number} disabled={m.problem !== null}>{mapWords(m)}</option>)}
              </select>
            </label>
            {map && <p className="text-text-2" aria-live="polite">{mapLine(map, taken?.map === map.number ? taken : null)}</p>}
            {unread.length > 0 && (
              <details>
                <summary className="cursor-pointer text-warn">{unread.length === 1 ? "1 map was not read" : `${unread.length} maps were not read`}, so it cannot be chosen</summary>
                <ul className="mt-1 flex flex-col gap-0.5 text-text-2">
                  {unread.map((m) => <li key={m.number}>Map {m.number}, {m.from}: {m.problem}</li>)}
                </ul>
              </details>
            )}
          </div>
        )}
        <p className="text-text-2">110 makes every value 10 % larger, 50 halves it. Each value must stay in its column's range; if one does not, nothing changes.</p>
        {why && <p className="text-text-1">{why}</p>}
        {typeof said === "string" && <p className="text-err" role="alert">{said}</p>}
        {scale && typeof said !== "string" && <p className="text-text-1" aria-live="polite">{preview ? scaleLine(preview) : "Reading what would change…"}</p>}
        {preview?.columns.map((c) => (
          <details key={c.column} open={preview.columns.length === 1 && c.changes > 0}>
            <summary className={c.changes ? "cursor-pointer text-text-0" : "text-text-2"}>{columnLine(c, title(c.column))}{c.sample.length < c.changes ? `. The first ${c.sample.length}:` : ""}</summary>
            {c.changes > 0 && <ChangeSample sample={c.sample} />}
          </details>
        ))}
        {server !== null && (
          <Suspense fallback={null}>
            <ScaleServer
              archiveId={server}
              tableId={tableId}
              percent={"percent" in pct ? pct.percent : null}
              rounding={rounding}
              rows={async () => scaleApi.rows(tableId, path, await rowsNow(), "within" in within ? within.within : null)}
              range={JSON.stringify([within, mapNo, database])}
              rowsWhy={"why" in within ? within.why : null}
              toast={toast}
              onReview={() => (onClose(), askReview(tableId))}
            />
          </Suspense>
        )}
        <div className="flex items-end gap-2 border-t border-line pt-2">
          <label className="flex min-w-0 flex-1 flex-col gap-1">
            <span className="font-medium text-text-1">Keep these choices as a recipe</span>
            <TextInput aria-label="The recipe's name" value={name} onChange={(e) => setName(e.target.value)} placeholder="A name, such as Harder bosses" maxLength={80} />
          </label>
          <Button disabled={!scale || !name.trim()} onClick={() => scale && change((all) => withRecipe(all, { name: name.trim(), of, ...scale }))}>Keep</Button>
        </div>
        {map && <p className="text-text-2">A recipe keeps the columns, the percent and the range; the map is chosen each time.</p>}
        {storeWhy && <p className="text-err" role="alert">The recipe was not kept: {storeWhy}</p>}
      </div>
    </Modal>
  );
}
