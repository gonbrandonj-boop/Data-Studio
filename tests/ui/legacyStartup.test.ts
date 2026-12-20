// The legacy code loads on first use, not with the startup chunk; and how drops reach it. The screens reach React and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { afterView, dropRoute } from "../../src/features/legacy/tree.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

/** The modules src/main.tsx reaches by static imports (type-only imports and `import()` left out): the startup chunk. */
function startupModules(): Set<string> {
  const seen = new Set<string>();
  const visit = (file: string) => {
    if (seen.has(file)) return;
    seen.add(file);
    const text = read(file);
    const dir = file.replace(/[^/]+$/, "");
    for (const [, spec] of text.matchAll(/^\s*(?:import|export)\s+(?!type\b)[^;]*?\bfrom\s+"(\.[^"]+)"|^\s*import\s+"(\.[^"]+)"/gm)) {
      if (!spec) continue;
      const base = new URL(spec, `file:///${dir}`).pathname.slice(1);
      const found = [base, `${base}.ts`, `${base}.tsx`, `${base}/index.ts`].find((p) => /\.tsx?$/.test(p) && existsSync(new URL(`../../${p}`, import.meta.url)));
      if (found) visit(found);
    }
  };
  visit("src/main.tsx");
  return seen;
}

test("rows 118-124: the startup chunk loads none of the legacy code a drop, a launch or a client's tree needs", () => {
  const startup = startupModules();
  assert.ok(startup.has("src/components/FileDrop.tsx") && startup.has("src/stores/app.ts"), "the walk reaches the startup modules");
  for (const lazy of ["src/features/legacy/actions.ts", "src/lib/legacy/openApi.ts", "src/features/legacy/tree.ts", "src/features/legacy/Launched.tsx", "src/lib/legacy/associateApi.ts"])
    assert.ok(!startup.has(lazy), `${lazy} loads on first use, not at startup`);
});

