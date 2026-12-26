// The rail's Clients list: every open client a row of its own, with a chevron that folds its pages under it. The
// chevron only folds; the name brings the client to the front where it was last. What is folded, the names given here,
// the pins and the order are the store's `clients` (clientsRules.ts), kept between runs by each client's place: none
// of it touches a tab, an edit, a connection or which client is in front.
import { Fragment, lazy, Suspense, useEffect, useId, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent } from "react";
import { ChevronRight, Database, Folder, FolderOpen, ListChecks, Map as MapIcon, Package, Pin, Server, Sparkles, Table2, TriangleAlert, type LucideIcon } from "lucide-react";
import type { ArchiveView } from "../lib/api";
import { errorMessage } from "../lib/api";
import { setupApi, useSetups } from "../lib/legacy/setupApi";
import { useActionAsk, usePageAsk, useRootAsk, useShownBeside, useShownRoots } from "../features/legacy/shownRoots";
import { unsavedTabs } from "../features/saveAll/documents";
import { useApp, type Tab } from "../stores/app";
import {
  SECTION_LABEL,
  afterFront,
  fold,
  foldAll,
  foldOthers,
  identityOf,
  isFolded,
  isPinned,
  leastHeight,
  marksOf,
  move,
  moveWhy,
  ordered,
  pin,
  rename,
  rowStep,
  profileChip,
  rowTitle,
  sectionsOf,
  shownName,
  step,
  MOST_NAME,
  TAGS,
  TAG_LABEL,
  clientMatches,
  group,
  groupOf,
  groupsOf,
  tag,
  tagOf,
  type Section,
} from "./clientsRules";
import type { ClientAct, ClientMenuAt } from "./ClientMenu";
import { cx } from "./ui/primitives";

const ClientMenu = lazy(() => import("./ClientMenu"));
const SECTION_ICON: Record<Section, LucideIcon> = { tables: Table2, folder: FolderOpen, server: Server, databases: Database, effects: Sparkles, maps: MapIcon, patches: Package, changes: ListChecks };
const ROW = "flex w-full shrink-0 items-center rounded-sm text-left text-sm";
/** How far the pointer goes with a client held before the client moves with it, in CSS pixels. */
const DRAG_START = 5;

interface Row {
  tab: Tab;
  archive: ArchiveView;
  id: number;
  identity: string;
}

/** The tab each client was last seen on, this run: its name in the list goes back there. */
const lastTab = new Map<number, string>();

/** The client a tab is of: its own tab, a table of it, a file of it. */
const clientOf = (tab: Tab | undefined, archives: Record<number, ArchiveView>): number | null => (tab?.archiveId !== undefined && archives[tab.archiveId] ? tab.archiveId : null);

/** A tab whose work would be lost asks; here it stays open instead, so one click answers no question for many clients. */
function closeOthers(keep: string): void {
  const { tabs, closeTab, toast } = useApp.getState();
  const say = (titles: string[]) => toast("warn", `Still open, with work that is not saved: ${titles.join(", ")}`);
  const held: string[] = [];
  let asking = true;
  // A refused auto-save answers only later, by itself.
  for (const t of tabs.filter((t) => t.kind === "archive" && t.key !== keep)) closeTab(t.key, false, false, (title) => void (asking ? held.push(title) : say([title])));
  asking = false;
  if (held.length) say(held);
}

