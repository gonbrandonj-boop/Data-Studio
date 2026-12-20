// Versions: the saved copies of the map, newest first. One chosen is compared with the map now, half by half, and the
// halves ticked are brought back: the server map as an edit to save, the client's map in the change list. A snapshot
// is a copy taken by hand and named: it holds both halves and stays when the oldest saves' copies go.

import { useEffect, useState } from "react";
import { Camera, RotateCcw } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { worldApi, type BroughtBack, type Compared, type Entry, type Half, type Kept, type MapRef } from "../../lib/legacy/worldApi";
import { useApp } from "../../stores/app";
import { Button, TextInput, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { changeLines, HALF_NAMES, halvesOf, keptWords, trimQuestion, trimWhy, whenText } from "./worldWords";

export default function VersionsDialog({ map, clientHeld, onBack, onClose }: { map: MapRef; clientHeld: boolean; onBack: (r: BroughtBack) => void; onClose: () => void }) {
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [chosen, setChosen] = useState<number | null>(null);
  const [compared, setCompared] = useState<Compared[] | null>(null);
  const [halves, setHalves] = useState<Half[]>(["server", "client"]);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState(""), [told, setTold] = useState<string | null>(null);
  // What the history holds on the disk, read again after each change to it; and how many saves a trim leaves.
  const [kept, setKept] = useState<Kept | null>(null), [keep, setKeep] = useState("50");
  const { tableId, archiveId, entry } = map;
  /** A change to the snapshots: the history as it is after, or why it was refused (nothing changed then). */
  const snapshots = async (run: () => Promise<Entry[]>, done: string) => {
    setBusy(true);
    setProblem(null);
    setTold(null);
    try {
      setEntries(await run());
      setTold(done);
      return true;
    } catch (x) {
      setProblem(errorMessage(x));
      return false;
    } finally {
      setBusy(false);
    }
  };
  const take = async () => (await snapshots(() => worldApi.snapshot(map, name), `The snapshot "${name.trim()}" is kept.`)) && setName("");
  const picked = entries?.find((e) => e.id === chosen);
  useEffect(() => {
    let live = true;
    worldApi.kept({ tableId, archiveId, entry }).then((k) => live && setKept(k), () => live && setKept(null));
    return () => void (live = false);
  }, [tableId, archiveId, entry, entries]);
  const keepN = /^\d+$/.test(keep.trim()) ? Number(keep.trim()) : NaN;
  const trimOff = trimWhy(keepN, kept);
  const trim = () => {
    if (!kept || trimOff) return;
    useApp.getState().askConfirm({
      ...trimQuestion(keepN, kept),
      onYes: () => {
        setBusy(true);
        setProblem(null);
        setTold(null);
        worldApi
          .trim(map, keepN)
          .then(async (after) => {
            setKept(after);
            if (chosen !== null) setChosen(null);
            setTold(`The older saves are removed: ${after.records} saves are kept.`);
            // The list before the trim names saves that are gone: with no list read again, none is shown.
            setEntries(await worldApi.history(map).catch((x: unknown) => (setProblem(`The older saves are removed, but the list could not be read again: ${errorMessage(x)}`), null)));
          })
          .catch((x: unknown) => setProblem(errorMessage(x)))
          .finally(() => setBusy(false));
      },
    });
  };
  useEffect(() => {
    let live = true;
    worldApi.history({ tableId, archiveId, entry }).then((e) => live && setEntries(e), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, archiveId, entry]);
  useEffect(() => {
    let live = true;
    setCompared(null);
    if (chosen !== null)
      worldApi.compare({ tableId, archiveId, entry }, chosen).then((c) => live && setCompared(c), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, archiveId, entry, chosen]);

  const shown = compared?.filter((c) => halves.includes(c.half)) ?? [];
  const why =
    chosen === null ? "Choose a version first"
    : !shown.length ? "Tick a half this version has"
    : clientHeld && shown.some((c) => c.half === "client") ? "The client's map has edits that are not saved here: save or undo them first"
    : null;
  const bringBack = async () => {
    if (chosen === null) return;
    setBusy(true);
    setProblem(null);
    try {
      onBack(await worldApi.bringBack(map, chosen, shown.map((c) => c.half), clientHeld));
      onClose();
    } catch (x) {
      setProblem(errorMessage(x));
    } finally {
      setBusy(false);
    }
  };
  const footer = (
    <>
      <Button tone="ghost" onClick={onClose}>Close</Button>
      <WithReason reason={why}>
        <Button icon={RotateCcw} disabled={busy || why !== null} onClick={() => void bringBack()}>Bring back</Button>
      </WithReason>
    </>
  );
  return (
    <Modal title="Versions" width={820} onClose={onClose} footer={footer}>
      <div className="flex min-h-0 gap-3">
        <div className="flex w-64 shrink-0 flex-col gap-2">
          <form className="flex flex-col gap-1" onSubmit={(x) => (x.preventDefault(), void take())}>
            <label className="text-sm text-text-1" htmlFor="snapshot-name">A snapshot of the map as saved now</label>
            <div className="flex gap-1.5">
              <TextInput id="snapshot-name" aria-label="The snapshot's name" placeholder="Its name" maxLength={80} value={name} onChange={(e) => setName(e.target.value)} />
              <WithReason reason={name.trim() ? null : "Type the snapshot's name first"}>
                <Button type="submit" icon={Camera} disabled={busy || !name.trim()}>Take</Button>
              </WithReason>
            </div>
            <p className="text-2xs text-text-2">Edits not saved yet are not in it. It is kept in the studio's own folder, not in the game's files, and stays when the oldest saves' copies go.</p>
          </form>
          {told && <p role="status" className="text-2xs text-ok">{told}</p>}
          <p className="text-sm text-text-1">Each copy the map's saves kept, newest first.</p>
          {!entries && !problem && <p role="status" className="text-sm text-text-1">Reading…</p>}
          {entries?.length === 0 && <p className="text-sm text-text-1">No copy is kept yet.</p>}
          <ul role="listbox" aria-label="Versions" className="divide-y divide-line overflow-y-auto rounded-sm border border-line">
            {entries?.map((e) => (
              <li key={e.id} role="option" aria-selected={chosen === e.id}>
                <button type="button" onClick={() => setChosen(e.id)} className={`flex w-full flex-col items-start px-3 py-1.5 text-left text-sm ${chosen === e.id ? "bg-bg-3 text-text-0" : "text-text-1 hover:bg-bg-2"}`}>
                  {e.name && <span className="font-medium text-gold">{e.name}</span>}
                  <span>{whenText(e.at)}</span>
                  <span className="text-2xs text-text-2">{e.name ? `Snapshot: ${halvesOf(e).map((h) => HALF_NAMES[h]).join(" and ")}` : `${halvesOf(e).map((h) => HALF_NAMES[h]).join(" and ")} saved`}</span>
                </button>
              </li>
            ))}
          </ul>
          {kept && (
            <div role="group" aria-label="What is kept" className="flex flex-col gap-1 text-2xs text-text-2">
              <p>{keptWords(kept)}</p>
              <div className="flex items-center gap-1.5">
                <label htmlFor="keep-saves">Keep only the last</label>
                <TextInput id="keep-saves" aria-label="How many saves to keep" className="w-14" inputMode="numeric" value={keep} onChange={(e) => setKeep(e.target.value)} />
                <span>saves</span>
                <WithReason reason={trimOff}>
                  <Button tone="danger" disabled={busy || trimOff !== null} onClick={trim}>Remove the older</Button>
                </WithReason>
              </div>
            </div>
          )}
        </div>
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
          {chosen === null && <p className="text-sm text-text-1">Choose a version to compare it with the map now.</p>}
          {picked?.name && (
            <div className="flex items-center gap-2 text-sm">
              <span className="min-w-0 flex-1 truncate text-text-0">Snapshot: {picked.name}</span>
              <Button tone="ghost" disabled={busy} title="It becomes a copy like any save's, which goes with the oldest when the history is full. Its files are not removed now." onClick={() => void snapshots(() => worldApi.snapshotName(map, picked.id, ""), `"${picked.name}" is no snapshot any more: it is a copy like any save's.`)}>
                Not a snapshot
              </Button>
            </div>
          )}
          {chosen !== null && !compared && !problem && <p role="status" className="text-sm text-text-1">Comparing…</p>}
          {compared?.length === 0 && <p className="text-sm text-text-1">Neither half of the map can be compared now.</p>}
          {compared?.map((c) => (
            <section key={c.half} className="flex flex-col gap-1">
              <label className="flex items-center gap-2 text-sm font-medium text-text-0">
                <input type="checkbox" checked={halves.includes(c.half)} onChange={() => setHalves((h) => (h.includes(c.half) ? h.filter((x) => x !== c.half) : [...h, c.half]))} />
                {HALF_NAMES[c.half]}: from this version to now
              </label>
              <ul className="ml-2 list-disc pl-4 text-xs text-text-1" data-selectable>
                {changeLines(c.changes, c.more).map((line, i) => <li key={i}>{line}</li>)}
              </ul>
            </section>
          ))}
        </div>
      </div>
    </Modal>
  );
}
