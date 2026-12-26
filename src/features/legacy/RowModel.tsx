// The clip bar of a row's model, on its record page. It picks one of the
// clips that move the row's parts and plays it: each frame poses the parts of the shown document in Rust (`pose`) and
// hands its meshes to the stage. It starts on the idle clip's first frame, still.
// Loaded with the first row that has clips (RecordStage), so the startup chunk keeps its room.

import { useEffect, useState } from "react";
import { api, type MeshBuffers } from "../../lib/api";
import { ClipBar } from "../../components/ClipBar";

const SELECT = "h-7 min-w-0 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none";

/** A clip's file name, without its folders. */
const named = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** `pose`: poses document `modelId` `at` seconds into clip number `clip` and gives that clip's length. `onFrame`: its
 *  meshes in that pose. `drawn`: moves when what is posed changed (a part's mesh was edited): the clip's time is
 *  posed again. `picked`: the clip is the caller's to choose too (the stage's Ready and Attack): its number, and
 *  whether it starts playing; `onPick` then tells it of the one picked here. */
export default function RowModel({ modelId, clips, pose, onFrame, drawn, picked, onPick }: { modelId: number; clips: string[]; pose: (clip: number, at: number) => Promise<number>; onFrame: (modelId: number, buffers: MeshBuffers[]) => void; drawn?: number; picked?: { clip: number; plays: boolean }; onPick?: (clip: number) => void }) {
  const [own, setOwn] = useState(0);
  useEffect(() => setOwn(0), [modelId, clips]);
  const clip = picked && picked.clip < clips.length ? picked.clip : picked ? 0 : own;
  const setClip = (to: number) => (picked ? onPick?.(to) : setOwn(to));
  const name = clips[clip];
  const draw = async (at: number) => {
    const length = await pose(clip, at);
    onFrame(modelId, await api.modelFrame(modelId, null));
    return length;
  };
  return (
    <div className="flex items-center gap-2 border-b border-line bg-bg-1 px-4 py-1.5 text-xs text-text-2">
      <span className="whitespace-nowrap">Clip</span>
      <select aria-label="Clip" className={SELECT} value={clip} onChange={(e) => setClip(Number(e.target.value))}>
        {clips.map((path, i) => (
          <option key={path} value={i} title={path}>
            {named(path)}
          </option>
        ))}
      </select>
      {name && <ClipBar of={`${modelId}:${name}`} draw={draw} drawn={drawn} starts={picked?.plays} />}
    </div>
  );
}