/** A client's rows under its own: each shows its page, as the buttons above its tab do. */
function Pages({ row, unsaved }: { row: Row; unsaved: number }) {
  const { id, tab } = row;
  const shown = useApp((s) => s.activeTab === tab.key);
  const root = useShownRoots((r) => r[id] ?? "client");
  const beside = useShownBeside((b) => b[id]);
  const setup = useSetups((s) => s[id]);
  const go = (to: Section) => {
    const s = useApp.getState();
    if (to === "changes") {
      // Its first document with unsaved work comes to the front, with the drawer's list of what changed.
      s.activate(unsavedTabs(s).find((t) => t.archiveId === id)?.key ?? tab.key);
      return void s.setDrawer({ open: true, tab: "changes" });
    }
    s.activate(tab.key);
    if (to === "server" || to === "databases") useRootAsk.setState({ asked: { id, root: to } });
    else if (to === "patches") useActionAsk.setState({ asked: { id, action: "patch" } });
    else usePageAsk.setState({ asked: { id, to } });
  };
  const said: Partial<Record<Section, string>> = {
    server: !setup ? undefined : setup.server ? setup.server.name : "none",
    databases: !setup ? undefined : setup.connections.length ? String(setup.connections.length) : "none",
    changes: String(unsaved),
  };
  return sectionsOf({ client: !!row.archive.client, unsaved }).map((to) => {
    const Icon = SECTION_ICON[to];
    const on = shown && (to === "server" || to === "databases" ? root === to : root === "client" && beside === to);
    return (
      <button
        type="button"
        key={to}
        data-row
        aria-current={on ? "page" : undefined}
        data-label={`${SECTION_LABEL[to]} of ${row.tab.title}`}
        className={cx("nav-row h-7 gap-2 border border-transparent px-2 font-normal", ROW, on ? "bg-bg-3 text-text-0" : "text-text-2 hover:bg-bg-3 hover:text-text-0")}
        onClick={() => go(to)}
      >
        <Icon size={14} strokeWidth={1.75} className={cx("shrink-0", on && "text-gold")} />
        <span className="min-w-0 flex-1 truncate">{SECTION_LABEL[to]}</span>
        {said[to] !== undefined && <span className={cx("shrink-0 text-2xs", to === "changes" ? "text-gold" : "text-text-3")}>{said[to]}</span>}
      </button>
    );
  });
}

interface RowProps {
  row: Row;
  front: boolean;
  wide: boolean;
  /** What of the client is being typed or chosen in its own row: its name here, its group, its colour tag. */
  editing: Editing | null;
  /** The groups in use, offered while a group is typed. */
  groups: readonly string[];
  drop: "before" | "after" | undefined;
  onMenu: (at: ClientMenuAt) => void;
  /** What was typed or chosen; null: left as it was (Escape). For a tag: its name, or "" for none. */
  /** `value` null: left as it was. `back`: the keyboard goes back to the client's name (a key ended it); false when
   *  the keyboard or the pointer went elsewhere by itself, where it stays. */
  onEdited: (what: Editing, value: string | null, back: boolean) => void;
  onHeld: (e: PointerEvent<HTMLButtonElement>, identity: string) => void;
}

type Editing = "name" | "group" | "tag";

