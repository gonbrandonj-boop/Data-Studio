// The Proposals panel of a map's 3D page: changes proposed from outside the studio (a Claude session that read
// `data-studio.exe --map-commands` and `--map-read`) as JSON files in the map's proposals folder, or a file opened by hand.
// Its plan is shown first; each command's result is drawn on the map as a pending change, worked out on copies, and
// nothing is applied until it is approved: then as the tools' own gesture, one undo step each. Denied ones are dropped.
// A command the tools would refuse shows why and cannot be approved. Loaded when the 3D page has a map.

import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { Check, FileJson, Sparkles, X } from "lucide-react";
import { api, errorMessage, type ServerMapView, type Step } from "../../../lib/api";
import { NO_DRAFT, type MapDraft } from "../../../lib/legacy/mapEditApi";
import { stampsApi, STAMPS_CHANGED, type Stamp } from "../../../lib/legacy/stampsApi";
import { worldApi, type MapRef, type ProposalFile } from "../../../lib/legacy/worldApi";
import { useApp } from "../../../stores/app";
import { Button } from "../../../components/ui/primitives";
import type { WorldDoc } from "../../world/mapModel";
import type { ClientMap } from "../legacyGround";
import type { StageHandle } from "../MapStage";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import type { RowsEdit, Seen } from "../tools/serverRows";
import { wallsApi } from "../walls/wallsApi";
import { overlay, pathPoints, ringPoints } from "../terrain/overlay";
import catalogJson from "./catalog.json";
import { commandWords, parseProposal, type Catalog, type Proposal } from "./registry";
import { compile, serverPath, type Compiled } from "./compile";

const catalog = catalogJson as Catalog;
/** How often the proposals folder is looked at, in milliseconds. */
const LOOK_EVERY = 4000;
/** Pending changes are drawn in this colour, refused ones in the other: neither is the tools' gold. */
const PENDING = 0xd65db1, REFUSED = 0xe0603c;

type Status = "pending" | "approved" | "denied";
interface Shown { key: string; source: "folder" | "file"; name: string; read: Proposal | string }

export interface ProposalsProps {
  map: MapRef;
  view: ServerMapView;
  ground: ClientMap;
  doc: WorldDoc | null;
  file: WorldDoc | null;
  read: string;
  draft: MapDraft | null;
  walls: Uint8Array | null;
  /** The table's revision the view shows. */
  revision: number;
  /** The view is the table as it is now. */
  fresh: boolean;
  handle: RefObject<StageHandle | null>;
  tools: { ready: () => boolean; write: (parts: RowsEdit[], next: ((d: MapDraft) => MapDraft) | null, about: string, seen?: Seen) => Promise<boolean> };
  say: (words: string) => void;
  announce: (words: string) => void;
  /** The key the workspace's menus open it by: its body is then a floating window, and its own button is not drawn. */
  tool?: string;
}

/** A short hash of a file's text: a file written again is a new proposal, with its commands pending again. */
const hashOf = (text: string) => {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 0x01000193);
  return (h >>> 0).toString(16);
};
/** Whether the table has a value at `path`: its parent is read, and one of its rows is that step. */
async function hasPath(tableId: number, path: Step[]): Promise<boolean> {
  const last = path[path.length - 1]!, parent = path.slice(0, -1);
  const v = await api.tableView(tableId, parent, typeof last === "number" ? last : 0, typeof last === "number" ? 1 : 4096, "", []);
  return v.rows.some((r) => r.step === last);
}
const fromFolder = (f: ProposalFile): Shown => ({ key: `folder:${f.name}:${hashOf(f.text ?? f.problem ?? "")}`, source: "folder", name: f.name, read: f.text === null ? (f.problem ?? "It cannot be read") : parseProposal(catalog, f.text) });