test("a drop loads its code when it lands; one that does not load says so and opens the table files as before", () => {
  const drop = read("src/components/FileDrop.tsx");
  assert.doesNotMatch(drop, /from "\.\.\/features\/legacy\/actions"/);
  assert.match(drop, /if \(payload\.type === "drop"\) void dropped\(payload\.paths\);/);
  assert.match(drop, /import\("\.\.\/features\/legacy\/actions"\)\.then\(\s*\(m\) => m\.openDroppedFiles\(paths\),/);
  // Nothing dropped is lost: what opens without that code opens, and the rest is named by openDropped's "Left out".
  assert.match(drop, /toast\("error", `The code that opens a dropped client or folder did not load \(\$\{errorMessage\(e\)\}\): table files open as before; drop the rest again`, "message"\);\s*return openDropped\(paths\);/);
});

test("what startup needs of a client's names is apart from the tree's walkers", () => {
  for (const file of ["src/stores/app.ts", "src/components/FileDrop.tsx"]) {
    assert.doesNotMatch(read(file), /features\/legacy\/tree"/, file);
    assert.match(read(file), /features\/legacy\/clients"/, file);
  }
});

test("the drop reads the Server root's ids in the view's own chunk, which it loads anyway", () => {
  assert.doesNotMatch(read("src/features/legacy/route.ts"), /serverDrops/);
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /^const serverDrops = new Set<number>\(\);/m);
  assert.match(home, /export async function dropOnClient\(id: number, paths: string\[\]\): Promise<string\[\]> \{\s*const onServer = serverDrops\.has\(id\);/);
  assert.match(read("src/features/legacy/actions.ts"), /return await \(await import\("\.\/LegacyHome"\)\)\.dropOnClient\(id, paths\);/);
});

test("the file the studio was started with opens through its own chunk; one that does not load names the file", () => {
  const app = read("src/App.tsx");
  assert.doesNotMatch(app, /import \{ Launched \}/);
  assert.match(app, /const Launched = lazy\(\(\) =>\s*import\("\.\/features\/legacy\/Launched"\)\.then\(\s*\(m\) => \(\{ default: m\.Launched \}\),/);
  assert.match(app, /void invoke<string \| null>\("legacy_launched"\)\.then\(\(path\) => path && said\(path\), \(\) => said\(null\)\);/);
  assert.match(app, /<FileDrop \/>\s*<Suspense fallback=\{null\}>\s*<Launched \/>\s*<\/Suspense>/);
});

test("the route names the legacy main view LegacyHome; the inspector stands beside a client's Client root only", () => {
  const route = read("src/features/legacy/route.ts");
  assert.match(route, /export const LegacyHome = lazy\(\(\) => import\("\.\/LegacyHome"\)\);/);
  assert.doesNotMatch(route, /ClientTree/);
  const app = read("src/App.tsx");
  assert.match(app, /<LegacyHome key=\{tab\.key\} archiveId=\{tab\.archiveId\} \/>/);
  assert.match(app, /const onClientRoot = useShownRoots\(\(r\) => front\?\.archiveId === undefined \|\| \(r\[front\.archiveId\] \?\? "client"\) === "client"\);/);
  // The effect workspace beside the Client root has an inspector of its own.
  assert.match(app, /const showInspector = front\?\.kind === "archive" && onClientRoot && !onEffects;/);
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /useState<Root>\(\(\) => useShownRoots\.getState\(\)\[archiveId\] \?\? "client"\)/);
  assert.match(home, /useEffect\(\(\) => useShownRoots\.setState\(\{ \[archiveId\]: root \}\), \[archiveId, root\]\);/);
});

const SAH = "C:\\EP8\\data.sah";
const SAF = "C:\\EP8\\data.saf";
const DATA = "D:\\Server\\Data";
const ITEM = "D:\\Tables\\Item.SData";

test("a drop with a client in it opens the client and reaches no client's view, so it links nothing", () => {
  assert.deepEqual(dropRoute([SAH, SAF, DATA], 7, false), { clients: [SAH], others: [DATA], view: null });
});

test("with no client dropped and nothing being typed or answered, the rest goes to the client view in front", () => {
  assert.deepEqual(dropRoute([DATA, ITEM], 7, false), { clients: [], others: [DATA, ITEM], view: 7 });
  assert.deepEqual(dropRoute([DATA], null, false).view, null, "no client's view in front: as on any other page");
  assert.deepEqual(dropRoute([DATA], 7, true).view, null, "an open form or a typed value: nothing is linked");
});

test("what the view leaves opens as before: folders named Data as extracted folders, the rest as tables or left out", () => {
  assert.deepEqual(afterView(["E:\\Copy\\Data\\", ITEM, "E:\\Other"]), { folders: ["E:\\Copy\\Data\\"], left: [ITEM, "E:\\Other"] });
  assert.deepEqual(afterView([]), { folders: [], left: [] });
});

test("the drop routes through those rules, and a drop links only by legacy_setup_drop, which never replaces", () => {
  const actions = read("src/features/legacy/actions.ts");
  assert.match(actions, /const \{ clients, others, view \} = dropRoute\(paths, frontClient\(\), inUse\(\)\);/);
  assert.match(actions, /const rest = view === null \? others : await dropOnView\(view, others\);\s*const \{ folders, left \} = afterView\(rest\);/);
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /if \(folder !== null\) await link\(id, folder, \(\) => setupApi\.dropServer\(id, folder\)\);/);
  assert.equal(home.match(/setupApi\.chooseServer\(/g)?.length, 1, "Choose alone replaces a linked folder");
  assert.match(home, /async function chooseServer\(id: number\)[^]*?setupApi\.chooseServer\(id, picked\)/);
});

test("the Server root says where its files open today, not 'a later step'", () => {
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.doesNotMatch(home, /later step/);
  assert.match(home, /Its maps open in the Server maps editor, its tables through the built-in layout, its settings and scripts in the text editor, anything else in hex\./);
});

test("Choose reads the client's setup before its picker, and names the folder it replaces from that read", () => {
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /before = await setupApi\.get\(id\);[^]*?useSetups\.setState\(\{ \[id\]: before \}\);\s*const picked = await api\.pickFolder\(chooseTitle\(before\)\);\s*if \(picked\) await link\(id, picked, \(\) => setupApi\.chooseServer\(id, picked\), before\);/);
  assert.match(home, /toast\("error", `The client's setup could not be read, so no folder was chosen: \$\{errorMessage\(e\)\}`, "message"\);/);
  // A drop never replaces, so its words name no replaced folder.
  assert.match(home, /async function link\(id: number, path: string, call: \(\) => Promise<Setup>, before\?: Setup\): Promise<void> \{/);
  assert.doesNotMatch(home, /const before = useSetups\.getState\(\)\[id\];/);
});
