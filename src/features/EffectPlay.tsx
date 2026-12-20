// An effect plays in its viewer: the emitters of effectMath.ts drawn with the file's own
// textures, meshes and blends. A picture, not a proof: it is the studio's, and the window says so.

import { useEffect, useMemo, useRef, useState } from "react";
import { Maximize } from "lucide-react";
import { errorMessage, type ModelInfo } from "../lib/api";
import { ClipBar } from "../components/ClipBar";
import { IconButton } from "../components/ui/primitives";
import { lengthOf } from "./effectMath.ts";
import { Stage, notesOf, partsOf, readFiles, type Files, type Sequence, type Summary } from "./effectStage.ts";

/** An effect as the editor has it now, played in the place of the file's. */
interface Edited {
  records: Summary[];
  sequences: Sequence[];
  /** The textures the file does not name yet, by their number. */
  pictures: Files["textures"];
  chosen: number;
  onChoose: (sequence: number) => void;
}

/** Every texture and mesh of the file: an edited emitter can show any of them. */
const ALL = (info: ModelInfo): Summary[] => {
  const textureFrames = info.textures.map((_, i) => i);
  const none = { textureFrames: [], blend: { drawnAs: null }, depthWrite: false } as unknown as Summary;
  return [{ ...none, mesh: null, textureFrames }, ...info.meshRefs.map((_, mesh) => ({ ...none, mesh }))];
};

/** `info`: an effect's document (an .EFT's, not a .3DE's or a .Seff's). `hidden`: the emitters (by their number in the
 *  file) left out of the picture. `start`: the sequence it opens on. */
export default function EffectPlay({ info, edited, hidden, start }: { info: ModelInfo; edited?: Edited; hidden?: ReadonlySet<number>; start?: number }) {
  const records = edited?.records ?? ((info.effect?.records ?? []) as Summary[]);
  const sequences = edited?.sequences ?? ((info.effect?.sequences ?? []) as Sequence[]);
  const [own, setOwn] = useState(sequences.length ? Math.min(Math.max(start ?? 0, 0), sequences.length - 1) : -1);
  const [chosen, setChosen] = edited ? [edited.chosen, edited.onChoose] : [own, setOwn];
  const editing = edited !== undefined;
  const seen = useRef<number | null>(null); // the sequence the camera went to
  const [files, setFiles] = useState<Files | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [cut, setCut] = useState(false);
  const host = useRef<HTMLDivElement>(null);
  const stage = useRef<Stage | null>(null);

  useEffect(() => {
    let live = true;
    void readFiles(info, editing ? ALL(info) : ((info.effect?.records ?? []) as Summary[]), () => live).then(
      (f) => live && setFiles(f),
      (e) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [info, editing]);
  const pictures = edited?.pictures;
  const shown = useMemo(() => files && (pictures?.size ? { ...files, textures: new Map([...files.textures, ...pictures]) } : files), [files, pictures]);
  const parts = useMemo(() => (shown ? partsOf(records, sequences[chosen], shown, hidden) : []), [shown, chosen, edited?.records, edited?.sequences, hidden]); // eslint-disable-line react-hooks/exhaustive-deps
  // An emitter switched off or on leaves the camera where it is, as an edit does.
  const stays = editing || hidden !== undefined;

  // Both run before the clip bar's first draw, which waits for its queue.
  useEffect(() => {
    if (!files || !host.current) return;
    try {
      stage.current = new Stage(host.current, "The effect, as the studio draws it", () => setCut(true));
    } catch (e) {
      return setError(errorMessage(e));
    }
    return () => {
      stage.current?.dispose();
      stage.current = null;
      seen.current = null;
    };
  }, [files]);
  useEffect(() => {
    setCut(false);
    stage.current?.show(parts, stays && seen.current === chosen); // an edit leaves the camera where it is
    if (parts.length) seen.current = chosen;
  }, [parts]); // eslint-disable-line react-hooks/exhaustive-deps
  const notes = useMemo(() => notesOf(parts, (sequences[chosen]?.entries ?? records).length), [parts]); // eslint-disable-line react-hooks/exhaustive-deps

  const draw = async (at: number, live: () => boolean) => {
    await stage.current?.to(at, live);
    return lengthOf(parts);
  };
  return (
    <section className="mb-5 flex flex-col rounded-sm border border-line">
      <div className="media-tools text-xs text-text-2">
        <select aria-label="What plays" className="h-7 max-w-64 min-w-0 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none" value={chosen} onChange={(e) => setChosen(Number(e.target.value))}>
          {sequences.map((s, i) => (
            <option key={i} value={i}>
              Sequence {i}
              {s.name.text ? `: ${s.name.text}` : ""}
            </option>
          ))}
          <option value={-1}>All emitters at once</option>
        </select>
        {files && <ClipBar of={`${info.modelId}:${chosen}`} draw={draw} drawn={stays ? parts : undefined} />}
        <div className="flex-1" />
        <IconButton icon={Maximize} label="Fit" onClick={() => stage.current?.fit()} />
      </div>
      <div ref={host} className="h-[clamp(230px,44vh,560px)] min-h-0 overflow-hidden" />
      <p className="media-readout px-3 py-2 text-2xs">
        The studio's own picture, worked out from the game's rules: the game may show it otherwise. It starts empty: press Play.
        {!files && !error && " Reading its textures and meshes…"}
        {files && files.missing.length > 0 && <span className="text-warn"> Not found, so drawn in plain white or without its mesh, as the game does: {files.missing.join(", ")}.</span>}
        {notes.map((note) => (
          <span key={note} className="text-warn">
            {" "}
            {note}
          </span>
        ))}
        {cut && <span className="text-warn"> It has more pictures at once than the studio draws: some are left out.</span>}
        {error && <span className="text-err"> {error}</span>}
      </p>
    </section>
  );
}
