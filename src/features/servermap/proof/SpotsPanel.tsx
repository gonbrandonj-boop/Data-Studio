// Camera spots: named views of the map, kept in its own folder. One click flies there; "Keep this view" adds the
// camera's view as it is.
import { useEffect, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { Button, TextInput } from "../../../components/ui/primitives";
import { proofApi, type Spot } from "./proofApi";
import type { ProofProps } from "./shared";

export default function SpotsPanel(p: ProofProps) {
  const { map, handle } = p;
  const [spots, setSpots] = useState<Spot[] | null>(null);
  const [name, setName] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    proofApi.spots(map).then((s) => live && setSpots(s), (x: unknown) => live && setProblem(errorMessage(x)));
    return () => void (live = false);
  }, [map]);
  const run = (work: Promise<Spot[]>) => {
    setBusy(true);
    setProblem(null);
    work.then(setSpots, (x: unknown) => setProblem(errorMessage(x))).finally(() => setBusy(false));
  };
  const keep = () => {
    const camera = handle.current?.camera;
    if (!camera) return;
    const { x, y, z } = camera.position, q = camera.quaternion;
    // Three's z is the game's -z.
    run(proofApi.spotAdd(map, name, [x, y, -z], [q.x, q.y, q.z, q.w]).then((s) => (setName(""), s)));
  };
  const go = (s: Spot) => {
    const stage = handle.current;
    if (!stage) return;
    // A spot is a place and a direction: it is shown as it was kept, in perspective and not walking (the size of an
    // orthographic picture is not kept, and walking would put the eyes back on the ground).
    stage.setWalk(false);
    stage.setProjection("perspective");
    stage.camera.position.set(s.at[0], s.at[1], -s.at[2]);
    stage.camera.quaternion.set(...s.turn).normalize();
    stage.camera.updateMatrixWorld();
    stage.draw();
  };
  return (
    <div className="flex flex-col gap-1.5">
      <form className="flex items-center gap-1" onSubmit={(e) => (e.preventDefault(), keep())}>
        <TextInput className="h-7 min-w-0 flex-1" placeholder="Name of this view" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} aria-label="Name of the camera spot" />
        <Button icon={Plus} type="submit" disabled={busy || !name.trim()} title="Keeps the camera's view under this name">Keep this view</Button>
      </form>
      {problem && <p role="alert" className="text-2xs break-words text-err">{problem}</p>}
      {spots?.length === 0 && <p className="text-2xs text-text-2">No spot is kept for this map yet.</p>}
      {!!spots?.length && (
        <ul aria-label="Camera spots" className="max-h-48 overflow-y-auto">
          {spots.map((s) => (
            <li key={s.id} className="flex items-center gap-1">
              <button type="button" className="min-w-0 flex-1 truncate rounded-sm px-1 text-left hover:bg-bg-3" title={`At ${Math.round(s.at[0])}, ${Math.round(s.at[2])}`} onClick={() => go(s)}>
                {s.name}
              </button>
              <button type="button" aria-label={`Take out ${s.name}`} disabled={busy} className="rounded-sm p-1 text-text-2 hover:bg-bg-3 hover:text-err" onClick={() => run(proofApi.spotRemove(map, s.id))}>
                <Trash2 size={12} />
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
