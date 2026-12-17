// The question before NPC numbers change (npc_numbers.rs): what is done with a gap or with numbers that do not agree,
// what changes by it in every table that points at the NPCs, and what does not. Loads in its own chunk.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, isCommandError, type TableInfo } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { closedPlaces, mayLeave, NOT_LOOKED_AT, npcAskOf, npcChoices, npcLineWords, npcPlaceWords, npcTitle, type NpcAsk, type NpcLine, type NpcPlan } from "../../lib/npcNumbers";
import { openStart, showTable, useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { CHOICE_ROW, FOLD } from "../legacy/OperationUI";
import { askNpc, useNpcAsk } from "./npcAsk";
import type { Run } from "./useChange";

function Lines({ lines, found }: { lines: NpcLine[]; found: number }) {
  return (
    <ul className="mt-1 flex max-h-40 flex-col gap-0.5 overflow-y-auto pl-3 text-xs text-text-2" data-selectable>
      {lines.map((line, i) => <li key={i}>{npcLineWords(line)}</li>)}
      {found > lines.length && <li>and {formatCount(found - lines.length)} more</li>}
    </ul>
  );
}

export default function NpcNumbers({ ask, run }: { ask: NpcAsk; run: Run }) {
  const { tableId } = ask;
  const choices = npcChoices(ask);
  const [chosen, setChosen] = useState(0);
  const [follow, setFollow] = useState(true);
  const [again, setAgain] = useState(0);
  const [busy, setBusy] = useState(false);
  const [looked, setLooked] = useState<{ of: number; plan?: NpcPlan; problem?: string; first?: NpcAsk | null } | null>(null);
  const change = (choices[chosen] ?? choices[0]!).change;
  const now = looked?.of === chosen ? looked : null;
  const plan = now?.plan;
  const closed = plan ? closedPlaces(plan) : [];
  const follows = follow || !mayLeave(change);

  useEffect(() => {
    let live = true;
    const done = (found: { plan?: NpcPlan; problem?: string; first?: NpcAsk | null }) => live && setLooked({ of: chosen, ...found });
    setLooked(null);
    invoke<NpcPlan>("npc_numbers_plan", { ask: { tableId, change } }).then((plan) => done({ plan }), (e) => done({ problem: errorMessage(e), first: isCommandError(e) ? npcAskOf(tableId, e) : null }));
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ask, chosen, again]);

  const close = () => askNpc(null);
  const openAll = async () => {
    setBusy(true);
    const front = useApp.getState().activeTab;
    const found = await Promise.allSettled(closed.map((p) => (p.file ? api.tableOpenFile(p.file) : api.tableOpen(p.archiveId!, p.entry))));
    for (const f of found) {
      if (f.status === "fulfilled") showTable(f.value, openStart(), false);
      else useApp.getState().toast("error", errorMessage(f.reason));
    }
    useApp.setState({ activeTab: front }); // they open behind this table
    setBusy(false);
    setAgain((n) => n + 1);
  };
  const apply = async () => {
    if (!plan) return;
    setBusy(true);
    const ok = await run(async () => {
      const tables = await invoke<TableInfo[]>("npc_numbers_apply", { ask: { tableId, change }, follow: follows, seen: plan.seen });
      for (const info of tables) useApp.getState().setTableInfo(info);
      useApp.setState((s) => ({ tablesRevision: s.tablesRevision + 1 }));
      return tables.find((t) => t.tableId === tableId)?.state;
    }, "NPC numbers changed. Undo takes all of it back", false);
    setBusy(false);
    if (ok) useNpcAsk.getState().done?.(), close();
    else setAgain((n) => n + 1);
  };

  // NPCs that move while a file that points at them is shut are wrong there: opening it is the way on.
  const openFirst = closed.length > 0 && (change.op === "number" || change.op === "closeGaps" || (change.op === "delete" && change.close));
  const nothing = plan !== undefined && plan.ownFound === 0 && !plan.places.some((p) => p.standing === "changes");
  return (
    <Modal
      title={npcTitle(ask)}
      width={640}
      onClose={close}
      footer={
        <>
          {closed.length > 0 && <FooterNote tone="text-warn">{formatCount(closed.length)} {closed.length === 1 ? "file is not open and stays as it is" : "files are not open and stay as they are"}, so what is in there will be wrong</FooterNote>}
          <Button tone="ghost" onClick={close}>{ask.about === "moved" ? "Leave them" : "Cancel"}</Button>
          {closed.length > 0 && <Button tone={openFirst ? "primary" : undefined} disabled={busy} onClick={() => void openAll()}>Open them</Button>}
          {now?.first && now.first.about !== ask.about && <Button tone="primary" onClick={() => askNpc(now.first!)}>{now.first.about === "twin" ? "Repair the double number…" : "Repair the numbers…"}</Button>}
          <Button tone={openFirst || now?.first ? undefined : "primary"} disabled={!plan || nothing || busy} onClick={() => void apply()}>{ask.about === "moved" ? "Let them follow" : ask.about === "delete" ? "Delete" : ask.about === "number" ? "Change the number" : "Repair"}</Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm text-text-1">
        {ask.about === "delete" && <p>The game finds an NPC by its number in its type, and the numbers may have no gap. What should happen to the numbers?</p>}
        {ask.about === "number" && <p data-selectable>{ask.why}. What should happen?</p>}
        {ask.about === "moved" ? <p data-selectable>{choices[0]!.about}. Some things still point at the old numbers.</p> : (
          <div role="radiogroup" aria-label="What to do" className="flex flex-col gap-2">
            {choices.map((c, i) => (
              <label key={c.label} className={CHOICE_ROW}>
                <input type="radio" name="npc-choice" checked={chosen === i} disabled={busy} onChange={() => setChosen(i)} />
                <span><span className="font-medium text-text-0">{c.label}</span><span className="block text-xs text-text-2">{c.about}</span></span>
              </label>
            ))}
          </div>
        )}
        {mayLeave(change) && (
          <label className="flex cursor-pointer items-center gap-2.5 px-3 text-xs">
            <input type="checkbox" checked={follow} disabled={busy} onChange={(e) => setFollow(e.target.checked)} className="accent-gold" />
            What points at an old Key follows. Turn it off if you changed the quests and maps by hand already
          </label>
        )}
        <div aria-live="polite" className="flex flex-col gap-2">
          {!now && <p className="text-xs text-text-2">Looking at what points at them…</p>}
          {now?.problem && <p role="alert" className="break-words text-err">{now.problem}</p>}
          {plan && plan.ownFound > 0 && (
            <details className={FOLD}>
              <summary className="cursor-pointer">NPCs in this table: {formatCount(plan.ownFound)} to change</summary>
              <Lines lines={plan.own} found={plan.ownFound} />
            </details>
          )}
          {plan?.places.map((p, i) => (
            <details key={i} className={FOLD}>
              <summary className={p.standing === "changes" ? "cursor-pointer" : "cursor-pointer text-warn"}><span className="break-all">{p.title}</span>: <span className="break-words">{npcPlaceWords(p, follows)}</span></summary>
              <Lines lines={p.lines} found={p.found} />
            </details>
          ))}
          {plan && (plan.places.length > 0 || plan.looked.length > 0) && <p className="text-xs text-text-2">{plan.looked.map((l) => `${l}. `).join("")}{NOT_LOOKED_AT}</p>}
        </div>
      </div>
    </Modal>
  );
}
