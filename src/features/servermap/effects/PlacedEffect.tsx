// The effect placed on the map and chosen, in its card: the map's effect file, the sequence the row plays (and what
// the game plays when the file has no such sequence), another sequence picked for it (one step of the tab's edits),
// the sequence played here, and the file opened in its own tab. Lazy: loaded with the first effect chosen.

import { lazy, Suspense, useEffect, useState } from "react";
import { ExternalLink, Play, Square } from "lucide-react";
import { api, errorMessage, type ModelInfo } from "../../../lib/api";
import { libraryApi, type Sequences } from "../../../lib/legacy/libraryApi";
import type { MapDraft } from "../../../lib/legacy/mapEditApi";
import { mapsApi } from "../../../lib/legacy/mapsApi";
import { modelsApi } from "../../../lib/legacy/modelsApi";
import { Button } from "../../../components/ui/primitives";
import { openEntryEditor } from "../../assets";
import type { WorldDoc } from "../../world/mapModel";
import { withOps } from "../library/replace";
import { played, replaced, sequenceWords } from "./placed";

const EffectPlay = lazy(() => import("../../EffectPlay"));

export interface PlacedEffectProps {
  archiveId: number;
  /** The map's world file in the client. */
  entry: number;
  /** The client's file with the tab's edits drawn over it. */
  doc: WorldDoc;
  row: number;
  /** The SHA-256 of the client's map as the page read it. */
  read: string;
  /** One step of the tab's edits; false when it was refused (and said). */
  write: (next: (d: MapDraft) => MapDraft, about: string) => Promise<boolean>;
}

/** The map's effect file: its sequences' names, and its entry in the client (null: not there). */
function useEffectFile(archiveId: number, entry: number, file: string) {
  const [got, setGot] = useState<{ of: string; sequences?: Sequences; at?: number | null; problem?: string } | null>(null);
  const of = `${archiveId}:${entry}:${file}`;
  useEffect(() => {
    let live = true;
    Promise.all([libraryApi.sequences(archiveId, entry), file ? mapsApi.files(archiveId, [`Effect\\${file}`]) : Promise.resolve([null])]).then(
      ([sequences, [at]]) => live && setGot({ of, sequences, at: at ?? null }),
      (e: unknown) => live && setGot({ of, problem: errorMessage(e) }),
    );
    return () => void (live = false);
  }, [archiveId, entry, file, of]);
  return got?.of === of ? got : null;
}

/** The effect file's document while it plays here, closed when it stops. */
function useOpened(archiveId: number, at: number | null, on: boolean) {
  const [got, setGot] = useState<{ info?: ModelInfo; problem?: string } | null>(null);
  useEffect(() => {
    if (!on || at === null) return setGot(null);
    let live = true, opened: number | null = null;
    modelsApi.effect(archiveId, at).then(
      (info) => {
        if (!live) return void api.modelClose(info.modelId).catch(() => undefined);
        opened = info.modelId;
        setGot({ info });
      },
      (e: unknown) => live && setGot({ problem: errorMessage(e) }),
    );
    return () => {
      live = false;
      if (opened !== null) void api.modelClose(opened).catch(() => undefined);
    };
  }, [archiveId, at, on]);
  return got;
}

export default function PlacedEffect({ archiveId, entry, doc, row, read, write }: PlacedEffectProps) {
  const effect = doc.effects[row], file = useEffectFile(archiveId, entry, doc.effectFile);
  const [playing, setPlaying] = useState(false);
  const opened = useOpened(archiveId, file?.at ?? null, playing);
  if (!effect) return null;
  const names = file?.sequences && !file.sequences.problem ? file.sequences.names : null;
  const now = played(effect.sequence, names ? names.length : null);
  const replace = (sequence: number) => {
    const ops = replaced(doc, row, sequence);
    if (ops.length) void write(withOps(read, ops), `Effect ${row} now plays sequence ${sequenceWords(names ?? [], sequence)}`);
  };
  return (
    <div className="mt-3 border-t border-line pt-2" role="group" aria-label="The effect it plays">
      <h4 className="mb-1 text-2xs font-medium tracking-wide text-text-2 uppercase">Effect</h4>
      <p className="text-2xs text-text-2">
        {doc.effectFile ? `Sequence ${sequenceWords(names ?? [], effect.sequence)} of Effect\\${doc.effectFile}, the map's one effect file.` : "The map names no effect file: the game plays nothing for this row."}
      </p>
      {now?.why && <p className="mt-1 rounded-sm border border-warn/50 bg-warn/10 p-1.5 text-2xs text-text-0" role="note">{now.why}.</p>}
      {(file?.problem ?? file?.sequences?.problem) && <p className="mt-1 text-2xs text-warn" role="note">{file?.problem ?? file?.sequences?.problem}</p>}
      {names && names.length > 0 && (
        <label className="mt-1.5 flex items-center gap-2 text-2xs text-text-2">
          <span className="shrink-0">Plays</span>
          <select
            aria-label="The sequence this effect plays" value={effect.sequence < names.length && effect.sequence >= 0 ? effect.sequence : ""}
            onChange={(e) => e.target.value !== "" && replace(Number(e.target.value))}
            title="Replace: the row plays another sequence of the map's effect file. Where it stands and how it is turned stay. One step: Undo takes it back"
            className="h-6 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-2 px-1 text-xs text-text-0 focus:border-gold/70 focus:outline-none"
          >
            {(effect.sequence >= names.length || effect.sequence < 0) && <option value="">{effect.sequence}: not in the file</option>}
            {names.map((_, i) => <option key={i} value={i}>{sequenceWords(names, i)}</option>)}
          </select>
        </label>
      )}
      <div className="mt-1.5 flex flex-wrap gap-1">
        <Button icon={playing ? Square : Play} disabled={file?.at === null || file?.at === undefined || now?.plays === null || now === null} aria-pressed={playing} onClick={() => setPlaying(!playing)} title="Plays the sequence here, in the studio's own picture of the effect">
          {playing ? "Stop the preview" : "Preview it here"}
        </Button>
        <Button icon={ExternalLink} disabled={file?.at === null || file?.at === undefined} onClick={() => file?.at !== null && file?.at !== undefined && openEntryEditor(archiveId, file.at, "legacy-eft", doc.effectFile)} title="Opens the map's effect file in its own tab: its emitters, textures and values, and its editor">
          Open the effect file
        </Button>
      </div>
      {playing && opened?.problem && <p className="mt-1 text-2xs text-warn" role="note">{opened.problem}</p>}
      {playing && opened?.info && now?.plays !== null && now && (
        <div className="mt-2">
          <Suspense fallback={null}>
            <EffectPlay key={`${opened.info.modelId}:${now.plays}`} info={opened.info} start={now.plays} />
          </Suspense>
        </div>
      )}
    </div>
  );
}
