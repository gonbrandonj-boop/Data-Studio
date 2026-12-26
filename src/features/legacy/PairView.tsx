// An old client's table and the linked old server's copy, value by value (legacy/pairs.rs). Each
// cell shows the client's value, and the server's under it where it differs; a value is typed into one side or both, or
// one side's value (or whole row) is used for the other as its table holds it. Save writes both or neither: the
// client's into its change list as a change marked paired (its Undo asks about the server's file), the server's in its
// Data folder, its old file kept first. What it does is pairFlow.ts; a value being typed is kept as
// an edit before anything else; the tab keeps its place and the value being typed as its draft, the edits live in
// the backend until saved, and closing asks first, naming how many; a save refused because a file changed elsewhere
// lists the edits with the choice to apply them to the files as they are now, or drop them. Loaded on first use.

import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ArrowLeft, ArrowRight, Columns2, Save } from "lucide-react";
import { errorMessage, type CellView } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import { inTurn } from "../../lib/legacy/mapEditApi";
import { ASKS, useSaver } from "../../lib/savers";
import { useApp } from "../../stores/app";
import { Banner } from "../../components/ui/Banner";
import { Badge, Button, EmptyState, Switch, cx } from "../../components/ui/primitives";
import { NO_PAIR_DRAFT, pageGuess, pairFlow, pairsApi, pendingWords, pickedRow, samePath, type PairDraft, type PairGrid, type PairOpened, type PairState, type Side, type Typing } from "./pairFlow";
import { pageOf, placeWords, type PairKind } from "./pairs";
import { SERVER_AT_START } from "./route";

const PAGE = 100;
// The old server reads its copy its own way.
const SERVER_READS =
  "Both files are shown as the client reads them. The old server reads its copy its own way: an NPC's or a quest's name is cut at 29 bytes, a stored maximum level of 60 is read as 70, and greetings, descriptions and the other quest texts are not read.";

const opens = (kind: string) => kind === "list" || kind === "record" || kind === "struct";

