// The Content Browser's missing-dependency report: what the open map names that its client does not have (files,
// rows with no file, the textures its models and effects draw with), each with the rows that depend on it and a
// button that chooses them; and the terrain textures its terrain detail folder lacks, with their slots. It asks the
// client when it is opened and when the map names another file; it changes nothing.

import { useEffect, useMemo, useState } from "react";
import { ClipboardCopy, MousePointerClick } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { formatCount } from "../../../lib/format";
import { libraryApi } from "../../../lib/legacy/libraryApi";
import { Button } from "../../../components/ui/primitives";
import type { MapSel, WorldDoc } from "../../world/mapModel";
import { fileWord } from "../inspect";
import { useMissingFiles } from "../useMissingFiles";
import { ASKED_AT_ONCE, lineWords, modelsAsked, reportOf, reportText, sequencesAsked, terrainWords, type MissingLine, type TerrainLine } from "./missing";

interface Asked { of: string; textures: Map<string, string[]>; terrain: TerrainLine[]; untold: number; problem: string | null }

/** The textures the client lacks for the map's models and effect sequences, asked in turns of `ASKED_AT_ONCE`. */
function useTextures(archiveId: number, entry: number, doc: WorldDoc): { asked: Asked | null; of: string; total: number } {
  const models = useMemo(() => modelsAsked(doc), [doc]), sequences = useMemo(() => sequencesAsked(doc), [doc]);
  // The terrain's textures are asked with the first turn: a slot given another texture asks again.
  const layers = doc.layers.map((l) => l.texture.toLowerCase()).join("|");
  const of = `${archiveId}:${entry}\n${models.map((m) => `${m.list}|${m.name.toLowerCase()}`).join("\n")}\n${sequences.join(",")}\n${layers}`;
  const [asked, setAsked] = useState<Asked | null>(null);
  useEffect(() => {
    let live = true;
    void (async () => {
      const textures = new Map<string, string[]>();
      let untold = 0, problem: string | null = null, terrain: TerrainLine[] = [];
      try {
        for (let at = 0; at < Math.max(models.length, sequences.length, 1) && live; at += ASKED_AT_ONCE) {
          const some = models.slice(at, at + ASKED_AT_ONCE), effects = sequences.slice(at, at + ASKED_AT_ONCE);
          // A map with no model and no effect is still asked once, for its terrain.
          if (!some.length && !effects.length && at > 0) break;
          const got = await libraryApi.missingTextures(archiveId, entry, some.map((m) => ({ list: m.list, name: m.name })), effects);
          terrain = got.terrain ?? [];
          some.forEach((m, i) => (got.models[i] ? got.models[i]!.length && textures.set(`${m.list}|${m.name.toLowerCase()}`, got.models[i]!) : untold++));
          effects.forEach((s, i) => (got.effects[i] ? got.effects[i]!.length && textures.set(`effects|${s}`, got.effects[i]!) : untold++));
        }
      } catch (e) {
        problem = errorMessage(e);
      }
      if (live) setAsked({ of, textures, terrain, untold, problem });
    })();
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [of]);
  return { asked: asked?.of === of ? asked : null, of, total: models.length + sequences.length };
}

export interface MissingReportProps {
  archiveId: number;
  /** The map's world file in the client. */
  entry: number;
  doc: WorldDoc;
  /** The map, in words, for the copied report. */
  title: string;
  /** Chooses rows of the map: the ones a line is about. Without it the report only reads. */
  take?: (rows: MapSel[]) => void;
  say: (words: string) => void;
}

export default function MissingReport({ archiveId, entry, doc, title, take, say }: MissingReportProps) {
  const files = useMissingFiles(archiveId, doc), { asked, total } = useTextures(archiveId, entry, doc);
  const lines = useMemo(() => reportOf(doc, files.missing, fileWord, asked?.textures ?? new Map()), [doc, files.missing, asked]);
  const unchecked = [
    files.problem ? `the files (${files.problem})` : !files.known ? "the files (still asked)" : null,
    asked?.problem ? `the textures (${asked.problem})` : !asked ? `the textures of ${formatCount(total)} models and effects (still asked)` : asked.untold ? `the textures of ${formatCount(asked.untold)} that are not in the client or do not read` : null,
  ].filter(Boolean).join("; ") || null;
  const terrain = asked?.terrain ?? [], count = lines.length + terrain.length;
  const copy = () => void navigator.clipboard.writeText(reportText(title, lines, doc.effectFile, unchecked, terrain)).then(() => say("The report is copied"), () => say("The report could not be copied"));
  const choose = (l: MissingLine) => take?.(l.rows.map((row) => ({ layer: l.kind.layer, row })));
  return (
    <section aria-label="Missing dependencies" className="flex min-h-0 flex-1 flex-col gap-1">
      <div className="flex shrink-0 flex-wrap items-center gap-2">
        <p role="status" className="min-w-0 flex-1 text-xs text-text-0">
          {count === 0
            ? unchecked ? "Nothing missing so far." : "Nothing this map names is missing from the client."
            : `${formatCount(count)} missing ${count === 1 ? "dependency" : "dependencies"} on this map, in ${formatCount(lines.reduce((n, l) => n + l.rows.length, 0))} rows${terrain.length ? ` and ${formatCount(terrain.reduce((n, l) => n + l.slots.length, 0))} terrain slots` : ""}.`}
          {unchecked && <span className="text-text-2"> Not checked: {unchecked}.</span>}
        </p>
        <Button tone="ghost" icon={ClipboardCopy} onClick={copy} title="Copy the whole report as text">Copy the report</Button>
      </div>
      <ul aria-label="What is missing" className="min-h-0 flex-1 overflow-y-auto">
        {lines.map((l) => (
          <li key={`${l.what}:${l.kind.id}:${l.name.toLowerCase()}`} className="flex items-start gap-2 border-b border-line/50 py-0.5">
            <span className={`mt-0.5 w-16 shrink-0 text-2xs ${l.what === "textures" ? "text-text-2" : "text-warn"}`}>{l.what === "textures" ? "Textures" : l.what === "file" ? "File" : "No file"}</span>
            <span className="min-w-0 flex-1 text-xs break-words text-text-1">{lineWords(l, doc.effectFile)}</span>
            {take && (
              <Button tone="ghost" icon={MousePointerClick} onClick={() => choose(l)} title="Choose these rows on the map: they are shown in the list of placed things, and can be replaced from the library">
                Choose {formatCount(l.rows.length)}
              </Button>
            )}
          </li>
        ))}
        {terrain.map((l) => (
          <li key={`terrain:${l.path.toLowerCase()}`} className="flex items-start gap-2 border-b border-line/50 py-0.5">
            <span className="mt-0.5 w-16 shrink-0 text-2xs text-warn">Terrain</span>
            <span className="min-w-0 flex-1 text-xs break-words text-text-1">{terrainWords(l)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
