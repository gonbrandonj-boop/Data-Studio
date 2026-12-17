// The card for files dragged out of a list: "Preparing 12 files…" while they are written, then "Drag these files" when
// the button was let go meanwhile; and the rows' right-click menu. Its own chunk.
import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { Files, X } from "lucide-react";
import { errorMessage, type JobFinished } from "../../lib/api";
import type { Prepare } from "../../lib/dragOut";
import { formatBytes, formatCount } from "../../lib/format";
import { Button, IconButton } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { ContextMenu } from "../table/ContextMenu";
import { dragsOut, type Ended } from "./run";

/** The end of job `jobId`, which the card tells instead of a toast. */
const finished = (jobId: number) =>
  new Promise<JobFinished>((resolve) => {
    useApp.getState().quietJob(jobId);
    const look = () => {
      const end = useApp.getState().jobs[jobId]?.finished;
      if (end) (off(), resolve(end));
    };
    const off = useApp.subscribe(look);
    look();
  });

export const out = dragsOut({
  finished,
  start: (run) => invoke<Ended>("drag_out_start", { run }),
  copy: (run) => invoke<void>("drag_out_copy", { run }),
  forget: (run) => invoke<void>("drag_out_forget", { run }),
  tell: (tone, text) => void useApp.getState().toast(tone, text),
  words: errorMessage,
});

/** The open right-click menu, and what it copies. */
export const useCopyMenu = create<{ x: number; y: number; prepare: Prepare } | null>(() => null);
const closeMenu = () => useCopyMenu.setState(null, true);

const files = (n: number) => `${formatCount(n)} file${n === 1 ? "" : "s"}`;

function Card() {
  const shown = out.shown();
  const job = useApp((s) => (shown?.run ? s.jobs[shown.run.jobId] : undefined));
  if (!shown || (shown.at === "preparing" && !shown.slow)) return null;
  const { run } = shown;
  const size = run && `${files(run.files)}, ${formatBytes(run.bytes)}`;
  const box = "studio-hud fixed bottom-10 left-1/2 z-40 flex max-w-[90%] -translate-x-1/2 items-center gap-3 rounded-md px-3 py-2 text-xs";
  if (shown.at === "preparing")
    return (
      <div role="status" className={box}>
        <span className="text-text-0">Preparing {run ? files(run.files) : "the files"}…</span>
        {job && job.total > 0 && <span className="text-text-2 tabular">{Math.floor((job.done / job.total) * 100)}%</span>}
        <Button onClick={out.close}>Cancel</Button>
      </div>
    );
  return (
    <div role="status" className={`${box} border-gold/60`}>
      <div
        className="flex min-w-0 cursor-grab items-center gap-2"
        title={shown.words ?? "Drag this onto the desktop, a folder in Explorer or another program"}
        onPointerDown={(e) => e.button === 0 && out.grab({ pointerId: e.pointerId, clientX: e.clientX, clientY: e.clientY })}
      >
        <Files size={16} className="shrink-0 text-gold" />
        <span className="shrink-0 font-medium text-text-0">Drag these files</span>
        <span className="shrink-0 text-text-2">{size}</span>
        {shown.words && <span className="truncate text-warn">{shown.words}</span>}
      </div>
      <IconButton icon={X} label="Put these files away" disabled={shown.at === "dragging"} onClick={out.close} />
    </div>
  );
}

export function DragOut() {
  const menu = useCopyMenu();
  return (
    <>
      <Card />
      {menu && (
        <ContextMenu
          label="File menu"
          x={menu.x}
          y={menu.y}
          items={[{ action: "copy", label: "Copy files", shortcut: "Ctrl+C" }]}
          onAction={() => (closeMenu(), void out.copy(menu.prepare))}
          onClose={closeMenu}
        />
      )}
    </>
  );
}
