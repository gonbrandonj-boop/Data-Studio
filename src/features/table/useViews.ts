// The working state of one list view (typed filter, chips, sort, density, column layout, grid or tiles) and the saved and built-in
// views it can be switched to. Saved views live per schema and path (`viewKey`); a new path re-applies the active view.

import { useCallback, useEffect, useMemo, useRef, useState, type SetStateAction } from "react";
import { api, errorMessage, type ColumnView, type SortKey, type Step, type TableInfo, type ViewsOf } from "../../lib/api";
import { keyedCache } from "../../lib/keyedCache";
import { useApp } from "../../stores/app";
import { combineFilter, typedProblem, withKeys, type Chip, type FilterProblem } from "./filters";
import type { ColumnLayout, Density } from "./layout";
import { ownSearch, useOwn } from "./ownShown";
import { useModeAsk } from "./modeAsk";
import { lastView, listKey } from "./usePlace";
import { builtinViews, BY_KIND, DEFAULT_LAYOUT, focusLayout, newViewId, readLayout, sameLayout, shownColumns, toSaved, viewKey, withColumns, withQuick, type View, type ViewLayout } from "./views";

interface ViewsArgs {
  info: TableInfo;
  path: Step[];
  /** The columns of the list shown at `path` (empty until they are known, and for anything but a list). */
  columns: ColumnView[];
  identityField: string | null;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
}

const BUILTIN_ALL = "builtin:all";
/** How long after a key the typed filter is asked for: keys in one burst count as one, and the rows are painted within
 *  100 ms of the key (docs/PERFORMANCE.md: a filter of the largest table and its painting take about 35 ms). */
const FILTER_AFTER_MS = 40;
// The saved views per list, read once per project (the views file is the project's, and only these writes change it).
const savedViews = keyedCache<ViewsOf>();
const projectVersion = () => {
  const s = useApp.getState();
  return `${s.projectRun}|${s.project?.dir ?? ""}`;
};
const update = <T>(v: SetStateAction<T>, old: T): T => (typeof v === "function" ? (v as (o: T) => T)(old) : v);

