// An extracted folder opens in the same client view as a data.sah, its source the folder. The
// screens reach React and Tauri, so their source is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { saveText, saveWhy } from "../../src/features/legacy/changes.ts";
import { isDataFolder } from "../../src/features/legacy/tree.ts";
import type { ClientChanges } from "../../src/lib/legacy/editApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a dropped folder named Data opens as an extracted folder; nothing else does", () => {
  for (const p of ["C:\\EP6\\Extracted at 12.10.2026 9.09.20 PM\\Data", "D:\\x\\data", "D:\\x\\DATA\\", "/home/x/Data"]) assert.ok(isDataFolder(p), p);
  for (const p of ["C:\\EP6\\data.sah", "C:\\EP6\\Data\\Item", "C:\\Database", "C:\\x\\MyData", "C:\\Data.txt"]) assert.ok(!isDataFolder(p), p);
});

test("Home, Recent, a drop and the Extract dialog open it in the client view, with no project and no toast", () => {
  const actions = read("src/features/legacy/actions.ts");
  const open = actions.slice(actions.indexOf("export async function openExtractedFolder"), actions.indexOf("/** Files dropped on the window"));
  assert.match(open, /openView\(picked, \(p\) => legacyApi\.openFolder\(p, episode8\)/);
  // A folder whose files do not show their episode asks once, and opens with the answer.
  assert.match(open, /e\.code === "episode_needed" && askEpisode\(picked, e\.message\)/);
  assert.match(open, /yes: "Episode 8",\s+onYes: \(\) => void openExtractedFolder\(path, true\)/);
  assert.match(open, /label: "Episode 4, 5 or 6", onClick: \(\) => void openExtractedFolder\(path, false\)/);
  assert.doesNotMatch(open, /switchProject|toast\(/);
  // The folders a drop's view leaves, by tree.ts's afterView.
  assert.match(actions, /= afterView\(rest\);/);
  assert.match(read("src/features/legacy/tree.ts"), /const folders = rest\.filter\(isDataFolder\);/);
  assert.match(read("src/features/legacy/ExtractDialog.tsx"), /openExtractedFolder\(started\.folder\)/);
  const home = read("src/features/Welcome.tsx");
  assert.match(home, /p\.kind === "folder" \? openExtractedFolder : openClient/);
  assert.match(read("src/lib/legacy/openApi.ts"), /openFolder: \(path: string, episode8\?: boolean\) => invoke<ArchiveView>\("legacy_open_folder", \{ path, episode8: episode8 \?\? null \}\)/);
});

test("its header says Extracted folder, with no data.saf, offset or index hash, and reaches Kept files and Refresh", () => {
  const tree = read("src/features/legacy/ClientTree.tsx");
  assert.match(tree, /if \(c\.folder\) return <FolderHeader archive=\{archive\} \/>;/);
  assert.match(tree, /offsets: !archive\.client\?\.folder/);
  const header = read("src/features/legacy/ExtractedHeader.tsx");
  // Its episode is its named format profile, as the studio's readers take it.
  assert.match(header, /item\("Format", `Extracted folder, \$\{c\.profile\?\.name \?\? `index version \$\{c\.version\}`\}`/);
  assert.match(header, /c\.baseTaken && /);
  assert.doesNotMatch(header, /Index SHA-256|data\.saf"|Offset/);
  assert.match(header, /<KeptFiles archiveId=\{archive\.id\}/);
  assert.match(header, /legacyApi\.refresh\(id, episode8, asked\)/);
  assert.match(header, /c\.note && /);
  const kept = read("src/features/KeptFiles.tsx");
  assert.match(kept, /keepChanges\(await legacyApi\.putBack\(archiveId, seen \?\? "", file\)\)/);
});

test("the header changes the episode the folder keeps, asked as at its first open, through Refresh", () => {
  const header = read("src/features/legacy/ExtractedHeader.tsx");
  assert.match(header, /askEpisode\(c\.version === 1, \(episode8\) => \{\s+setBusy\(true\);\s+void refresh\(archive\.id, episode8\)/);
  assert.match(header, /yes: "Episode 8",\s+onYes: \(\) => run\(true\)/);
  assert.match(header, /label: "Episode 4, 5 or 6", onClick: \(\) => run\(false\)/);
  assert.match(header, />\s+Change episode…\s+<\/Button>/);
  assert.match(read("src/lib/legacy/openApi.ts"), /refresh: \(id: number, episode8: boolean \| undefined, follow: number\[\]\) =>\s+invoke<\{ archive: ArchiveView; follow: \(number \| null\)\[\]; notKept: string \| null \}>\("legacy_refresh", \{ id, episode8, follow \}\)/);
  assert.match(read("src-tauri/src/legacy/extracted.rs"), /pub async fn legacy_refresh\(\s+app: AppHandle,\s+id: u64,\s+episode8: Option<bool>,/);
});

test("the backend's three commands are registered", () => {
  const lib = read("src-tauri/src/lib.rs");
  for (const command of ["legacy_kept", "legacy_put_back", "legacy_refresh"]) assert.match(lib, new RegExp(`legacy::extracted::${command},`), command);
});

test("Rebuild of a folder builds a new pair from it; Make patch counts from the listing the folder keeps", () => {
  const build = read("src/features/legacy/BuildDialog.tsx");
  assert.match(build, /const kind: BuildKind = asked === "rebuild" && folder \? "folder" : asked;/);
  assert.match(build, /useState<string \| null>\(kind !== asked \? client : null\)/);
  assert.match(read("src/features/legacy/MakePatch.tsx"), /no listing of its files was kept as it was extracted or first opened/);
});

test("Save and its question speak of the folder, never of data.sah or data.saf", () => {
  const view = { archiveId: 1, indexSha256: "", rows: [{ lost: "gone" }, { lost: null }], refused: null, leftovers: [], bytes: 3, note: null, replaced: [] } as unknown as ClientChanges;
  assert.match(saveWhy(view, 0, true) ?? "", /in the folder: undo it first/);
  assert.match(saveWhy(view, 0) ?? "", /in data\.sah/);
  const asked = saveText(view, "2026-12-12 10.00.00", true);
  assert.match(asked, /^2 changes go into the folder\. Each file Save replaces or removes is kept first/);
  assert.doesNotMatch(asked, /data\.sa[hf]/);
});

test("an open that runs past 300 ms says so in a toast, gone once it ends", () => {
  const actions = read("src/features/legacy/actions.ts");
  const view = actions.slice(actions.indexOf("async function openView"), actions.indexOf("/** \"Keep as a project"));
  assert.match(actions, /const SLOW_OPEN_MS = 300;/);
  assert.match(view, /setTimeout\(\(\) => \{\s+opening = useApp\.getState\(\)\.toast\("info", `Opening \$\{picked\}…`, true\);\s+\}, SLOW_OPEN_MS\);/);
  assert.match(view, /finally \{\s+clearTimeout\(slow\);\s+if \(opening !== undefined\) useApp\.getState\(\)\.dismissToast\(opening\);/);
});

test("a client's inspector names its format profile and what differs from the other one", () => {
  const inspector = readFileSync(new URL("../../src/features/Inspector.tsx", import.meta.url), "utf8");
  assert.match(inspector, /Format profile/);
  assert.match(inspector, /client\.profile\?\.name \?\? `Not known \(index version \$\{client\.version\}\)`/);
  assert.match(inspector, /client\.profile\.differences\.map/);
  // A version no known client has is said, with what follows from it.
  assert.match(inspector, /one no known client has/);
});
