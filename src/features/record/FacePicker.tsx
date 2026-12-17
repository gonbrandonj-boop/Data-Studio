// The face picker of an NPC's record editor: every face the game finds (faces.ts, one lookup for each opening), each as
// its picture with its number; a click puts that number in the Portrait model (npcPick.ts). A picture is made when its tile
// comes into view, a few at a time. `client`: the old client whose own faces are offered.

import { useEffect, useMemo, useRef, useState } from "react";
import { errorMessage } from "../../lib/api";
import { TextInput } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { facesOf, type Faces } from "./faces.ts";
import { faceList } from "./npcPick.ts";

/** Pictures asked for at once. */
const AT_ONCE = 6;

/** `current`: the Portrait model as the field holds it. */
export default function FacePicker({ client, current, onPick, onClose }: { client: number; current: string | undefined; onPick: (face: number) => void; onClose: () => void }) {
  const [found, setFound] = useState<Faces | null>(null);
  const faces = useMemo(() => (found ? faceList(found.models) : null), [found]);
  const [why, setWhy] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  // A face's picture, or null when it has none that decodes.
  const [pictures, setPictures] = useState<ReadonlyMap<number, string | null>>(new Map());
  const grid = useRef<HTMLDivElement>(null);
  const ask = useRef<(face: number) => void>(() => {});

  useEffect(() => {
    let live = true;
    facesOf(client).then((got) => live && setFound(got), (e: unknown) => live && setWhy(errorMessage(e)));
    return () => void (live = false);
  }, [client]);
  useEffect(() => {
    if (!found) return;
    let live = true;
    let running = 0;
    const urls: string[] = [];
    const asked = new Set<number>();
    const queue: number[] = [];
    const next = async (): Promise<void> => {
      const face = queue.shift();
      if (face === undefined || !live) return void running--;
      const png = await found.picture(face).catch(() => null);
      if (!live) return; // closed meanwhile: no picture is made, so none is left behind
      const url = png && URL.createObjectURL(new Blob([png], { type: "image/png" }));
      if (url) urls.push(url);
      setPictures((old) => new Map(old).set(face, url));
      return next();
    };
    ask.current = (face) => {
      if (asked.has(face)) return;
      asked.add(face);
      queue.push(face);
      if (running < AT_ONCE) void (running++, next());
    };
    return () => {
      live = false;
      urls.forEach((u) => URL.revokeObjectURL(u));
    };
  }, [found]);
  const shown = useMemo(() => (faces ?? []).filter((n) => String(n).includes(query.trim())), [faces, query]);
  useEffect(() => {
    if (faces) grid.current?.querySelector<HTMLElement>('[aria-pressed="true"]')?.scrollIntoView({ block: "center" });
  }, [faces]);
  useEffect(() => {
    const seen = new IntersectionObserver(
      (tiles) => tiles.filter((t) => t.isIntersecting).forEach((t) => (seen.unobserve(t.target), ask.current(Number((t.target as HTMLElement).dataset.face)))),
      { root: grid.current },
    );
    grid.current?.querySelectorAll("[data-face]").forEach((tile) => seen.observe(tile));
    return () => seen.disconnect();
  }, [shown, found]);

  return (
    <Modal title="Choose a face" onClose={onClose} width={640}>
      <div className="flex flex-col gap-3 text-xs">
        <div className="flex items-center gap-3">
          <TextInput autoFocus value={query} onChange={(e) => setQuery(e.target.value)} inputMode="numeric" placeholder="A number" aria-label="Find a face by its number" className="w-36" />
          <p className="text-text-2" aria-live="polite">
            {why ?? (faces === null ? "Looking for faces…" : `${faces.length} faces in this client · now ${current || "none"}. Click one to use it as the Portrait model, which is the NPC's body too.`)}
          </p>
        </div>
        <div ref={grid} role="group" aria-label="Faces" className="grid max-h-[55vh] grid-cols-[repeat(auto-fill,minmax(72px,1fr))] gap-2 overflow-y-auto p-0.5">
          {shown.map((face) => {
            const url = pictures.get(face);
            const on = String(face) === current;
            return (
              <button
                key={face}
                type="button"
                data-face={face}
                aria-pressed={on}
                aria-label={`Face ${face}`}
                title={url === null ? `Face ${face}: its picture does not decode` : `Face ${face}`}
                onClick={() => (onPick(face), onClose())}
                className={`flex flex-col items-center gap-1 rounded-sm border p-1 hover:border-gold ${on ? "border-gold bg-gold/15" : "border-line-strong bg-bg-2"}`}
              >
                <span className="flex h-16 w-16 items-center justify-center bg-bg-1">
                  {url ? <img src={url} alt="" className="h-full w-full object-fill" /> : <span className="text-text-3">{url === null ? "No picture" : "…"}</span>}
                </span>
                <span className={`font-mono tabular ${on ? "text-gold-strong" : "text-text-1"}`}>{face}</span>
              </button>
            );
          })}
        </div>
        {faces !== null && shown.length === 0 && <p className="text-text-2">{faces.length === 0 ? "This client has no face in interface\\NpcFace." : `No face has a number with ${query.trim()}.`}</p>}
      </div>
    </Modal>
  );
}