export default function PairView({ tabKey, archiveId, kind }: { tabKey: string; archiveId: number; kind: PairKind }) {
  const [opened, setOpened] = useState<PairOpened | null>(null);
  const [state, setState] = useState<PairState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [grid, setGrid] = useState<PairGrid | null>(null);
  const [revision, setRevision] = useState(0);
  const draft = useApp((s) => (s.drafts[tabKey] as PairDraft | undefined) ?? NO_PAIR_DRAFT);
  const pairRef = useRef<number | null>(null);
  const live = useRef(true);
  const toast = useApp((s) => s.toast);

  const flow = useMemo(() => {
    const store = {
      get: () => (useApp.getState().drafts[tabKey] as PairDraft | undefined) ?? NO_PAIR_DRAFT,
      set: (d: PairDraft) => useApp.getState().setDraft(tabKey, d, pendingWords(d.edits, d.typing)),
    };
    const shown = (s: PairState) => live.current && (setState(s), setRevision((r) => r + 1));
    return pairFlow({
      key: tabKey,
      api: pairsApi,
      pair: () => pairRef.current,
      draft: store,
      ask: (c) => new Promise((answer) => useApp.getState().askConfirm({ ...c, onYes: () => answer(true), onNo: () => answer(false) })),
      toast: (tone, text) => useApp.getState().toast(tone, text, "message"),
      shown,
      reopen: async () => (await pairsApi.open(archiveId, kind)).state,
      saved: (r) => {
        if (r.changes) keepChanges(r.changes);
        useApp.getState().toast("ok", r.message, "message");
      },
    });
  }, [tabKey, archiveId, kind]);

  useEffect(() => {
    live.current = true;
    // In turn: an edit the view sent as it closed is in before the pair is shown again.
    inTurn(tabKey, () => pairsApi.open(archiveId, kind)).then(
      (o) => {
        if (!live.current) return;
        pairRef.current = o.pair;
        setOpened(o);
        setState(o.state);
        const d = useApp.getState().drafts[tabKey] as PairDraft | undefined;
        useApp.getState().setDraft(tabKey, { ...(d ?? NO_PAIR_DRAFT), edits: o.state.edits.length }, pendingWords(o.state.edits.length, d?.typing ?? null));
      },
      (e: unknown) => live.current && setError(errorMessage(e)),
    );
    return () => {
      live.current = false;
      const pair = pairRef.current;
      // Left: the value being typed is kept as an edit. Closed (asked first): the pair and its edits go, in turn.
      if (useApp.getState().tabs.some((t) => t.key === tabKey)) void flow.commit();
      else if (pair !== null) void inTurn(tabKey, () => pairsApi.close(pair));
    };
  }, [archiveId, kind, tabKey, flow]);

  const { path, offset, differing, picked, typing } = draft;
  useSaver(tabKey, async (say) => (say("warn", `It writes the client's file and the server's. ${ASKS}`), false));
  useEffect(() => {
    if (!opened) return;
    let on = true;
    pairsApi.view(opened.pair, path, offset, PAGE, differing).then(
      (g) => on && setGrid(g),
      (e: unknown) => on && toast("error", errorMessage(e), "message"),
    );
    return () => void (on = false);
  }, [opened, path, offset, differing, revision, toast]);

  if (error) return <EmptyState icon={Columns2} title="These tables are not shown side by side">{error}</EmptyState>;
  if (!opened || !state) return <EmptyState icon={Columns2} title="Reading both files…" />;
  const go = (to: (string | number)[], at = 0) => void flow.move({ path: to, offset: at, picked: null });
  const g = grid?.grid;
  // The picked cell's row as it stands now (pairFlow.ts `pickedRow`): the rows move under a pick, and a value shown,
  // typed or used beside it is that row's, or nothing is shown.
  const pickedAt = picked && g ? pickedRow(g.rows, path, picked) : -1;
  const cell = picked && grid && pickedAt >= 0 ? { client: g!.rows[pickedAt]?.cells[picked.column], server: grid.server[pickedAt]?.[picked.column], same: grid.same[pickedAt]?.[picked.column] } : null;
  const rowPath = picked && pickedAt >= 0 ? [...path, g!.rows[pickedAt]!.step] : null;
  const shown = g ? (differing ? g.matched : g.count) : 0;
  const unsaved = state.dirty || !!pendingWords(0, typing);
  const save = () =>
    void flow.save({
      title: "Save both files?",
      text: `The client's ${opened.client} goes into its change list as one change marked paired with the server's ${opened.server} (its Undo there asks whether to take back both files or the client's only), and the server's ${opened.server} is written in its Data folder at once, its file as it is now kept in the client's place first. If either cannot be written, neither changes. ${SERVER_AT_START}`,
    });

  return (
    <div className="flex h-full flex-col">
      <div className="studio-toolstrip flex min-h-11 shrink-0 items-center gap-2 border-b border-line px-3 py-1.5">
        <Columns2 size={16} className="shrink-0 text-gold" />
        <span className="min-w-0 truncate font-mono text-sm text-text-0" title={`The client's ${opened.client}, and the server's ${opened.server}`}>
          {opened.client} · server {opened.server}
        </span>
        <Badge tone={state.all ? "warn" : "ok"} title="Values that are not the same on both sides">
          {state.all ? `${state.all} ${state.all === 1 ? "value differs" : "values differ"}` : "The same on both sides"}
        </Badge>
        {unsaved && <Badge tone="gold">{pendingWords(state.edits.length, typing) ?? "Unsaved edits"}</Badge>}
        <div className="flex-1" />
        <Switch on={differing} onChange={(on) => void flow.move({ differing: on, offset: 0, picked: null })} title="Show only the rows of this list that differ">
          Only rows that differ
        </Switch>
        <div className="mx-1 h-4 w-px bg-line-strong" />
        <Button tone="primary" icon={Save} disabled={!unsaved || !!state.stale} onClick={save} title={state.stale ? "Apply the edits to the files as they are now first" : "Write both files, or neither"}>
          Save both
        </Button>
      </div>
      {kind === "NpcQuest" && <p className="shrink-0 border-b border-line px-3 py-1 text-2xs text-text-3">{SERVER_READS}</p>}
      {pageGuess(state) && <p role="alert" className="shrink-0 border-b border-line px-3 py-1 text-2xs text-warn">{pageGuess(state)}</p>}
      {state.stale && (
        <Banner tone="warn" title="These edits were not saved">
          <p>{state.stale}</p>
          <p>The {state.edits.length} edits are kept, listed on the left by row and column.</p>
          <div className="mt-2 flex flex-wrap gap-2">
            <Button tone="primary" onClick={() => void flow.renew(true)} title="Read both files again and apply each edit whose row and column are still there">
              Apply them to the files as they are now
            </Button>
            <Button onClick={() => void flow.renew(false)}>Drop the edits</Button>
          </div>
        </Banner>
      )}
      {state.left.length > 0 && (
        <Banner tone="warn" title="These edits were not applied to the files as they are now">
          <ul className="list-disc pl-4 font-mono">
            {state.left.map((l, i) => (
              <li key={i}>{l}</li>
            ))}
          </ul>
        </Banner>
      )}
      <div className="flex min-h-0 flex-1">
        <div className="flex w-[clamp(190px,18vw,290px)] shrink-0 flex-col border-r border-line bg-bg-1">
          {state.edits.length > 0 && (
            <div className="max-h-[40%] shrink-0 overflow-auto border-b border-line">
              <div className="sticky top-0 bg-bg-2 px-3 py-2 text-2xs font-semibold text-gold">Edits not saved ({state.edits.length})</div>
              {state.edits.map((e, i) => (
                <button key={i} type="button" className="block w-full truncate border-b border-line/60 px-3 py-1.5 text-left font-mono text-xs text-text-1 hover:bg-bg-3 focus-visible:outline-offset-[-2px]" title={`${e.at} (${e.side === "both" ? "both sides" : `the ${e.side}'s`}): ${e.value}`} onClick={() => go(e.list, e.row === null ? 0 : pageOf(e.row, PAGE))}>
                  {e.at} <span className="text-gold">{e.side === "both" ? "both" : e.side}</span> {e.value}
                </button>
              ))}
            </div>
          )}
          <div className="shrink-0 border-b border-line px-3 py-2 text-xs font-semibold text-text-0">
            {state.all > state.differences.length ? `The first ${state.differences.length} of ${state.all} differences` : "Differences"}
          </div>
          <div className="min-h-0 flex-1 overflow-auto">
            {state.differences.map((d, i) => (
              <button key={i} type="button" className="block w-full truncate border-b border-line/60 px-3 py-1.5 text-left font-mono text-xs text-text-1 hover:bg-bg-3 focus-visible:outline-offset-[-2px]" title={d.at} onClick={() => go(d.list, d.row === null ? 0 : pageOf(d.row, PAGE))}>
                {d.at}
              </button>
            ))}
            {!state.differences.length && <p className="px-3 text-xs text-text-2">Every value is the same on both sides.</p>}
          </div>
        </div>
        <div className="flex min-w-0 flex-1 flex-col">
          <div className="flex shrink-0 items-center gap-1 overflow-x-auto border-b border-line px-3 py-1.5 text-xs whitespace-nowrap">
            <button type="button" className="text-text-1 hover:text-gold" onClick={() => go([])}>
              {opened.server}
            </button>
            {path.map((s, i) => (
              <button key={i} type="button" className="font-mono text-text-1 hover:text-gold" onClick={() => go(path.slice(0, i + 1))}>
                {typeof s === "number" ? s : `› ${s}`}
              </button>
            ))}
            <div className="flex-1" />
            {g && (
              <>
                <span className="text-text-3">{shown ? `${offset + 1}–${Math.min(offset + PAGE, shown)} of ${shown}` : "No rows"}</span>
                <Button tone="ghost" icon={ArrowLeft} disabled={offset === 0} onClick={() => void flow.move({ offset: Math.max(0, offset - PAGE), picked: null })} aria-label="Earlier rows" />
                <Button tone="ghost" icon={ArrowRight} disabled={offset + PAGE >= shown} onClick={() => void flow.move({ offset: offset + PAGE, picked: null })} aria-label="Later rows" />
              </>
            )}
          </div>
          <div className="min-h-0 flex-1 overflow-auto">
            {g && grid && (
              <table className="min-w-full border-separate border-spacing-0 text-xs">
                <thead className="sticky top-0 z-20 bg-bg-2">
                  <tr>
                    <th className="sticky left-0 border-r border-b border-line bg-bg-2 px-3 py-2 text-left text-text-2">#</th>
                    {g.columns.map((c) => (
                      <th key={c.key} className="border-b border-line px-3 py-2 text-left font-medium whitespace-nowrap text-text-1" title={c.note || c.ty}>
                        {c.key}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {g.rows.map((r, ri) => (
                    <tr key={r.index} className="align-top hover:bg-bg-2">
                      <td className="sticky left-0 z-10 border-r border-b border-line bg-bg-1 px-3 py-1.5 font-mono text-text-2">{r.label}</td>
                      {r.cells.map((c, ci) => {
                        const same = grid.same[ri]?.[ci] ?? true;
                        const step = g.columns[ci]?.step;
                        const at = [...path, r.step, ...(step === null || step === undefined ? [] : [step])];
                        return (
                          <td
                            key={ci}
                            className={cx("max-w-64 cursor-pointer border-b border-line px-3 py-1.5 font-mono hover:bg-bg-3", !same && "bg-warn/10", pickedAt === ri && picked?.column === ci && "bg-[var(--tint)] outline-2 -outline-offset-2 outline-gold")}
                            onClick={() => void flow.pick({ row: ri, column: ci, path: at })}
                            onDoubleClick={() => opens(c.kind) && go(at)}
                            title={opens(c.kind) ? "Double-click to open" : undefined}
                          >
                            <div className="truncate text-text-0" title={c.text}><span className="sr-only">Client </span>{c.text}</div>
                            {!same && <div className="truncate text-warn" title={grid.server[ri]?.[ci]?.text}><span className="sr-only">Server </span>{grid.server[ri]?.[ci]?.text}</div>}
                          </td>
                        );
                      })}
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
          {picked && cell?.client && (
            <CellPanel
              path={picked.path}
              client={cell.client}
              server={cell.server}
              same={!!cell.same}
              typing={typing}
              onType={(t) => {
                const d = useApp.getState().drafts[tabKey] as PairDraft | undefined;
                useApp.getState().setDraft(tabKey, { ...(d ?? NO_PAIR_DRAFT), typing: t }, pendingWords(d?.edits ?? 0, t));
              }}
              onCommit={() => void flow.commit()}
              onOpen={opens(cell.client.kind) ? () => go(picked.path) : null}
              onBoth={(text) => void flow.setBoth(picked.path, text)}
              onUse={(from, row) => void flow.use(from, row ? rowPath! : picked.path)}
            />
          )}
        </div>
      </div>
    </div>
  );
}

/** The picked value on both sides: typed into one or both (kept as an edit on Enter, on leaving the box, or before any
 *  other action), or one side's used for the other (the value or its row). */
function CellPanel(props: {
  path: (string | number)[];
  client: CellView;
  server: CellView | undefined;
  same: boolean;
  typing: Typing | null;
  onType: (t: Typing | null) => void;
  onCommit: () => void;
  onOpen: (() => void) | null;
  onBoth: (text: string) => void;
  onUse: (from: Side, row: boolean) => void;
}) {
  const { path, client, server, same, typing, onType, onCommit, onOpen, onBoth, onUse } = props;
  const typed = !onOpen && client.editable;
  const place = placeWords(path);
  const box = (side: "client" | "server", was: string) => {
    const mine = typing && typing.side === side && samePath(typing.path, path) ? typing : null;
    const keys = (e: KeyboardEvent<HTMLInputElement>) => {
      if (e.key === "Enter") onCommit();
      if (e.key === "Escape") onType(null);
    };
    return (
      <label className="flex min-w-0 flex-1 items-center gap-2">
        <span className="w-14 shrink-0 text-text-3">{side === "client" ? "Client" : "Server"}</span>
        <input
          className="studio-input h-8 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-0 px-2 font-mono text-xs text-text-0 disabled:text-text-3"
          value={mine ? mine.text : was}
          disabled={!typed}
          onChange={(e) => onType({ side, path, text: e.target.value, was })}
          onBlur={onCommit}
          onKeyDown={keys}
        />
      </label>
    );
  };
  const clientText = typing && typing.side === "client" && samePath(typing.path, path) ? typing.text : client.text;
  return (
    <div className="studio-toolstrip shrink-0 space-y-2 border-t border-line px-3 py-2.5 text-xs">
      <div className="flex items-center gap-2">
        <span className="min-w-0 truncate font-mono text-text-1" title={place}>
          {place}
        </span>
        <Badge tone={same ? "ok" : "warn"}>{same ? "The same on both sides" : "Differs"}</Badge>
        <div className="flex-1" />
        {onOpen && (
          <Button tone="ghost" onClick={onOpen}>
            Open
          </Button>
        )}
      </div>
      <div className="flex gap-3">
        {box("client", client.text)}
        {box("server", server?.text ?? "")}
      </div>
      <div className="flex flex-wrap gap-2">
        {typed && (
          // Pressed, the client's box is taken as it is, not kept alone first (no blur).
          <Button onMouseDown={(e) => e.preventDefault()} onClick={() => onBoth(clientText)} title="Type the client's box into both sides">
            Set both to the client's box
          </Button>
        )}
        <Button disabled={same} onClick={() => onUse("client", false)} title="The server takes the client's value, as the game reads it">
          Use the client's value
        </Button>
        <Button disabled={same} onClick={() => onUse("server", false)} title="The client takes the server's value, as the game reads it">
          Use the server's value
        </Button>
        <Button tone="ghost" onClick={() => onUse("client", true)} title="The server's row takes every value of the client's">
          Use the client's row
        </Button>
        <Button tone="ghost" onClick={() => onUse("server", true)} title="The client's row takes every value of the server's">
          Use the server's row
        </Button>
      </div>
      {typed && <p className="text-text-3">Press Enter or leave the field to keep your edit. Press Escape to discard it.</p>}
    </div>
  );
}
