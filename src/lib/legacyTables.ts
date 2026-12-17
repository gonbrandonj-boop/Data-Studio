// An old client's tables and character lists open in the table editor through the studio's own layout
// (`tables/legacy_layout.rs`) and are saved in their own form only.

import type { LabelTarget, TableInfo } from "./api";
import { isServerMap } from "./tableNames.ts";
/** Their kinds in the format registry (`registry_legacy.rs`); the last three are the cloak lists. */
export const LEGACY_TABLES = ["legacy-sdata", "legacy-mon", "legacy-itm", "legacy-mlt", "legacy-alt", "legacy-pc", "legacy-ctl", "legacy-dat"];

/** An old client's emblem list: a `.dat` under `cloak\emblem\` only, as `.dat` is generic
 * (`raw_file::schema_of_path`). */
const isEmblemList = (path: string) => /(^|[\\/])cloak[\\/]emblem[\\/][^\\/]+\.dat$/i.test(path);
/** Whether an archive entry of the registry kind `formatId` at `path` opens in the table editor as an old client's
 * table: a `.dat` only as the client's emblem list. */
export const opensAsLegacyTable = (formatId: string, path: string) =>
  LEGACY_TABLES.includes(formatId) && (formatId !== "legacy-dat" || isEmblemList(path));
/** Whether the table `t` is Episode 8's monsters, read from DBMonsterData.SData with a DBMonsterText_*.SData. */
export const isEp8Monsters = (t: Pick<TableInfo, "schemaId" | "file" | "title">): boolean =>
  t.schemaId === "MONS" && /^DBMonster(Data|Text)(?![a-z])/i.test((t.file ?? t.title).split(/[\\/]/).pop()!);

type Archives = { archives: Record<number, { client?: { version?: number } | null } | undefined> };

/** Whether the table `t` is an Episode 8 client's, by that client's index. An older client's is not, nor a file of the disk, whose
 *  episode is not known. */
export const isEpisode8 = (s: Archives, t: Pick<TableInfo, "archiveId">): boolean => s.archives[t.archiveId]?.client?.version === 1;

/** A character file's own rows. */
const OWN_ROWS: LabelTarget[] = ["meshFile", "textureFile", "action"];
/** What a client's own tables name (`map_names.rs` `naming`). */
const CLIENT_NAMES: LabelTarget[] = ["item", "monster", "npc", "quest", "playerSkill", "npcSkill", "set"];

/** Whether what a column of `t` refers to can be picked by name: its client's files or tables have the names
 *  (`table_file_names`). */
export const picksNames = (s: Archives, t: Pick<TableInfo, "archiveId" | "schemaId">, refers: LabelTarget): boolean =>
  OWN_ROWS.includes(refers) ||
  (isServerMap(t.schemaId) && (refers === "monster" || t.schemaId === "vMAP")) ||
  (!!s.archives[t.archiveId]?.client && CLIENT_NAMES.includes(refers));
