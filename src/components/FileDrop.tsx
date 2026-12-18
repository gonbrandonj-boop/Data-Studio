import { useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { FileDown } from "lucide-react";
import { errorMessage } from "../lib/api";
import { droppedTables, TABLE_FILES_TEXT } from "../lib/droppedTables";
import { isOwnDrag } from "../lib/dragOut";
import { useApp } from "../stores/app";
import { clientPath, clientPaths, clientTitle } from "../features/legacy/clients";

/** What was dropped, opened by the legacy code it needs, loaded when it lands. That code not loading leaves nothing
 *  unsaid: the table files open as before and every other path is named as left out. */
const dropped = (paths: string[]): Promise<void> =>
  import("../features/legacy/actions").then(
    (m) => m.openDroppedFiles(paths),
    (e: unknown) => {
      const { toast, openDropped } = useApp.getState();
      toast("error", `The code that opens a dropped client or folder did not load (${errorMessage(e)}): table files open as before; drop the rest again`, "message");
      return openDropped(paths);
    },
  );

/** Files dragged from Windows onto the window: an old client's data.sah or data.saf opens it, a folder named Data opens as
 *  extracted files, a table file opens in the table editor; on a client's page its Client and Server roots take a drop. */
export function FileDrop() {
  const [over, setOver] = useState<string[] | null>(null);
  useEffect(() => {
    const sub = getCurrentWebview().onDragDropEvent(({ payload }) => {
      // Files dragged out of this window land nowhere in it.
      if ((payload.type === "enter" || payload.type === "drop") && isOwnDrag(payload.paths)) return;
      if (payload.type === "enter") {
        setOver([...clientPaths(payload.paths).map(clientTitle), ...droppedTables(payload.paths.filter((p) => !clientPath([p]))).names]);
      } else if (payload.type !== "over") setOver(null);
      if (payload.type === "drop") void dropped(payload.paths);
    });
    return () => void sub.then((un) => un());
  }, []);
  if (!over) return null;
  return (
    <div className="pointer-events-none fixed inset-2 z-50 flex flex-col items-center justify-center gap-3 rounded-md border-2 border-dashed border-gold/70 bg-bg-0/95">
      <FileDown size={34} strokeWidth={1.4} className={over.length ? "text-gold" : "text-text-3"} />
      <div className="max-w-[80%] truncate text-[17px] font-medium text-text-0">{over.length ? `Drop to open ${over.join(", ")}` : `Drop here: a client's data.sah, data.saf or data.spk, a folder named Data, a picture, ${TABLE_FILES_TEXT}`}</div>
      <div className="max-w-[80%] text-center text-xs text-text-2">On an old client's page, what is dropped on its Client root is added after one question, and a folder dropped on its Server root is linked.</div>
    </div>
  );
}
