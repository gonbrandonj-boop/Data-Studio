// An old client's .MLX set list. No client reads it (the words say so); each set is drawn on
// a whole character of the bodies its name gives, a set's part or name is changed or a set added,
// and Save puts the file into the client's change list as one Replace. "Used by" names the lists and sets naming a part.

import { useEffect, useRef, useState } from "react";
import { CircleAlert, Eye, Plus, Save, Undo2 } from "lucide-react";
import { errorMessage, type LookBody } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import { mlxApi, type MlxSet, type MlxView } from "../../lib/legacy/mlxApi";
import { useSaver, type Say } from "../../lib/savers";
import { useApp } from "../../stores/app";
import { Badge, Button, EmptyState } from "../../components/ui/primitives";
import { BodyBar } from "../modelParts";
import { seenOf } from "./OwnFormat";
import { PART_NAMES, addSet, partPath, sameSets, shownSets, usersText, withName, withPart, type MlxDraft } from "./mlxRules";

const UNSAVED = "edits that are not saved";
const FIELD = "h-7 min-w-0 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none";

export default function MlxSets({ tabKey, archiveId, entry }: { tabKey: string; archiveId: number; entry: number }) {
  const [view, setView] = useState<MlxView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sets, setSets] = useState<MlxSet[]>([]);
  const [base, setBase] = useState("");
  const [at, setAt] = useState(0);
  const [body, setBody] = useState<LookBody | null>(null);
  const [users, setUsers] = useState<{ path: string; lines: string[] } | null>(null);
  const [busy, setBusy] = useState(false);
  const toast = useApp((s) => s.toast);
  const typed = useRef<MlxDraft | null>(null);

  const load = () =>
    mlxApi.open(archiveId, entry).then((v) => {
      const left = useApp.getState().drafts[tabKey] as MlxDraft | undefined;
      const shown = shownSets(left, v);
      setView(v);
      setBody((b) => b ?? v.bodies[0] ?? null);
      setSets(shown.sets);
      setBase(shown.base);
      if (left) useApp.getState().setDraft(tabKey, null, UNSAVED);
    });
  useEffect(() => {
    load().catch((e) => setError(errorMessage(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [archiveId, entry]);

  const dirty = view !== null && (base !== view.sha256 || !sameSets(sets, view.sets));
  useEffect(() => {
    useApp.getState().setPending(tabKey, dirty ? UNSAVED : null);
    typed.current = dirty ? { base, sets } : null;
  }, [dirty, base, sets, tabKey]);
  // Only the tab in front is drawn: what is typed stays with the tab when another is picked.
  useEffect(() => () => void (typed.current && useApp.getState().setDraft(tabKey, typed.current, UNSAVED)), [tabKey]);

  /** `say`: Save all's, which is told how it ended. True: it was saved. */
  const save = async (say: Say = toast): Promise<boolean> => {
    const seen = seenOf(archiveId);
    if (seen === null) return say("error", "Only an old client's set list is saved here."), false;
    setBusy(true);
    try {
      const kept = await mlxApi.save(archiveId, seen, entry, base, sets);
      typed.current = null;
      useApp.getState().setPending(tabKey, null);
      // The other tabs on the file are told, as for any Replace; this one shows what it saved.
      keepChanges(kept, tabKey);
      await load();
      say("ok", "Kept in the client's change list: saving the list puts it into data.saf.");
      return true;
    } catch (e) {
      say("error", errorMessage(e), "message");
      return false;
    } finally {
      setBusy(false);
    }
  };
  useSaver(view && !busy ? tabKey : null, async (say) => !dirty || save(say));

  if (error)
    return (
      <EmptyState icon={CircleAlert} title="This set list is not read">
        {error}
      </EmptyState>
    );
  if (!view) return <div className="p-6 text-sm text-text-2">Reading…</div>;
  const set = sets[at];

  const show = async () => {
    try {
      const t = await mlxApi.target(archiveId, entry, at, body, dirty ? sets : null);
      useApp.getState().openAsset("model", t.archiveId, t.entry, t.title, { parts: t.parts, alpha: t.alpha ?? undefined });
    } catch (e) {
      toast("error", errorMessage(e), "message");
    }
  };
  const usedBy = async (path: string) => {
    try {
      setUsers({ path, lines: usersText(await mlxApi.users(archiveId, path)) });
    } catch (e) {
      setUsers({ path, lines: [errorMessage(e)] });
    }
  };
  const revert = () => (setSets(view.sets), setBase(view.sha256), setAt((i) => Math.min(i, Math.max(view.sets.length - 1, 0))));

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2">
        <span className="truncate text-sm font-semibold text-text-0" title={view.title}>
          {view.title}
        </span>
        <Badge>{view.form ?? "0 bytes"}</Badge>
        <div className="ml-auto flex items-center gap-2">
          <Button icon={Plus} disabled={view.form === null} onClick={() => (setSets(addSet(sets, view.second)), setAt(sets.length))}>
            Add a set
          </Button>
          <Button icon={Undo2} disabled={!dirty || busy} onClick={revert}>
            Take the file's sets
          </Button>
          <Button icon={Save} disabled={!dirty || busy} onClick={() => void save()}>
            Save into the change list
          </Button>
        </div>
      </div>
      <p className="border-b border-line px-3 py-1.5 text-xs text-text-2">{view.words}</p>
      {view.bodies.length > 0 && body && <BodyBar body={body} raceOnly={false} onChange={setBody} bodies={view.bodies} />}
      <div className="flex min-h-0 flex-1">
        <ul aria-label="Sets" className="w-56 shrink-0 overflow-auto border-r border-line py-1">
          {sets.map((s, i) => (
            <li key={i}>
              <button type="button" aria-current={i === at} className={`w-full truncate px-3 py-1 text-left text-sm ${i === at ? "bg-bg-3 text-text-0" : "text-text-1 hover:bg-bg-2"}`} onClick={() => setAt(i)}>
                {s.id} {s.name || "(no name)"}
                {view.sets[i] === undefined && " · new"}
              </button>
            </li>
          ))}
        </ul>
        {set ? (
          <div className="min-w-0 flex-1 overflow-auto p-3">
            <div className="mb-3 flex items-center gap-2 text-xs text-text-2">
              <span>Set {set.id}</span>
              <label className="flex items-center gap-1.5">
                Name
                <input className={FIELD} value={set.name} onChange={(e) => setSets(withName(sets, at, e.target.value))} />
              </label>
              <Button icon={Eye} disabled={!body} onClick={() => void show()}>
                Show on the character
              </Button>
            </div>
            <table className="text-sm">
              <thead className="text-left text-xs text-text-2">
                <tr>
                  <th className="pr-2 font-normal">Part</th>
                  <th className="pr-2 font-normal">Texture</th>
                  <th className="pr-2 font-normal">Mesh</th>
                  {view.second && <th className="pr-2 font-normal">Number</th>}
                  <th />
                </tr>
              </thead>
              <tbody>
                {set.parts.map((p, j) => (
                  <tr key={j}>
                    <td className="pr-2 text-xs text-text-2">{PART_NAMES[j]}</td>
                    <td className="pr-2 py-0.5">
                      <input aria-label={`${PART_NAMES[j]} texture`} className={FIELD} value={p.texture} onChange={(e) => setSets(withPart(sets, at, j, "texture", e.target.value))} />
                    </td>
                    <td className="pr-2 py-0.5">
                      <input aria-label={`${PART_NAMES[j]} mesh`} className={FIELD} value={p.mesh} onChange={(e) => setSets(withPart(sets, at, j, "mesh", e.target.value))} />
                    </td>
                    {view.second && (
                      <td className="pr-2 py-0.5">
                        <input aria-label={`${PART_NAMES[j]} number`} type="number" min={0} className={`${FIELD} w-20`} value={p.number ?? 0} onChange={(e) => setSets(withPart(sets, at, j, "number", e.target.value))} />
                      </td>
                    )}
                    <td className="py-0.5">
                      <Button disabled={!p.mesh} onClick={() => void usedBy(partPath(view.title, "mesh", p.mesh))}>
                        Used by
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {users && (
              <div role="status" className="mt-3 text-xs text-text-1">
                <div className="text-text-2">{users.path} is named by:</div>
                <ul className="mt-1 list-disc pl-5">
                  {users.lines.map((l) => (
                    <li key={l}>{l}</li>
                  ))}
                </ul>
              </div>
            )}
          </div>
        ) : (
          <div className="p-6 text-sm text-text-2">{view.form === null ? "This file holds no set." : "Pick a set."}</div>
        )}
      </div>
    </div>
  );
}