function ClientRow({ row, front, wide, editing, groups, drop, onMenu, onEdited, onHeld }: RowProps) {
  const { id, identity, tab, archive } = row;
  const kept = useApp((s) => s.clients);
  const unsaved = useApp((s) => unsavedTabs(s).filter((t) => t.archiveId === id).length);
  const setup = useSetups((s) => s[id]);
  const pagesId = useId();
  // A box ended by a key is ended once: the loss of the keyboard that follows says nothing more.
  const ended = useRef(false);
  const facts = archive.client;
  const pages = !!facts;
  // The collapsed rail has no room for a chevron: it shows the pages of the client in front, as it did.
  const open = pages && (wide ? !isFolded(kept, identity) : front);
  const name = shownName(kept, identity, tab.title);
  const pinned = isPinned(kept, identity);
  const marks = marksOf({ unsaved, profile: !facts || !!facts.profile, cutOff: facts?.cutOff.length ?? 0, setup });
  const connected = setup?.connections.filter((c) => c.state !== "offline").length ?? 0;
  // Its format profile, as the design's row carries it; the tooltip says it in full.
  const chip = profileChip(facts?.profile?.name);
  const tagged = tagOf(kept, identity);
  const inGroup = groupOf(kept, identity);
  const title = rowTitle(name, archive.path, facts ? (facts.profile?.name ?? null) : "Archive", marks, pinned, { tag: tagged, group: inGroup });
  const groupsId = useId();
  const toggle = () => {
    const s = useApp.getState();
    s.setClients(fold(s.clients, identity, !isFolded(s.clients, identity)));
  };
  const activate = () => {
    const s = useApp.getState();
    // From another client: where this one was last. Already in front: its own page.
    const last = lastTab.get(id);
    if (!front && last && s.tabs.some((t) => t.key === last)) return s.activate(last);
    s.activate(tab.key);
    if (front && pages) usePageAsk.setState({ asked: { id, to: null } });
  };
  const menu = (e: MouseEvent<HTMLElement>) => {
    e.preventDefault();
    onMenu({ identity, x: e.clientX, y: e.clientY, from: e.currentTarget.querySelector<HTMLElement>("[data-client-name]") });
  };
  return (
    <div role="group" aria-label={name} data-client={identity} data-drop={drop} className="client-group relative">
      <div data-front={front ? "" : undefined} className="client-row relative flex items-center" onContextMenu={menu}>
        {wide &&
          (pages ? (
            <button
              type="button"
              data-client-fold
              aria-expanded={open}
              aria-controls={pagesId}
              aria-label={`${open ? "Collapse" : "Expand"} ${name}`}
              title={open ? "Collapse" : "Expand"}
              onClick={() => toggle()}
              className="client-chevron flex h-7 w-6 shrink-0 items-center justify-center rounded-xs text-text-3 hover:bg-bg-3 hover:text-text-0"
            >
              <ChevronRight size={13} strokeWidth={2} className={cx(open && "rotate-90")} />
            </button>
          ) : (
            <span className="w-6 shrink-0" />
          ))}
        {editing === "name" || editing === "group" ? (
          <>
            <input
              autoFocus
              defaultValue={editing === "name" ? name : (inGroup ?? "")}
              maxLength={MOST_NAME}
              list={editing === "group" ? groupsId : undefined}
              placeholder={editing === "group" ? "Group name; empty for none" : undefined}
              aria-label={editing === "name" ? `Display name of ${tab.title}` : `Group of ${name}: a name, or empty for none`}
              className="h-7 min-w-0 flex-1 rounded-xs border border-gold bg-bg-0 px-1.5 text-sm text-text-0 outline-none"
              onFocus={(e) => ((ended.current = false), e.currentTarget.select())}
              onBlur={(e) => !ended.current && onEdited(editing, e.currentTarget.value, false)}
              onKeyDown={(e) => {
                e.stopPropagation();
                // A name being composed (an IME's candidate) is not ended by its Enter or its Escape.
                if (e.nativeEvent.isComposing || (e.key !== "Enter" && e.key !== "Escape")) return;
                ended.current = true;
                onEdited(editing, e.key === "Enter" ? e.currentTarget.value : null, true);
              }}
            />
            {editing === "group" && <datalist id={groupsId}>{groups.map((g) => <option key={g} value={g} />)}</datalist>}
          </>
        ) : editing === "tag" ? (
          // The tags by name, each with its colour beside it; the one it has is marked. Escape leaves it as it was.
          <div
            role="radiogroup"
            aria-label={`Colour tag of ${name}`}
            className="flex h-7 min-w-0 flex-1 items-center gap-0.5 px-1"
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Escape") return ((ended.current = true), onEdited("tag", null, true));
              const all = [...e.currentTarget.querySelectorAll<HTMLElement>("[role=radio]")];
              const at = all.indexOf(document.activeElement as HTMLElement);
              const to = e.key === "ArrowRight" || e.key === "ArrowDown" ? at + 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? at - 1 : -2;
              if (to !== -2) (e.preventDefault(), all[(to + all.length) % all.length]?.focus());
            }}
            onFocus={() => (ended.current = false)}
            onBlur={(e) => !ended.current && !e.currentTarget.contains(e.relatedTarget) && onEdited("tag", null, false)}
          >
            {([null, ...TAGS] as const).map((t) => (
              <button
                key={t ?? "none"}
                type="button"
                role="radio"
                aria-checked={tagged === t}
                autoFocus={tagged === t}
                tabIndex={tagged === t ? 0 : -1}
                aria-label={t ? TAG_LABEL[t] : "No tag"}
                title={t ? TAG_LABEL[t] : "No tag"}
                onClick={() => ((ended.current = true), onEdited("tag", t ?? "", true))}
                className={cx("flex h-6 w-6 shrink-0 items-center justify-center rounded-xs border hover:bg-bg-3", tagged === t ? "border-gold" : "border-transparent")}
              >
                {t ? <span className="client-tag" data-tag={t} /> : <span className="text-2xs text-text-2">–</span>}
              </button>
            ))}
          </div>
        ) : (
          <button
            type="button"
            data-client-name
            data-row
            data-label={name}
            title={title}
            aria-current={front ? "true" : undefined}
            onClick={activate}
            onPointerDown={(e) => onHeld(e, identity)}
            className={cx("client-name h-7 min-w-0 flex-1 gap-2 px-1.5", ROW, front ? "text-text-0" : "text-text-1 hover:bg-bg-3 hover:text-text-0")}
          >
            <Folder size={15} strokeWidth={1.75} className="shrink-0" />
            <span className="min-w-0 flex-1 truncate">{name}</span>
            {chip && wide && <span className="client-chip" aria-hidden>{chip}</span>}
            <span className="client-marks flex shrink-0 items-center gap-1">
              {tagged && <span role="img" aria-label={`Tag: ${TAG_LABEL[tagged]}`} className="client-tag" data-tag={tagged} />}
              {pinned && <Pin size={11} aria-label="Pinned" className="text-text-3" />}
              {connected > 0 && !marks.writing && <Database size={11} aria-label={`${connected} database connection${connected === 1 ? "" : "s"} open`} className="text-ok" />}
              {marks.warnings.length > 0 && <TriangleAlert size={12} aria-label={marks.warnings.join(". ")} className={marks.writing ? "text-err" : "text-warn"} />}
              {unsaved > 0 && <span role="img" aria-label={`${unsaved} unsaved`} className="h-1.5 w-1.5 shrink-0 rounded-full bg-gold" />}
            </span>
          </button>
        )}
      </div>
      {pages && (
        <div id={pagesId} data-open={open} inert={!open} className="client-pages">
          <div className="client-guide flex flex-col gap-px">
            <Pages row={row} unsaved={unsaved} />
          </div>
        </div>
      )}
    </div>
  );
}

