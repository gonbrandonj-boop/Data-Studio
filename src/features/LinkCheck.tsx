// Check links: the ids in the tables that no row has, as a list; a click opens the row. Check files: the models,
// textures and icons that the tables name and are not there, and the files no table names. Check tables: what the
// client's own rules find in each table. Read only, as a job with Cancel (checks/store.ts). Loads in its own chunk.
import { useRef, useState } from "react";
import { Link2Off } from "lucide-react";
import { api, errorMessage } from "../lib/api";
import { formatBytes, formatCount } from "../lib/format";
import { allThere, byTable, CHECK_LABEL, linkPlace, linkRest, perhapsUsed, sumsOf, type BrokenLink, type CheckKind, type LinkTable } from "../lib/links";
import { useApp } from "../stores/app";
import { Badge, Button } from "../components/ui/primitives";
import { Modal } from "../components/Modal";
import { FOLD, OperationProgress } from "./legacy/OperationUI";
import { checkKey, openLine, startCheck, useChecks } from "./checks/store";
import { askNpc } from "./table/npcAsk";
import { askRepair } from "./repair/ask";

/** Opens the table and asks how the NPC numbers of the line's type are repaired (table/NpcNumbers.tsx). */
async function repair(table: LinkTable, link: BrokenLink): Promise<void> {
  const tableId = await openLine(table, link, undefined); // no row: the question covers it
  if (tableId === null || !link.npc) return; // not opened, which was said
  askNpc({ tableId, about: link.npc.wrong, kind: link.npc.kind });
}

/** What a reference leads to, by the backend's name for it. */
const TARGET_LABEL: Record<string, string> = {
  item: "Item", monster: "Monster", npc: "NPC", quest: "Quest", playerSkill: "Player skill",
  npcSkill: "NPC skill", set: "Set", costume: "Costume", map: "Map", message: "Message",
};

/** What each check looks for, said above its list. */
const LOOKS_FOR: Record<CheckKind, string> = {
  links: "Looks for ids of items, skills, monsters, NPCs, quests and more that no row has, and for wrong NPC numbers, in this client's own tables.",
  files: "Looks for models, textures and icons that this client's tables name and that are not there, and for files in the model folders that no table names. The cloak lists are not looked at.",
  rules: "Looks in every table the game reads for what the game would refuse (an error: a list of the wrong length, a number two rows have where it allows one) and for what it would read in another way than the table looks (a warning: a row it can never find).",
};

