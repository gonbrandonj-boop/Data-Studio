// The three windows of More on an old server's monsters, each in its own chunk.
import { lazy } from "react";
import type { TableInfo } from "../../lib/api";
import type { MonsterWindow } from "../table/MoreMenu";

const MonsterScript = lazy(() => import("./MonsterScript"));
const MonsterCompare = lazy(() => import("./MonsterCompare"));
const MonsterMake = lazy(() => import("./MonsterMake"));

export default function MonsterWindows({ info: { tableId, archiveId, schemaId }, window, onClose }: { info: TableInfo; window: MonsterWindow; onClose: () => void }) {
  if (window === "make") return <MonsterMake tableId={tableId} archiveId={archiveId} onClose={onClose} />;
  return window === "script" ? <MonsterScript tableId={tableId} ep8={schemaId === "MONS"} onClose={onClose} /> : <MonsterCompare tableId={tableId} onClose={onClose} />;
}