/** The open clients, each with its pages; the list scrolls by itself between the rail's own rows. */
export function ClientList({ wide }: { wide: boolean }) {
  const tabs = useApp((s) => s.tabs);
  const archives = useApp((s) => s.archives);
  const kept = useApp((s) => s.clients);
  const active = useApp((s) => s.activeTab);
  const [menu, setMenu] = useState<ClientMenuAt | null>(null);
  const [editing, setEditing] = useState<{ identity: string; what: Editing } | null>(null);
  // What is typed above the list: it hides the clients it does not ask for, and changes nothing of them.
  const [asked, setAsked] = useState("");
  // A client opened while the list is narrowed is seen: the box is emptied, so what was just opened is never missing.
  const open = useApp((s) => s.tabs.filter((t) => t.kind === "archive").length);
  const [was, setWas] = useState(open);
  if (open !== was) {
    setWas(open);
    if (open > was) setAsked("");
  }
  const [drop, setDrop] = useState<{ identity: string; after: boolean } | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const held = useRef<{ identity: string; y: number; moving: boolean } | null>(null);
  const moved = useRef(false);

  const rows: Row[] = ordered(
    kept,
    tabs.flatMap((tab) => {
      const archive = tab.kind === "archive" && tab.archiveId !== undefined ? archives[tab.archiveId] : undefined;
      return archive ? [{ tab, archive, id: archive.id, identity: identityOf(archive) }] : [];
    }),
  );
  const shown = rows.map((r) => r.identity);
  const frontId = clientOf(tabs.find((t) => t.key === active), archives);
  const front = rows.find((r) => r.id === frontId)?.identity ?? null;

  // Where each client was last, for its name; and with the automatic collapse on, the others fold when the front changes.
  useEffect(() => {
    if (frontId !== null) lastTab.set(frontId, active);
  }, [active, frontId]);
  useEffect(() => {
    const s = useApp.getState();
    const next = afterFront(s.clients, shown, front);
    if (next !== s.clients && next.folded.join("\n") !== s.clients.folded.join("\n")) s.setClients(next);
  }, [front, kept.auto]); // eslint-disable-line react-hooks/exhaustive-deps

  // The client that comes to the front is in sight in the list, and stays in sight when the list's room changes.
  useEffect(() => {
    const el = list.current;
    if (front === null || !el) return;
    const show = () => el.querySelector(`[data-client="${CSS.escape(front)}"] .client-row`)?.scrollIntoView({ block: "nearest" });
    show();
    const watch = new ResizeObserver(show);
    watch.observe(el);
    return () => watch.disconnect();
  }, [front]);

  if (!rows.length) return null;
  // The box that narrows the list is of the wide rail: with the rail collapsed, where it has no room, nothing is hidden by it.
  const query = wide ? asked.trim() : "";
  const listed = query
    ? rows.filter((r) => clientMatches(query, { name: shownName(kept, r.identity, r.tab.title), own: r.tab.title, path: r.archive.path, profile: r.archive.client?.profile?.name ?? null, tag: tagOf(kept, r.identity), group: groupOf(kept, r.identity) }))
    : rows;
  // The clients on screen: one place up or down is a place among these, so a move is always seen.
  const among = listed.map((r) => r.identity);
  const set = (next: typeof kept) => next !== kept && useApp.getState().setClients(next);
  const rowOf = (identity: string) => rows.find((r) => r.identity === identity);
  const focusName = (identity: string) => requestAnimationFrame(() => list.current?.querySelector<HTMLElement>(`[data-client="${CSS.escape(identity)}"] [data-client-name]`)?.focus());

  const act = (a: ClientAct, identity: string) => {
    const row = rowOf(identity);
    if (!row) return;
    const s = useApp.getState();
    if (a === "fold") set(fold(kept, identity, !isFolded(kept, identity)));
    else if (a === "others") set(foldOthers(kept, identity, shown));
    else if (a === "unfoldAll") set(foldAll(kept, shown, false));
    else if (a === "foldAll") set(foldAll(kept, shown, true));
    else if (a === "rename") setEditing({ identity, what: "name" });
    else if (a === "group") setEditing({ identity, what: "group" });
    else if (a === "tag") setEditing({ identity, what: "tag" });
    else if (a === "pin") set(pin(kept, identity, !isPinned(kept, identity)));
    else if (a === "up" || a === "down") (set(step(kept, shown, identity, a === "up" ? -1 : 1, among)), focusName(identity));
    else if (a === "reveal") void setupApi.showFolder(row.id).catch((e: unknown) => s.toast("error", `The folder was not shown: ${errorMessage(e)}`));
    else if (a === "copy")
      void navigator.clipboard.writeText(row.archive.path).then(
        () => s.toast("ok", `Copied: ${row.archive.path}`),
        () => s.toast("error", `The path was not copied: ${row.archive.path}`, "message"),
      );
    else if (a === "compare") (s.activate(row.tab.key), useActionAsk.setState({ asked: { id: row.id, action: "compare" } }));
    else if (a === "auto") set({ ...kept, auto: !kept.auto });
    // Closing is the tab's own: it asks about work that is not saved.
    else if (a === "close") useApp.getState().closeTab(row.tab.key);
    else closeOthers(row.tab.key);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const at = (e.target as HTMLElement).closest<HTMLElement>("[data-row]");
    const group = at?.closest<HTMLElement>("[data-client]");
    const identity = group?.dataset.client;
    if (!at || !group || !identity) return;
    const client = at.dataset.clientName !== undefined;
    const todo = rowStep(e, { client, open: !isFolded(kept, identity) && !!rowOf(identity)?.archive.client });
    if (!todo) return;
    e.preventDefault();
    const all = [...(list.current?.querySelectorAll<HTMLElement>("[data-row]") ?? [])].filter((el) => !el.closest("[inert]"));
    const to = (i: number) => all[Math.max(0, Math.min(i, all.length - 1))]?.focus();
    if (todo === "next") to(all.indexOf(at) + 1);
    else if (todo === "prev") to(all.indexOf(at) - 1);
    else if (todo === "first") to(0);
    else if (todo === "last") to(all.length - 1);
    else if (todo === "unfold") set(fold(kept, identity, false));
    else if (todo === "fold") set(fold(kept, identity, true));
    else if (todo === "child") group.querySelector<HTMLElement>(".client-pages [data-row]")?.focus();
    else if (todo === "parent") group.querySelector<HTMLElement>("[data-client-name]")?.focus();
    else if (todo === "rename") setEditing({ identity, what: "name" });
    else act(todo, identity);
  };

  // A client held and carried over another takes its place: by the pointer, so it works whatever the window does with
  // dropped files. A press that never moved stays a click.
  const onHeld = (e: PointerEvent<HTMLButtonElement>, identity: string) => {
    if (e.button !== 0 || !wide) return;
    held.current = { identity, y: e.clientY, moving: false };
    moved.current = false;
  };
  const target = (e: PointerEvent<HTMLDivElement>, carried: string) => {
    const over = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-client]");
    const identity = over?.dataset.client;
    if (!over || !identity || moveWhy(kept, carried, identity)) return null;
    const box = over.querySelector(".client-row")?.getBoundingClientRect() ?? over.getBoundingClientRect();
    return { identity, after: e.clientY > (box.top + box.bottom) / 2 };
  };
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const h = held.current;
    if (!h) return;
    if (!h.moving) {
      // Let go outside the list before it moved: nothing is held any more, and a later pass over the list carries nothing.
      if (!(e.buttons & 1)) return void (held.current = null);
      if (Math.abs(e.clientY - h.y) < DRAG_START) return;
      h.moving = true;
      e.currentTarget.setPointerCapture(e.pointerId);
    }
    const to = target(e, h.identity);
    setDrop((was) => (was?.identity === to?.identity && was?.after === to?.after ? was : to));
  };
  const onPointerUp = (e: PointerEvent<HTMLDivElement>) => {
    const h = held.current;
    held.current = null;
    if (!h?.moving) return;
    // Only the click this very release makes is not a press of a row: a carry that ends in no click swallows none later.
    moved.current = true;
    setTimeout(() => (moved.current = false));
    const to = target(e, h.identity);
    setDrop(null);
    if (to) set(move(kept, shown, h.identity, to.identity, to.after));
  };

  const menuRow = menu ? rowOf(menu.identity) : undefined;
  // The clients it may stand beside: the pinned ones, or those of its group (clientsRules.ts `moveWhy`).
  const peers = menuRow ? among.filter((x) => x === menuRow.identity || !moveWhy(kept, menuRow.identity, x)) : [];
  const inUse = groupsOf(kept, shown);
  // Its own name's rows, then each unfolded client's pages: what the list would need to show all of itself.
  const count = rows.reduce((n, r) => n + 1 + (r.archive.client && !isFolded(kept, r.identity) ? sectionsOf({ client: true, unsaved: 0 }).length : 0), 0);
  return (
    <>
      <h2 className="nav-heading shrink-0">Clients{rows.length > 1 && <span className="tabular font-medium tracking-normal text-text-2">{query ? `${listed.length} of ${rows.length}` : rows.length}</span>}</h2>
      {/* With several clients open, a box that narrows the list by name, path, profile, tag or group. */}
      {wide && (rows.length > 1 || query !== "") && (
        <input
          type="search"
          value={asked}
          onChange={(e) => setAsked(e.target.value)}
          onKeyDown={(e) => e.key === "Escape" && asked !== "" && (e.stopPropagation(), setAsked(""))}
          placeholder="Filter clients"
          aria-label="Filter the open clients by name, path, profile, tag or group"
          className="client-filter mb-1 h-7 w-full shrink-0 rounded-xs border border-line bg-bg-0 px-2 text-xs text-text-0 placeholder:text-text-3"
        />
      )}
      <div
        ref={list}
        role="group"
        aria-label="Open clients"
        data-moving={drop ? "" : undefined}
        style={{ minHeight: leastHeight(count) }}
        className="client-list -mx-1 flex min-h-0 shrink flex-col gap-px overflow-y-auto px-1"
        onKeyDown={onKeyDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={() => ((held.current = null), setDrop(null))}
        // The click that ends a carry activates nothing.
        onClickCapture={(e) => moved.current && ((moved.current = false), e.stopPropagation(), e.preventDefault())}
      >
        {listed.length === 0 && <p role="status" className="px-2 py-1.5 text-xs text-text-2">No open client is called that, or has that path, profile, tag or group.</p>}
        {listed.map((row, i) => {
          // A heading where a group begins, below the pinned clients and those in no group.
          const heads = wide && !isPinned(kept, row.identity) ? groupOf(kept, row.identity) : null;
          const before = listed[i - 1];
          const starts = heads !== null && (!before || isPinned(kept, before.identity) || groupOf(kept, before.identity) !== heads);
          return (
            <Fragment key={row.identity}>
              {starts && (
                <h3 className="client-group-name mt-1 flex h-6 shrink-0 items-center gap-1.5 px-2 text-2xs font-semibold tracking-wide text-text-3 uppercase">
                  <span className="min-w-0 truncate">{heads}</span>
                  <span className="tabular font-medium tracking-normal">{listed.filter((r) => !isPinned(kept, r.identity) && groupOf(kept, r.identity) === heads).length}</span>
                </h3>
              )}
              <ClientRow
                row={row}
                front={row.identity === front}
                wide={wide}
                editing={editing?.identity === row.identity ? editing.what : null}
                groups={inUse}
                drop={drop?.identity === row.identity ? (drop.after ? "after" : "before") : undefined}
                onMenu={setMenu}
                onEdited={(what, value, back) => {
                  setEditing(null);
                  if (value !== null) {
                    if (what === "name") set(rename(kept, row.identity, value === row.tab.title ? "" : value));
                    else if (what === "group") set(group(kept, row.identity, value));
                    else set(tag(kept, row.identity, TAGS.find((t) => t === value) ?? null));
                  }
                  if (back) focusName(row.identity);
                }}
                onHeld={onHeld}
              />
            </Fragment>
          );
        })}
      </div>
      {menu && menuRow && (
        <Suspense fallback={null}>
          <ClientMenu
            key={`${menu.identity} ${menu.x} ${menu.y}`}
            at={menu}
            name={shownName(kept, menuRow.identity, menuRow.tab.title)}
            facts={{
              open: !isFolded(kept, menuRow.identity),
              pages: !!menuRow.archive.client,
              pinned: isPinned(kept, menuRow.identity),
              clients: rows.length,
              up: peers.indexOf(menuRow.identity) > 0,
              down: peers.indexOf(menuRow.identity) < peers.length - 1,
              auto: kept.auto,
              tag: tagOf(kept, menuRow.identity),
              group: groupOf(kept, menuRow.identity),
            }}
            onAct={(a) => act(a, menu.identity)}
            onClose={() => setMenu(null)}
          />
        </Suspense>
      )}
    </>
  );
}