export default function LinkCheck({ archiveId, kind, onClose }: { archiveId: number; kind: CheckKind; onClose: () => void }) {
  const of = checkKey(kind, archiveId);
  const name = useApp((s) => s.archives[archiveId]?.client?.name ?? "");
  const jobId = useChecks((s) => s.jobs[of]?.id);
  const last = useChecks((s) => (jobId === undefined ? undefined : s.done[jobId]));
  const check = last?.check;
  const job = useApp((s) => (jobId === undefined ? undefined : s.jobs[jobId]));
  const [problem, setProblem] = useState<string | null>(null);
  const finished = job?.finished;
  const running = jobId !== undefined && !check && !finished;

  const starting = useRef(false); // a double click starts one check
  const start = async () => {
    if (starting.current) return;
    starting.current = true;
    setProblem(null);
    try {
      await startCheck(kind, archiveId);
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      starting.current = false;
    }
  };
  // Closed first: a table opens behind a window that is still there.
  const go = (table: LinkTable, link: BrokenLink, to: (table: LinkTable, link: BrokenLink) => Promise<unknown> = (t, l) => openLine(t, l)) => {
    onClose();
    window.setTimeout(() => void to(table, link).catch((e) => useApp.getState().toast("error", errorMessage(e))), 0);
  };

  const rest = check && linkRest(check);
  const perhaps = check && perhapsUsed(check);
  const fine = check && allThere(check, kind);
  return (
    <Modal
      title={`${CHECK_LABEL[kind]} of ${name}`}
      width={760}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose} title={running ? "The check goes on under Jobs" : undefined}>Close</Button>
          {kind === "links" && check && check.found > 0 && <Button onClick={() => (onClose(), askRepair({ archiveId }))} title="Lists the records that are named and are not there, and shows every change before it is written">Repair…</Button>}
          {running ? (
            <Button tone="danger" onClick={() => void api.jobCancel(jobId)}>Cancel the check</Button>
          ) : (
            <Button tone="primary" icon={Link2Off} onClick={() => void start()}>{jobId === undefined ? "Check" : "Check again"}</Button>
          )}
        </>
      }
    >
      <div className="flex min-h-0 flex-col gap-3 overflow-y-auto">
        <p className="text-xs text-text-2">
          {LOOKS_FOR[kind]}{" "}
          An open table is read with your unsaved changes. Nothing is written.
        </p>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {jobId !== undefined && !check && (
          <OperationProgress label={CHECK_LABEL[kind]} job={job}>{finished ? finished.message : "Reading the tables…"}</OperationProgress>
        )}
        {check && (
          <>
            <p className="text-sm font-medium text-text-0 tabular" aria-live="polite">{sumsOf(check, kind)} <span className="text-xs text-text-2">(checked at {last.at.toLocaleTimeString()})</span></p>
            {fine && <p className="text-xs text-ok">{fine}</p>}
            {rest && <p className="text-xs text-warn">{rest}</p>}
            {byTable(check).map(({ table, links }, i) => (
              <details key={i} open={check.tables.length === 1} className={FOLD}>
                <summary className="cursor-pointer text-sm font-medium text-warn">{table.title} ({formatCount(table.found)})</summary>
                {table.found > links.length && <p className="mt-1 text-xs text-text-2">The first {formatCount(links.length)} are listed.</p>}
                <ul className="mt-2 flex flex-col divide-y divide-line">
                  {links.map((link, n) => (
                    <li key={n}>
                      <button type="button" title="Open the row" onClick={() => go(table, link)} className="block w-full rounded-xs px-1.5 py-1.5 text-left text-xs hover:bg-bg-3">
                        {link.severity && <Badge tone={link.severity === "error" ? "err" : "warn"}>{link.severity}</Badge>}{link.severity && " "}
                        <span className="font-medium text-text-0">{link.name ?? link.key ?? ""}</span> <span className="text-text-2">{linkPlace(link.path)}</span>
                        <span className="block break-words text-text-2">{link.why}</span>
                      </button>
                      {link.npc && <Button className="mb-2 ml-1.5" onClick={() => go(table, link, repair)}>{link.npc.wrong === "gap" ? "Repair the gap…" : link.npc.wrong === "twin" ? "Repair the double number…" : "Repair the numbers…"}</Button>}
                      {link.files.length > 0 && (
                        <details className="mb-1 ml-3 text-xs">
                          <summary className="cursor-pointer text-text-2">The files ({formatCount(link.filesFound)})</summary>
                          {link.filesFound > link.files.length && <p className="mt-1 text-text-2">The first {formatCount(link.files.length)} are listed.</p>}
                          <ul className="mt-1 flex flex-col gap-0.5">
                            {link.files.map((f) => <li key={f} className="font-mono break-all text-text-1" data-selectable>{f}</li>)}
                          </ul>
                        </details>
                      )}
                    </li>
                  ))}
                </ul>
              </details>
            ))}
            {check.idleFound > 0 && (
              <details className={FOLD}>
                <summary className="cursor-pointer text-sm font-medium text-text-1">Not there, but no item, monster or NPC uses them ({formatCount(check.idleFound)})</summary>
                <p className="mt-1 text-xs text-text-2">
                  A list names these files in rows that nothing draws. They are not counted above.{perhaps && ` ${perhaps}`}
                  {check.idleFound > check.idle.length && ` The first ${formatCount(check.idle.length)} are listed.`}
                </p>
                <ul className="mt-1 flex flex-col gap-0.5 text-xs">
                  {check.idle.map((f) => (
                    <li key={f.name} className="font-mono break-all text-text-1" data-selectable>{f.name} <span className="text-text-3">in {f.list}</span></li>
                  ))}
                </ul>
              </details>
            )}
            {check.unusedFound > 0 && (
              <details className={FOLD}>
                <summary className="cursor-pointer text-sm font-medium text-text-1">Not used by a table ({formatCount(check.unusedFound)})</summary>
                <p className="mt-1 text-xs text-text-2">
                  The game&apos;s code can also load a file by its name: this does not say that a file is not needed.{perhaps && ` ${perhaps}`}
                  {check.unusedFound > check.unused.length && ` The first ${formatCount(check.unused.length)} are listed.`}
                </p>
                <ul className="mt-1 flex flex-col gap-0.5 text-xs">
                  {check.unused.map((f) => (
                    <li key={`${f.archiveId}-${f.entry}`} className="font-mono break-all text-text-1" data-selectable>{f.name} <span className="text-text-3">{formatBytes(f.size)}</span></li>
                  ))}
                </ul>
              </details>
            )}
            {check.notChecked.length + check.unread.length > 0 && (
              <details className={FOLD}>
                <summary className="cursor-pointer text-sm font-medium text-text-2">Not checked</summary>
                <ul className="mt-1 flex flex-col gap-1 text-xs text-text-2">
                  {check.notChecked.map(({ target, links }) => (
                    <li key={target}>
                      {TARGET_LABEL[target] ?? target}: {formatCount(links)} {links === 1 ? "link" : "links"}. {target === "map" ? "A map without a name can still be there." : "The table they lead to was not found."}
                    </li>
                  ))}
                  {check.unread.map((u) => (
                    <li key={u.title}><span className="font-mono break-all text-text-1">{u.title}</span>: {u.why}</li>
                  ))}
                </ul>
              </details>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}
