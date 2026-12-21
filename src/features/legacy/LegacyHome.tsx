// The legacy main view: an old client's tab as one tree of three roots, each with its own menu (a
// right-click, the Menu key or its "…" button). Client: the client, its files in a tree. Server: the old server's
// Data folder linked to it. Databases: the connections and their state. The server folder and the connections are the
// client's setup, kept in its place, so they come back when it opens again, from Recent too. No project is needed.
// Loads in its own chunk, with the setup's commands: a drop on the window reaches them through it.
import { Suspense, useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { Columns2, Database, HardDrive, MoreHorizontal, Server, type LucideIcon } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import type { ClientFacts } from "../../lib/legacy/openApi";
import { droppedTables } from "../../lib/droppedTables";
import { leftOutText } from "../../lib/folderText";
import { setupApi, useSetups, type Setup } from "../../lib/legacy/setupApi";
import { useChanges, useEditAsk } from "../../lib/legacy/editApi";
import { FORMS, useApp } from "../../stores/app";
import { Badge, Button, cx, EmptyState, IconButton } from "../../components/ui/primitives";
import { Banner } from "../../components/ui/Banner";
import ClientTree, { HELD } from "./ClientTree";
import ClientTables from "./ClientTables";
import { openClient } from "./actions";
import { openLegacyFile, openPair } from "./openFile";
import { PAIRS } from "./pairs";
import { ApplyPatches, BuildDialog, ClientCheck, ClientFolder, CompareClients, EffectWorkspace, ExtractDialog, LegacyMaps, LinkCheck, MakePatch, ServerTree } from "./route";
import { patchDialog, type PatchDialog } from "./patch";
import type { BuildKind } from "./build";
import { RootButtons, RootMenu } from "./RootMenus";
import { firstBeside, newCutOff, useActionAsk, usePageAsk, useRootAsk, useShownBeside, useShownRoots, type Beside } from "./shownRoots";
import { DbConnect, DbTables } from "./route";
import { chooseTitle, connectionText, DATABASES_NOTE, linkedText, rootItems, serverDrop, serverLeaf, STATE_LABEL, type Root, type RootAction, type RootItem } from "./setup";

const ROOTS: { root: Root; label: string; icon: LucideIcon }[] = [
  { root: "client", label: "Client", icon: HardDrive },
  { root: "server", label: "Server", icon: Server },
  { root: "databases", label: "Databases", icon: Database },
];
const ALL = { files: [], folders: [] };
const SERVER_NOTE =
  "Its place is kept with the client. Its maps open in the Server maps editor, its tables through the built-in layout, its settings and scripts in the text editor, anything else in hex. A save writes the file in place, the old one kept in the client's place first; the server reads these files at its start.";

/** The client views whose Client root is the root on screen: a drop there imports into the open folder. */
const clientRoots = new Set<number>();
/** The client views whose Server root is the root on screen: a dropped folder links only then. Read by the drop,
 *  which loads this chunk for it (actions.ts). */
const serverDrops = new Set<number>();

/** Links `path` to the client open as `id` by `call` (Choose or a drop): only the client's setup changes; nothing is
 *  read from the folder or written into it. The words name the folder it replaced (`before`: the setup Choose read; a
 *  drop replaces none). */
async function link(id: number, path: string, call: () => Promise<Setup>, before?: Setup): Promise<void> {
  const { toast } = useApp.getState();
  try {
    useSetups.setState({ [id]: await call() });
    toast("info", linkedText(path, before));
  } catch (e) {
    toast("error", `${path} was not linked: ${errorMessage(e)}`, "message");
  }
}

/** Choose: the old server's Data folder asked for replaces the one linked to the client open as `id`, there or not; its
 *  picker names the one it replaces, as the setup is read now, not as the view last read it. A setup that
 *  cannot be read is refused before the picker, as the backend would refuse it after. */
async function chooseServer(id: number): Promise<void> {
  let before: Setup;
  try {
    before = await setupApi.get(id);
  } catch (e) {
    useApp.getState().toast("error", `The client's setup could not be read, so no folder was chosen: ${errorMessage(e)}`, "message");
    return;
  }
  useSetups.setState({ [id]: before });
  const picked = await api.pickFolder(chooseTitle(before));
  if (picked) await link(id, picked, () => setupApi.chooseServer(id, picked), before);
}

/** Unlinks the server folder of the client open as `id`; the folder itself is not touched. */
async function unlinkServer(id: number): Promise<void> {
  const { toast } = useApp.getState();
  try {
    useSetups.setState({ [id]: await setupApi.unlinkServer(id) });
    toast("info", "The server folder is unlinked from this client; its files are as they were");
  } catch (e) {
    toast("error", `The server folder was not unlinked: ${errorMessage(e)}`, "message");
  }
}

/** Disconnect: closes the open connections of the client open as `id`; they stay in its setup. */
async function disconnect(id: number): Promise<void> {
  const { toast } = useApp.getState();
  try {
    useSetups.setState({ [id]: await setupApi.disconnect(id) });
    toast("info", "This client's database connections are closed");
  } catch (e) {
    toast("error", `The connections were not closed: ${errorMessage(e)}`, "message");
  }
}

/** A drop on the view of the client open as `id`, its clients taken out (`serverDrop`): a folder dropped while its
 *  Server root is shown fills it when it is empty, and never replaces (`legacy_setup_drop`). Gives what opens as before. */
export async function dropOnClient(id: number, paths: string[]): Promise<string[]> {
  const onServer = serverDrops.has(id);
  // On the Client root, what is dropped goes into the open folder after one question (table files can
  // still open as tables there).
  if (!onServer && clientRoots.has(id) && paths.length) {
    useEditAsk.setState({ asked: { id, action: "drop", paths } });
    return [];
  }
  const { link: folder, open, note } = serverDrop(paths, droppedTables(paths).tables, onServer);
  if (note) useApp.getState().toast("warn", note);
  if (folder !== null) await link(id, folder, () => setupApi.dropServer(id, folder));
  return open;
}

function Leaf({ title, err, active, onClick, children }: { title: string; active?: boolean; err?: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button type="button" title={title} onClick={onClick} aria-current={active ? "page" : undefined} className={cx("min-w-0 truncate rounded-xs px-2.5 py-1.5 text-xs font-medium transition-colors", active ? "bg-bg-3 text-text-0" : err ? "text-err" : "text-text-2 hover:bg-bg-3 hover:text-text-0")}>
      {children}
    </button>
  );
}

/** Where each kept page was scrolled (`Page` `keep`), for this run: a table opened from it and its tab left come back there. */
const SCROLLS = new Map<string, number>();
/** How long a kept page goes on scrolling back as what it holds is read. */
const RESTORE_MS = 2000;

/** A root's page: its name, its items as buttons, then what it holds. `keep`: scrolled back to where it was, under that name. */
function Page({ title, items, onRun, keep, children }: { title: string; items: RootItem[]; onRun: (a: RootAction) => void; keep?: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  // While it climbs back, the places passed are not where the user left it: they are not kept.
  const restoring = useRef(false);
  useEffect(() => {
    const el = box.current, want = keep === undefined ? undefined : SCROLLS.get(keep);
    if (!el || !want) return;
    restoring.current = true;
    // What it holds is read after it opens: scrolled again as it grows, until there or until the user scrolls.
    // The wait counts from the last growth: a client whose tables take a while to read is still scrolled back.
    let late = 0;
    const stop = () => (grow.disconnect(), clearTimeout(late), (restoring.current = false));
    const grow = new ResizeObserver(() => {
      el.scrollTop = want;
      clearTimeout(late);
      late = window.setTimeout(stop, RESTORE_MS);
      if (Math.abs(el.scrollTop - want) < 2) stop();
    });
    grow.observe(el.firstElementChild ?? el);
    late = window.setTimeout(stop, RESTORE_MS);
    el.addEventListener("wheel", stop, { once: true });
    el.addEventListener("pointerdown", stop, { once: true });
    window.addEventListener("keydown", stop, { once: true });
    return () => {
      stop();
      el.removeEventListener("wheel", stop);
      el.removeEventListener("pointerdown", stop);
      window.removeEventListener("keydown", stop);
    };
  }, [keep]);
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex flex-wrap items-center gap-2 border-b border-line px-5 py-3">
        <h2 className="mr-auto text-[18px] font-semibold tracking-tight text-text-0">{title}</h2>
        <RootButtons items={items} onRun={onRun} />
      </div>
      {/* A kept page's wrapper grows with what it holds (the observer above sees it) and fills the box at least: flexed,
          its height is definite, so `h-full` children (ClientFolder's list, EmptyState) still fill it. Other pages hold
          their children as before: ServerPage's tree scrolls inside the page's height. */}
      {keep === undefined ? (
        <div className="min-h-0 flex-1 overflow-y-auto p-4">{children}</div>
      ) : (
        <div ref={box} onScroll={(e) => restoring.current || SCROLLS.set(keep, e.currentTarget.scrollTop)} className="flex min-h-0 flex-1 flex-col overflow-y-auto p-4">
          <div className="shrink-0 grow">{children}</div>
        </div>
      )}
    </div>
  );
}

function ServerPage({ archiveId, setup, error }: { archiveId: number; setup: Setup | undefined; error: string | null }) {
  if (error) return <Banner tone="err" title="The client's setup could not be read">{error}</Banner>;
  if (!setup) return <p className="text-xs text-text-2">Reading the client's setup…</p>;
  const s = setup.server;
  if (!s)
    return (
      <EmptyState icon={Server} title="No server folder linked">
        Choose a copy of the old server's Data folder, or drop it on this window. {SERVER_NOTE}
      </EmptyState>
    );
  return (
    <div className="flex h-full flex-col gap-3">
      <div className="min-w-0">
        <div className="text-2xs text-text-3">Data folder</div>
        <div className="truncate font-mono text-xs text-text-0" data-selectable title={s.path}>
          {s.path}
        </div>
      </div>
      {s.gone && (
        <Banner tone="err" title="The server folder cannot be found">
          {s.gone}. Choose it again where it is now, or unlink it.
        </Banner>
      )}
      <p className="max-w-[720px] text-xs text-text-2">{SERVER_NOTE}</p>
      {/* The client's tables beside this folder's copies, value by value. */}
      {!s.gone && (
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-2xs text-text-3">Side by side with the client</span>
          {PAIRS.map((p) => (
            <Button key={p.kind} icon={Columns2} onClick={() => openPair(archiveId, p.kind)} title={`The client's ${p.client} and this folder's ${p.server}, value by value`}>
              {p.server}
            </Button>
          ))}
        </div>
      )}
      {/* The folder's files, nothing above it. */}
      {!s.gone && (
        <Suspense fallback={null}>
          <ServerTree key={s.path} archiveId={archiveId} />
        </Suspense>
      )}
    </div>
  );
}

function DatabasesPage({ archiveId, setup, error }: { archiveId: number; setup: Setup | undefined; error: string | null }) {
  if (error) return <Banner tone="err" title="The client's setup could not be read">{error}</Banner>;
  if (!setup) return <p className="text-xs text-text-2">Reading the client's setup…</p>;
  if (!setup.connections.length)
    return (
      <EmptyState icon={Database} title="No database connections">
        Choose Add… to open a copy of PS_GameDefs in SQL Server, PostgreSQL or SQLite. {DATABASES_NOTE}.
      </EmptyState>
    );
  return (
    <div className="flex flex-col gap-3">
      <ul className="flex max-w-[720px] flex-col">
        {setup.connections.map((c, i) => (
          <li key={i} className="flex items-center gap-3 border-b border-line py-2 text-xs last:border-b-0">
            <Database size={14} className="shrink-0 text-gold" />
            <span className="min-w-0 flex-1 truncate font-mono text-text-0" title={connectionText(c)}>{connectionText(c)}</span>
            <Badge>{STATE_LABEL[c.state]}</Badge>
          </li>
        ))}
      </ul>
      <p className="max-w-[720px] text-xs text-text-2">{DATABASES_NOTE}.</p>
      {/* An open connection's tables, read only, and its Writing switch. */}
      <Suspense fallback={null}>
        <DbTables archiveId={archiveId} />
      </Suspense>
    </div>
  );
}

/** What the client's files page says of it, on Tables too, which opens first: whose files these are, those left out,
 *  what other tools may do meanwhile, and unsaved changes. */
function FilesNotes({ archiveId, client, onShow }: { archiveId: number; client: ClientFacts; onShow: () => void }) {
  const { note } = client, more = [client.baseTaken, leftOutText(client)].filter(Boolean);
  const changes = useChanges((s) => s[archiveId]);
  const n = changes?.rows.length ?? 0;
  const waits = !!changes && (n > 0 || !!changes.refused || changes.leftovers.length > 0);
  if (!note && !waits && !more.length && client.folder) return null;
  return (
    <div className="mb-4 flex max-w-6xl flex-wrap items-center gap-x-3 gap-y-2 text-xs text-warn">
      {note && <p className="w-full">{note}</p>}
      {more.map((text) => <p key={text} className="w-full break-words text-text-2">{text}</p>)}
      {!client.folder && (
        <details className="w-full text-text-2">
          <summary className="cursor-pointer hover:text-text-0">Do you also use the Shaiya Data File Tools? Read this first</summary>
          <p className="mt-1.5 max-w-[100ch]">{HELD}</p>
        </details>
      )}
      {waits && (
        <>
          <span role="status">{n ? `${n} unsaved change${n === 1 ? "" : "s"} to this client's files` : "The change list of this client needs a look"}</span>
          <Button onClick={onShow}>Show in the files</Button>
        </>
      )}
    </div>
  );
}

export default function LegacyHome({ archiveId }: { archiveId: number }) {
  const client = useApp((s) => s.archives[archiveId]?.client);
  const path = useApp((s) => s.archives[archiveId]?.path ?? "");
  const setup = useSetups((s) => s[archiveId]);
  const [root, setRoot] = useState<Root>(() => useShownRoots.getState()[archiveId] ?? "client");
  // The Client root shows the files beside data.sah ("Client folder") in place of the tree,
  // or the client's tables ("Tables"), which a client opens on.
  const [beside, setBeside] = useState<Beside>(() => firstBeside(archiveId, client?.cutOff.length ?? 0));
  useEffect(() => useShownBeside.setState({ [archiveId]: beside }), [archiveId, beside]);
  const cutOff = client?.cutOff, looked = useRef(cutOff);
  useEffect(() => {
    if (newCutOff(looked.current, cutOff)) setBeside(null);
    looked.current = cutOff;
  }, [cutOff]);
  // The side pages have no selection in the archive tree to inspect.
  useEffect(() => {
    if (beside) useApp.getState().setInspector(null);
  }, [beside]);
  // An import, a drop or a save asks the tree, whose dialog shows only with it: the view beside it gives way.
  const asked = useEditAsk((s) => s.asked?.id === archiveId);
  useEffect(() => void (asked && setBeside(null)), [asked]);
  const [menu, setMenu] = useState<{ root: Root; from: HTMLElement; x: number; y: number } | null>(null);
  const [extracting, setExtracting] = useState(false);
  const [building, setBuilding] = useState<BuildKind | null>(null);
  const [patching, setPatching] = useState<PatchDialog | null>(null);
  const [checking, setChecking] = useState<"client" | "links" | "files" | "rules" | "compare" | null>(null);
  const [db, setDb] = useState<"add" | "connect" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const tree = useRef<HTMLDivElement>(null);

  useEffect(() => useShownRoots.setState({ [archiveId]: root }), [archiveId, root]);
  // A setup linked or unlinked after a failed read is read: the read's error goes.
  useEffect(() => setError(null), [setup]);
  // A dropped folder links only while the Server root is the root on screen (the drop reads this).
  useEffect(() => {
    if (root !== "server") return;
    serverDrops.add(archiveId);
    return () => void serverDrops.delete(archiveId);
  }, [archiveId, root]);
  useEffect(() => {
    if (root !== "client") return;
    clientRoots.add(archiveId);
    return () => void clientRoots.delete(archiveId);
  }, [archiveId, root]);
  useEffect(() => {
    let live = true;
    setupApi.get(archiveId).then(
      (s) => live && (setError(null), useSetups.setState({ [archiveId]: s })),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId]);

  // A dialog the tree opened would be hidden with it, still open (Modal keeps no focus inside it).
  const show = (r: Root, to: Beside = null) =>
    (r !== "client" || to) && tree.current?.querySelector(FORMS)
      ? useApp.getState().toast("warn", "Finish or close the open form, then switch roots")
      : (setRoot(r), setBeside(to));
  // A page the sidebar asked for shows as one of the buttons above would show it.
  const page = usePageAsk((s) => (s.asked?.id === archiveId ? s.asked.to : undefined));
  useEffect(() => {
    if (page === undefined) return;
    usePageAsk.setState({ asked: null });
    show("client", page);
  }, [page]); // eslint-disable-line react-hooks/exhaustive-deps

  // A root the status line asked for shows the same way.
  const rootAsked = useRootAsk((s) => (s.asked?.id === archiveId ? s.asked.root : undefined));
  useEffect(() => {
    if (rootAsked === undefined) return;
    useRootAsk.setState({ asked: null });
    show(rootAsked);
  }, [rootAsked]); // eslint-disable-line react-hooks/exhaustive-deps

  // A dialog the rail asked for opens as this page's own menus open it.
  const actionAsked = useActionAsk((s) => (s.asked?.id === archiveId ? s.asked.action : undefined));
  useEffect(() => {
    if (actionAsked === undefined) return;
    useActionAsk.setState({ asked: null });
    if (actionAsked === "compare") setChecking("compare");
    else setPatching(patchDialog("patch"));
  }, [actionAsked]);

  if (!client) return null;
  const run = (action: RootAction) => {
    if (action === "open") void openClient();
    else if (action === "extract") setExtracting(true);
    else if (action === "rebuild" || action === "new") setBuilding(action);
    else if (action === "build") setBuilding("folder");
    else if (patchDialog(action)) setPatching(patchDialog(action));
    else if (action === "choose") void chooseServer(archiveId);
    else if (action === "unlink") void unlinkServer(archiveId);
    else if (action === "add" || action === "connect") setDb(action);
    else if (action === "disconnect") void disconnect(archiveId);
    else if (action === "tables") show("client", "tables");
    else if (action === "maps") show("client", "maps");
    else if (action === "effects") show("client", "effects");
    else if (action === "check") setChecking("client");
    else if (action === "links" || action === "files" || action === "rules" || action === "compare") setChecking(action);
    else if (action === "importFiles" || action === "importFolder" || action === "save") {
      setRoot("client");
      useEditAsk.setState({ asked: { id: archiveId, action } });
    }
  };
  const openMenu = (r: Root) => (e: MouseEvent<HTMLElement>) => {
    e.preventDefault();
    const from = e.currentTarget;
    // Its "…" pressed again closes it.
    if (e.type === "click" && menu?.from === from) return setMenu(null);
    const at = from.getBoundingClientRect();
    // The Menu key and Shift+F10 give no pointer: the menu opens under the root.
    setMenu({ root: r, from, ...(e.clientX || e.clientY ? { x: e.clientX, y: e.clientY } : { x: at.left, y: at.bottom }) });
  };
  const leaf = error ? { text: "Cannot be read", title: error, gone: true } : serverLeaf(setup);
  const leaves: Record<Root, ReactNode> = {
    client: (
      <>
        <Leaf title={path} active={!beside} onClick={() => show("client")}>
          {client.name}
        </Leaf>
        <Leaf active={beside === "folder"} title="The files beside data.sah: the text kinds open as text, any file up to 16 MiB in hex" onClick={() => show("client", "folder")}>
          Client folder
        </Leaf>
        <Leaf active={beside === "tables"} title="The client's tables, by set" onClick={() => show("client", "tables")}>
          Tables
        </Leaf>
        <Leaf active={beside === "maps"} title="Every map of the client and its linked server, found by number or name" onClick={() => show("client", "maps")}>
          Maps
        </Leaf>
        <Leaf active={beside === "effects"} title="The effect workspace: every effect file of the client, played and inspected emitter by emitter" onClick={() => show("client", "effects")}>
          Effects
        </Leaf>
      </>
    ),
    server: (
      <Leaf title={leaf.title} err={leaf.gone} onClick={() => show("server")}>
        {leaf.text}
      </Leaf>
    ),
    databases: setup?.connections.length ? (
      setup.connections.map((c, i) => (
        <Leaf key={i} title={connectionText(c)} onClick={() => show("databases")}>
          {c.database} · {STATE_LABEL[c.state]}
        </Leaf>
      ))
    ) : (
      <Leaf title={DATABASES_NOTE} onClick={() => show("databases")}>
        {setup ? "None" : error ? "Cannot be read" : "Reading…"}
      </Leaf>
    ),
  };
  const label = ROOTS.find((r) => r.root === root)!.label;
  const unreadable = error !== null;

  return (
    <div className="@container h-full min-h-0">
      <div className="flex h-full min-h-0 flex-col">
        <nav aria-label="Client, server and databases" className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-b border-line bg-bg-1 px-3 py-2">
          <div className="flex items-center gap-1">
            {ROOTS.map(({ root: r, label, icon: Icon }) => (
              <div key={r} onContextMenu={openMenu(r)}
                className={cx("flex h-8 items-center rounded-sm border transition-colors", r === root ? "border-line-strong/50 bg-bg-2 text-text-0" : "border-transparent text-text-2 hover:bg-bg-3 hover:text-text-0")}>
                <button type="button" aria-current={r === root ? "page" : undefined} title={`${label}: right-click or the Menu key for its menu`} onClick={() => show(r)}
                  className="flex h-full min-w-0 items-center gap-2 rounded-xs pr-1 pl-2.5 text-left text-sm font-medium">
                  <Icon size={15} strokeWidth={1.75} className={cx("shrink-0", r === root && "text-gold")} />
                  <span className={cx("truncate", r === "server" && leaf.gone && "text-err")}>{label}</span>
                </button>
                <IconButton icon={MoreHorizontal} label={`${label} menu`} aria-haspopup="menu" onClick={openMenu(r)} />
              </div>
            ))}
          </div>
          <div className="flex min-w-0 flex-1 items-center justify-end gap-1 overflow-x-auto @max-[710px]:basis-full @max-[710px]:justify-start">
            {leaves[root]}
          </div>
        </nav>
        <div className="relative min-h-0 min-w-0 flex-1">
          {/* Kept laid out while another root shows: the tree keeps its selection and its scroll. */}
          <div ref={tree} className={cx("absolute inset-0", (root !== "client" || beside) && "invisible")}>
            <ClientTree archiveId={archiveId} />
          </div>
          {root === "client" && beside === "folder" && (
            <div className="absolute inset-0">
              <Page title="Client folder" items={[]} onRun={run} keep={`${archiveId} folder`}>
                <Suspense fallback={null}>
                  <ClientFolder archiveId={archiveId} onOpen={(name, hex) => openLegacyFile(archiveId, { root: name }, name, hex)} />
                </Suspense>
              </Page>
            </div>
          )}
          {root === "client" && beside === "tables" && (
            <div className="absolute inset-0">
              <Page title="Tables" items={[]} onRun={run} keep={`${archiveId} tables`}>
                <FilesNotes archiveId={archiveId} client={client} onShow={() => show("client")} />
                <ClientTables archiveId={archiveId} />
              </Page>
            </div>
          )}
          {root === "client" && beside === "maps" && (
            <div className="absolute inset-0">
              <Page title="Maps" items={[]} onRun={run} keep={`${archiveId} maps`}>
                <Suspense fallback={null}>
                  <LegacyMaps archiveId={archiveId} />
                </Suspense>
              </Page>
            </div>
          )}
          {root === "client" && beside === "effects" && (
            <div className="absolute inset-0">
              <Suspense fallback={null}>
                <EffectWorkspace archiveId={archiveId} />
              </Suspense>
            </div>
          )}
          {root !== "client" && (
            <div className="absolute inset-0">
              <Page title={label} items={rootItems(root, setup, unreadable)} onRun={run}>
                {root === "server" ? <ServerPage archiveId={archiveId} setup={setup} error={error} /> : <DatabasesPage archiveId={archiveId} setup={setup} error={error} />}
              </Page>
            </div>
          )}
        </div>
      </div>
      {menu && <RootMenu x={menu.x} y={menu.y} opener={menu.from} label={`${ROOTS.find((r) => r.root === menu.root)!.label} menu`} items={rootItems(menu.root, setup, unreadable)} onRun={run} onClose={() => setMenu(null)} />}
      {extracting && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Extract" />}>
          <ExtractDialog archiveId={archiveId} chosen={ALL} onClose={() => setExtracting(false)} />
        </Suspense>
      )}
      {building && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the build" />}>
          <BuildDialog kind={building} archiveId={archiveId} onClose={() => setBuilding(null)} />
        </Suspense>
      )}
      {patching === "make" && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Make patch" />}>
          <MakePatch archiveId={archiveId} onClose={() => setPatching(null)} />
        </Suspense>
      )}
      {db && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the connection" />}>
          <DbConnect archiveId={archiveId} saved={db === "connect"} onClose={() => setDb(null)} />
        </Suspense>
      )}
      {(patching === "open" || patching === "apply") && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the patches" />}>
          <ApplyPatches archiveId={archiveId} apply={patching === "apply"} onClose={() => setPatching(null)} />
        </Suspense>
      )}
      {(checking === "links" || checking === "files" || checking === "rules") && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the check" />}>
          <LinkCheck archiveId={archiveId} kind={checking} onClose={() => setChecking(null)} />
        </Suspense>
      )}
      {checking === "compare" && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the comparison" />}>
          <CompareClients archiveId={archiveId} onClose={() => setChecking(null)} />
        </Suspense>
      )}
      {checking === "client" && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Check client" />}>
          <ClientCheck archiveId={archiveId} onClose={() => setChecking(null)} />
        </Suspense>
      )}
    </div>
  );
}
