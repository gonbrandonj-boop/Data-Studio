// What a save of a table says: where it went, what was kept, when the game gets it. Loaded when a table was saved, so the
// startup chunk holds none of its words.
import type { TableInfo } from "../../lib/api";
import { formatBytes } from "../../lib/format";
import { savedIntoClient } from "../../lib/legacy/clientSaved";
import { isServerMap } from "../../lib/tableNames";
import { useApp, type SaveOutcome } from "../../stores/app";
import { SERVER_AT_START } from "../legacy/route";
import { isArchivePath } from "../reviewAll/rules";
import { warningText } from "./issueList";

type Result = Extract<SaveOutcome, { ok: true }>["result"];

/** The other tables of one action, saved in the same change. */
const together = ({ tables: ids }: Result): string => {
  const { tables } = useApp.getState();
  const names = (ids ?? []).flatMap((id) => (tables[id] ? [tables[id].title.split(/[\\/]/).pop()] : []));
  return names.length ? ` Saved with it, as they were changed in one step: ${names.join(", ")}.` : "";
};

export function savedWords(info: TableInfo, result: Result): ["warn" | "ok", string] {
  const { size, warnings, already, backups, oldServer } = result;
  const tone = warnings.length ? "warn" : "ok";
  const bytes = formatBytes(size);
  // An extracted folder has no data.sah: the save says whose files get it. A client that is gone is said as an archive.
  const folder = !isArchivePath(useApp.getState().archives[info.archiveId]?.path ?? "data.sah");
  if (!info.file) return [tone, savedIntoClient(info.title, bytes, result.files, warnings, folder) + warningText(warnings, already)];
  // A file of an old server's Data folder is kept in its client's place, named in full, and so is a map's.
  const kept = backups?.length ? ` As you opened it, it is kept in ${backups.map((b) => (oldServer || isServerMap(info.schemaId) ? b : b.split(/[\\/]/).pop())).join(" and ")}.` : "";
  return [tone, `Saved ${info.title} (${bytes}, verified by reading it again).${oldServer ? ` ${SERVER_AT_START}` : ""}${kept}${together(result)}${warningText(warnings, already)}`];
}