export default function ProposalsPanel(p: ProposalsProps) {
  const [open, setOpen] = useShared(p.tool, false);
  const [folder, setFolder] = useState<{ path: string; shown: Shown[] } | null>(null);
  const [byHand, setByHand] = useState<Shown | null>(null);
  const [chosen, setChosen] = useState<string | null>(null);
  const [statuses, setStatuses] = useState<Record<string, Status[]>>({});
  const [stamps, setStamps] = useState<Stamp[]>([]);
  const [busy, setBusy] = useState(false);
  const [all, setAll] = useState(false);
  const { tableId, archiveId, entry } = p.map;

  // ---- the folder, looked at while the page is open ----
  useEffect(() => {
    let live = true;
    const look = () =>
      worldApi.proposals({ tableId, archiveId, entry }).then(
        (r) => live && setFolder({ path: r.folder, shown: r.files.map(fromFolder) }),
        () => live && setFolder(null),
      );
    void look();
    const timer = window.setInterval(() => void look(), LOOK_EVERY);
    return () => ((live = false), window.clearInterval(timer));
  }, [tableId, archiveId, entry]);
  useEffect(() => {
    if (!open) return;
    const load = () => void stampsApi.list({ tableId, archiveId, entry }).then(setStamps, () => setStamps([]));
    load();
    window.addEventListener(STAMPS_CHANGED, load);
    return () => window.removeEventListener(STAMPS_CHANGED, load);
  }, [open, tableId, archiveId, entry]);

  const list = useMemo(() => [...(byHand ? [byHand] : []), ...(folder?.shown ?? [])], [byHand, folder]);
  const current = list.find((s) => s.key === chosen) ?? null;
  const proposal = current && typeof current.read !== "string" ? current.read : null;
  const status = (current && statuses[current.key]) ?? proposal?.commands.map((): Status => "pending") ?? [];

  // ---- each command against the map as it is now ----
  const { view, ground, doc, file, read, draft, walls, revision } = p;
  // The server values a set names, looked up in the table at the view's revision: `${revision} list row path` -> found.
  const [found, setFound] = useState<Record<string, boolean>>({});
  const pathKey = (list: string, row: number, path: readonly Step[]) => `${revision} ${list} ${row} ${path.join(".")}`;
  useEffect(() => {
    let live = true;
    for (const c of proposal?.commands ?? []) {
      const a = c.ok && c.command.name === "set" && c.command.args.half === "server" ? c.command.args : null, path = a && serverPath(a.field as string);
      if (!a || !path || typeof path === "string") continue;
      const key = pathKey(a.list as string, a.row as number, path);
      if (key in found) continue;
      hasPath(tableId, [a.list as string, a.row as number, ...path]).then(
        (yes) => live && setFound((was) => ({ ...was, [key]: yes })),
        () => live && setFound((was) => ({ ...was, [key]: false })),
      );
    }
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current?.key, revision, tableId]);
  // Worked out once per proposal and state of the map, not on each look at the folder or render.
  const decidedNow = current ? statuses[current.key] : undefined;
  const compiled = useMemo<(Compiled | null)[]>(() => {
    if (!proposal) return [];
    const ctx = { view, revision, found: (list: string, row: number, path: readonly Step[]) => found[pathKey(list, row, path)] ?? null, floor: ground, doc, file, read, draft: draft ?? NO_DRAFT, terrain: ground.terrain, walls, stamps };
    return proposal.commands.map((c, i) => (status[i] !== "pending" ? null : c.ok ? compile(ctx, c.command) : { ok: false, why: c.why, marks: { lines: [], rings: [] } }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current?.key, revision, view, ground, doc, file, read, draft, walls, stamps, decidedNow, found]);

  // ---- the pending changes drawn on the map ----
  useEffect(() => {
    const stage = p.handle.current;
    if (!stage || !open || !compiled.some((c) => c)) return;
    const o = overlay(), floor = (x: number, z: number) => ground.floor(x, z, Infinity);
    for (const c of compiled) {
      if (!c) continue;
      const colour = c.ok ? PENDING : REFUSED;
      for (const l of c.marks.lines) o.line(pathPoints(floor, l).path, colour);
      for (const r of c.marks.rings) o.line(ringPoints(floor, r.x, r.z, r.r), colour, true);
    }
    stage.scene.add(o.group);
    stage.draw();
    return () => (stage.scene.remove(o.group), o.clear(), stage.draw());
  }, [p.handle, open, compiled, ground]);

  const setOne = (key: string, i: number, to: Status) =>
    setStatuses((was) => {
      const now = [...(was[key] ?? proposal?.commands.map((): Status => "pending") ?? [])];
      now[i] = to;
      return { ...was, [key]: now };
    });

  /** Command `i` applied as the tools apply it; false when it was not (and said why). */
  const approve = async (i: number): Promise<boolean> => {
    const c = compiled[i];
    if (!current || !c?.ok || busy || !p.fresh) return false; // a command worked out before the map was read again may name other rows
    setBusy(true);
    try {
      const e = c.effect, about = `Proposal: ${c.about}`;
      let done = false;
      if (e.kind === "rows") done = p.tools.ready() && (await p.tools.write(e.parts, e.next, about, e.seen));
      else if (e.kind === "walls" && p.tools.ready()) {
        useApp.getState().setTableState(tableId, await wallsApi.paint(tableId, e.wall, e.open));
        p.announce(about);
        done = true;
      } else if (e.kind === "note") {
        await worldApi.noteAdd(p.map, e.x, e.z, e.text);
        p.announce(about);
        done = true;
      }
      if (done) setOne(current.key, i, "approved");
      return done;
    } catch (x) {
      p.say(errorMessage(x));
      return false;
    } finally {
      setBusy(false);
    }
  };

  // Approve all: one command at a time, each once the map is read again after the one before.
  useEffect(() => {
    if (!all || busy || !p.fresh) return;
    const next = compiled.findIndex((c) => c?.ok);
    if (next < 0) return setAll(false);
    void approve(next).then((ok) => ok || setAll(false));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [all, busy, p.fresh, compiled]);

  // A proposal of the folder with every command decided is put by, so that it is not shown again.
  const decided = !!current && !!proposal && status.length > 0 && status.every((s) => s !== "pending");
  const putBy = useRef(new Set<string>());
  useEffect(() => {
    if (!decided || !current || current.source !== "folder" || putBy.current.has(current.key)) return;
    putBy.current.add(current.key);
    worldApi.proposalDone(p.map, current.name).then(
      () => p.announce(`Proposal "${proposal?.title}" decided: kept as ${current.name}.done`),
      (x: unknown) => p.say(`The proposal was decided, but its file stays: ${errorMessage(x)}`),
    );
  }, [decided, current, proposal, p]);

  const openFile = async (f: File | undefined) => {
    if (!f) return;
    if (f.size > catalog.limits.bytes) return p.say(`A proposal is at most ${catalog.limits.bytes} bytes`);
    const text = await f.text(), key = `file:${f.name}:${f.size}:${Date.now()}`;
    setByHand({ key, source: "file", name: f.name, read: parseProposal(catalog, text) });
    setChosen(key);
  };

  const pending = list.length;
  const body = open && (
    <Float tool={p.tool} title="Proposals">
      {/* In a window, the window is the dialog and scrolls. */}
      <div role={p.tool ? "group" : "dialog"} aria-label="Proposals" className={p.tool ? "flex w-[28rem] flex-col gap-2 p-2 text-xs text-text-1" : "flex max-h-[60vh] w-[28rem] flex-col gap-2 overflow-y-auto rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1"}>
        <p className="text-2xs text-text-2">
          A proposal is a JSON file of commands. Put it in {folder ? <code className="break-all text-text-1">{folder.path}</code> : "this map's proposals folder"} or open one. data-studio.exe --map-commands lists the commands; --map-read prints the map's rows.
        </p>
        <div className="flex flex-wrap items-center gap-1">
          <label className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-line-strong bg-bg-2 px-2 py-1 text-xs text-text-0 hover:bg-bg-3">
            <FileJson className="size-3.5" aria-hidden />
            Open a proposal
            <input type="file" accept=".json,application/json" className="sr-only" onChange={(e) => void openFile(e.target.files?.[0]).finally(() => (e.target.value = ""))} />
          </label>
        </div>
        {list.length === 0 && <p className="text-text-2">No proposals for this map.</p>}
        <ul className="flex flex-col gap-0.5" aria-label="Proposals of this map">
          {list.map((s) => (
            <li key={s.key}>
              <button type="button" className={`w-full truncate rounded-xs px-1 py-0.5 text-left hover:bg-bg-3 ${s.key === chosen ? "bg-bg-3 text-text-0" : ""}`} onClick={() => setChosen(s.key === chosen ? null : s.key)} aria-pressed={s.key === chosen}>
                {typeof s.read === "string" ? `${s.name}: not read` : s.read.title} <span className="text-text-2">· {s.source === "file" ? "opened" : s.name}</span>
              </button>
            </li>
          ))}
        </ul>
        {current && typeof current.read === "string" && <p role="alert" className="text-warn">{current.name}: {current.read}</p>}
        {proposal && (
          <section aria-label={proposal.title} className="flex flex-col gap-1 border-t border-line pt-1">
            <h3 className="font-semibold text-text-0">{proposal.title}</h3>
            <p className="whitespace-pre-wrap rounded-xs bg-bg-2 p-1 text-text-1" aria-label="The plan">{proposal.plan}</p>
            <div className="flex flex-wrap gap-1">
              <Button tone="primary" icon={Check} disabled={busy || all || !p.fresh || !compiled.some((c) => c?.ok)} onClick={() => setAll(true)} title="Applies every command that can be, one undo step each">Approve all</Button>
              <Button icon={X} disabled={busy || !status.includes("pending")} onClick={() => setStatuses((was) => ({ ...was, [current?.key ?? ""]: status.map((s) => (s === "pending" ? "denied" : s)) }))}>Deny all</Button>
            </div>
            <ol className="flex flex-col gap-1">
              {proposal.commands.map((c, i) => {
                const r = compiled[i], s = status[i] ?? "pending";
                return (
                  <li key={i} className="flex flex-col gap-0.5 rounded-xs border border-line p-1">
                    <span className="text-text-0">{i + 1}. {c.ok ? commandWords(c.command) : c.name}</span>
                    {s !== "pending" && <span className={s === "approved" ? "text-ok" : "text-text-2"}>{s === "approved" ? "Approved and applied" : "Denied"}</span>}
                    {r && !r.ok && <span className="text-warn" role="note">Cannot be approved: {r.why}</span>}
                    {r?.ok && <span className="text-text-2">{r.about}</span>}
                    {s === "pending" && (
                      <div className="flex gap-1">
                        <Button disabled={busy || all || !p.fresh || !r?.ok} onClick={() => void approve(i)}>Approve</Button>
                        <Button tone="ghost" disabled={busy || all} onClick={() => current && setOne(current.key, i, "denied")}>Deny</Button>
                      </div>
                    )}
                  </li>
                );
              })}
            </ol>
          </section>
        )}
      </div>
    </Float>
  );
  // Opened by the workspace's menus, it is the window alone: closed, nothing.
  if (p.tool) return body || null;
  return (
    <div className="flex flex-col gap-1">
      <Button icon={Sparkles} onClick={() => setOpen(!open)} aria-expanded={open} title="Changes proposed from outside the studio, each approved or denied on the map">
        Proposals{pending ? ` (${pending})` : ""}
      </Button>
      {body}
    </div>
  );
}