export function useViews(a: ViewsArgs) {
  const { info, path, columns, identityField, toast } = a;
  const key = viewKey(info.schemaId, path);
  const pathId = JSON.stringify(path);
  const [stored, setStored] = useState<{ key: string; of: ViewsOf } | null>(null);
  // What this list was last left with, if it was shown before.
  const left = () => (lastView.get(listKey(info.tableId, pathId)));
  const [work, setWork] = useState<ViewLayout>(() => left()?.work ?? DEFAULT_LAYOUT);
  const [expr, setExpr] = useState(work.expression); // the typed filter after its 200 ms pause
  const [activeId, setActiveId] = useState(() => left()?.activeId ?? BUILTIN_ALL);
  const [applied, setApplied] = useState<string | null>(() => (left() ? pathId : null)); // the path whose active view has been applied

  // The saved views of this schema and path.
  useEffect(() => {
    let live = true;
    savedViews.get("views", projectVersion(), key, () => api.tableViews(key)).then(
      (of) => live && setStored({ key, of }),
      (e) => {
        if (!live) return;
        toast("error", errorMessage(e));
        setStored({ key, of: { active: null, views: [], readOnly: errorMessage(e) } });
      },
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  const ofKey = stored?.key === key ? stored.of : null;
  const views = useMemo<View[]>(
    () => [
      ...builtinViews(info.schemaId, path, columns, identityField),
      ...(ofKey?.views ?? []).map((s) => ({ id: s.id, name: s.name, builtin: false, layout: readLayout(s.layout) })),
    ],
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [info.schemaId, key, columns, identityField, ofKey],
  );
  const active = views.find((v) => v.id === activeId) ?? (views[0] as View);

  const show = useCallback((layout: ViewLayout) => (setWork(layout), setExpr(layout.expression)), []);
  // A new path starts as it was left, or from the default; then its active view is applied once its columns are known.
  const shown = useRef(pathId);
  useEffect(() => {
    if (shown.current === pathId) return;
    shown.current = pathId;
    const was = left();
    show(was?.work ?? DEFAULT_LAYOUT);
    setActiveId(was?.activeId ?? BUILTIN_ALL);
    setApplied(was ? pathId : null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pathId, show]);
  // A list shown before is filtered by the names it had: its own come with its first page.
  const named = columns.length ? columns : (left()?.columns ?? columns);
  useEffect(() => {
    if (applied === pathId) lastView.set(listKey(info.tableId, pathId), { work, activeId, columns: named });
  }, [applied, pathId, info.tableId, work, activeId, named]);
  useEffect(() => {
    if (applied === pathId || !ofKey || columns.length === 0) return;
    const v = views.find((x) => x.id === ofKey.active) ?? (views[0] as View);
    setActiveId(v.id);
    show(v.layout);
    setApplied(pathId);
  }, [applied, pathId, ofKey, columns, views, show]);

  // A view the table was asked to open in (the rail's Items and Monsters: the record view), taken once.
  const askedMode = useModeAsk((s) => s[info.tableId]);
  useEffect(() => {
    if (!askedMode || applied !== pathId) return;
    setWork((w) => ({ ...w, mode: askedMode }));
    useModeAsk.setState({ [info.tableId]: undefined });
  }, [askedMode, applied, pathId, info.tableId]);

  useEffect(() => {
    const t = setTimeout(() => setExpr(work.expression), FILTER_AFTER_MS);
    return () => clearTimeout(t);
  }, [work.expression]);

  const keys = useMemo(() => (columns.length ? columns.map((c) => c.key) : null), [columns]);
  const own = useOwn((s) => (key === "ITEM:items" ? s[info.archiveId] : undefined));
  const typed = useMemo(() => (own && ownSearch.typed ? ownSearch.typed(expr, own) : expr), [expr, own]);
  const byKeys = useMemo(() => withKeys(typed, named), [typed, named]);
  const filter = useMemo(() => combineFilter(byKeys, work.chips, keys), [byKeys, work.chips, keys]);
  /** The first place of the filter the list did not understand, marked in the text of the box. None while the box
   *  holds text the list has not read yet: the place would be of other text. */
  const problemOf = useCallback(
    (problems: FilterProblem[] | undefined) => {
      const first = problems?.[0];
      if (!first || work.expression !== expr) return null;
      // The items' own search words are rewritten before they are sent: the reason then, with nothing marked.
      return typed === expr ? typedProblem(first, typed, named) : { before: expr, at: "", after: "", message: first.message };
    },
    [work.expression, expr, typed, named],
  );
  const byKind = active.id === BY_KIND;
  /** The layout of the list's columns as they are shown now. */
  const layoutFor = useCallback((of: ColumnView[], w = work) => shownColumns(w, byKind, of, byKeys), [work, byKind, byKeys]);

  /** Find by name: the working layout becomes the default for finding (the stored active view is not touched). */
  const focus = useCallback((query: string) => (setWork((w) => focusLayout(w, query)), setExpr(query)), []);
  const setText = useCallback((expression: string) => setWork((w) => ({ ...w, expression })), []);
  const setTextNow = useCallback((expression: string) => (setWork((w) => ({ ...w, expression })), setExpr(expression)), []);
  const setChips = useCallback((v: SetStateAction<Chip[]>) => setWork((w) => ({ ...w, chips: update(v, w.chips) })), []);
  const setSort = useCallback((v: SetStateAction<SortKey[]>) => setWork((w) => ({ ...w, sort: update(v, w.sort) })), []);
  const setDensity = useCallback((density: Density) => setWork((w) => ({ ...w, density })), []);
  const setMode = useCallback((mode: ViewLayout["mode"]) => setWork((w) => ({ ...w, mode })), []);
  const setColumnLayout = (v: SetStateAction<ColumnLayout>) =>
    setWork((w) => {
      const was = layoutFor(named, w);
      return withColumns(w, byKind, was, update(v, was));
    });

  const readOnly = ofKey?.readOnly ?? null;
  const locked = readOnly !== null || !ofKey;
  // The quick filters stay while built-in views are switched, so they are no change to one; a saved view stores them.
  const quick = work.chips.filter((c) => c.quick);
  const layoutOf = (v: View): ViewLayout => withQuick(v, quick);
  const modified = !sameLayout(work, layoutOf(active));

  // A write to the views file; its answer replaces the saved views.
  const write = async (fn: () => Promise<ViewsOf>, then?: () => void) => {
    if (locked) return;
    try {
      const of = await fn();
      savedViews.set("views", projectVersion(), key, of);
      setStored({ key, of });
      then?.();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const raw = (id: string) => ofKey?.views.find((v) => v.id === id)?.layout;
  /** Saves `layout` as a new view, makes it the active one and shows it. */
  const create = (name: string, { kinds: _, ...layout }: ViewLayout) => {
    const id = newViewId((ofKey?.views ?? []).map((v) => v.id), Date.now());
    void write(
      async () => (await api.tableViewsPut(key, toSaved({ id, name, builtin: false, layout }, undefined)), api.tableViewsActivate(key, id)),
      () => (setActiveId(id), show(layout)),
    );
  };

  return {
    text: work.expression,
    expr,
    setText,
    setTextNow,
    focus,
    filter,
    problemOf,
    chips: work.chips,
    setChips,
    sort: work.sort,
    setSort,
    density: work.density,
    setDensity,
    mode: work.mode,
    /** The list these are the views of: a head of another list (a moment after the path changed) is not this one's. */
    path,
    setMode,
    layoutFor,
    setColumnLayout,
    views,
    activeId: active.id,
    modified,
    readOnly: readOnly,
    /** The active view has been applied: what the grid shows is that view's (a focus filter must wait for this). */
    ready: applied === pathId,
    activate(id: string) {
      const v = views.find((x) => x.id === id);
      if (!v) return;
      setActiveId(id);
      show(layoutOf(v));
      void write(() => api.tableViewsActivate(key, id));
    },
    save() {
      if (active.builtin) return;
      void write(() => api.tableViewsPut(key, toSaved({ ...active, layout: work }, raw(active.id))));
    },
    saveAs(name: string) {
      if (name.trim()) create(name.trim(), { ...work, columns: layoutFor(named) });
    },
    rename(id: string, name: string) {
      const v = views.find((x) => x.id === id && !x.builtin);
      if (v && name.trim()) void write(() => api.tableViewsPut(key, toSaved({ ...v, name: name.trim() }, raw(id))));
    },
    duplicate(id: string) {
      const v = views.find((x) => x.id === id);
      if (v) create(`${v.name} copy`.slice(0, 80), id === active.id ? { ...work, columns: layoutFor(named) } : v.layout); // the active view keeps its unsaved changes
    },
    remove(id: string) {
      void write(
        () => api.tableViewsDelete(key, id),
        () => id === activeId && (setActiveId((views[0] as View).id), show((views[0] as View).layout)),
      );
    },
    reset: () => show(layoutOf(active)),
  };
}
