// An old client's clips and the rows of its own character files: an .ANI opens in the skeleton
// player, and a row's record page plays the clips that move its parts. The screens reach React, three.js and Tauri, so
// their source is read, not run; the pages themselves are checked in the app.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const snake = (k: string) => k.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);

test("the clip commands send the keys the Rust side takes, and are registered", () => {
  const api = read("src/lib/legacy/stageApi.ts");
  const rust = read("src-tauri/src/commands/legacy_stage.rs");
  const sent: [string, string[]][] = [
    ["legacy_model_pose_parts", ["modelId", "archiveId", "parts", "clip", "seconds", "worn"]],
    ["legacy_clip_open", ["archiveId", "entry"]],
  ];
  for (const [command, keys] of sent) {
    const call = new RegExp(`\\("${command}", \\{ ([^}]*) \\}`).exec(api)?.[1] ?? "";
    assert.deepEqual(call.split(", ").map((k) => k.split(":")[0]), keys, `${command} sends ${keys}`);
    const params = new RegExp(`pub async fn ${command}\\(([^)]*)\\)`).exec(rust)?.[1] ?? "";
    for (const key of keys) assert.ok(new RegExp(`\\b${snake(key)}: `).test(params), `${command} takes ${key}`);
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`commands::legacy_stage::${command},`));
  }
});

test("an old client's .ani opens in the skeleton player, loaded on first use", () => {
  assert.match(read("src/features/assets.ts"), /model: \[[^\]]*"legacy-ani"\]/);
  assert.match(read("src/features/legacy/meshNames.ts"), /export const isLegacyClip = \(name: string\) => \/\\\.ani\$\/i\.test\(name\);/);
  assert.match(read("src/features/legacy/route.ts"), /export const LegacyClip = lazy\(\(\) => import\("\.\/LegacyClip"\)\);/);
  const tab = read("src/features/AssetTab.tsx");
  assert.match(tab, /type === "model" && !parts && isLegacyClip\(title\)\)\s+return \(\s+<Suspense fallback=\{<Loading \/>\}>\s+<LegacyClip /);
  const clip = read("src/features/legacy/LegacyClip.tsx");
  assert.match(clip, /stageApi\s+\.clip\(archiveId, entry\)/);
  // The player with the clip's tools beside it (clipSteps.test.ts): one of them for each clip opened.
  assert.match(clip, /<Editable key=\{info\.modelId\} tabKey=\{tabKey\} archiveId=\{archiveId\} entry=\{entry\} info=\{info\} setInfo=\{setInfo\} \/>/);
  assert.match(clip, /return <Viewer info=\{info\} clip=\{\{ drawn, at: setSeconds, bone: marked, badge, panel: <ClipEdit /);
  assert.match(clip, /title="The client does not read this file"/);
});

test("a row's record page plays its clips with a bar loaded with the first row that has some", () => {
  const stage = read("src/features/record/RecordStage.tsx");
  assert.match(stage, /const RowModel = lazy\(\(\) => import\("\.\.\/legacy\/RowModel"\)\);/);
  assert.match(stage, /const clips = shown\?\.target\.clips \?\? \[\];/);
  assert.match(stage, /stageApi\.pose\(shown\.info\.modelId, shown\.target, clips\[clip\]!, at\)/);
  // One stage of several side by side (the Lineup's `bare`) has no bar: the row's own page plays its clips.
  assert.match(stage, /\{shown && !problem && clips\.length > 0 && !bare && \(\s+<Suspense fallback=\{null\}>\s+<RowModel /);
  // A frame of an older document never lands on a newer one.
  assert.match(stage, /setShown\(\(s\) => \(s && s\.info\.modelId === id \? \{ \.\.\.s, buffers \} : s\)\)/);
  const bar = read("src/features/legacy/RowModel.tsx");
  assert.match(bar, /await pose\(clip, at\);\s+onFrame\(modelId, await api\.modelFrame\(modelId, null\)\);/);
  // A new row or target starts on its idle clip, still; how a clip plays is ClipBar's (clipBar.test.ts).
  assert.match(bar, /useEffect\(\(\) => setOwn\(0\), \[modelId, clips\]\);/);
  // Its own clip, unless the caller picks it too (the stage's Ready and Attack): then a clip past the list is the first.
  assert.match(bar, /const clip = picked && picked\.clip < clips\.length \? picked\.clip : picked \? 0 : own;/);
  assert.match(bar, /const setClip = \(to: number\) => \(picked \? onPick\?\.\(to\) : setOwn\(to\)\);/);
  assert.match(bar, /<ClipBar of=\{`\$\{modelId\}:\$\{name\}`\} draw=\{draw\} drawn=\{drawn\} starts=\{picked\?\.plays\} \/>/);
  assert.doesNotMatch(bar, /ModelViewer/, "the bar keeps the viewer's chunk out of the record page");
  // F6 takes the row's clips along: the tab poses the same parts, another body's once it is picked.
  assert.match(read("src/lib/legacy/stageApi.ts"), /client: \{ tableId, list, row, bodies: t\.bodies, clips: t\.clips, worn: t\.worn \}/);
  const viewer = read("src/features/ModelViewer.tsx");
  assert.match(viewer, /then\(\(t\) => stageApi\.open\(\(row = t\)\)\)/);
  assert.match(viewer, /stageApi\.pose\(info\.modelId, moves!, clips\[clip\]!, at\)/);
  // Neither screen is imported by the startup chunk's modules.
  for (const path of ["src/features/AssetTab.tsx", "src/features/table/usePick.ts", "src/features/legacy/meshNames.ts"])
    assert.doesNotMatch(read(path), /from "\.\/legacy\/(RowModel|LegacyClip)"|from "\.\.\/legacy\/(RowModel|LegacyClip)"/, path);
});

test("F6 on an action of an old client opens its clip in a tab of its own", () => {
  assert.match(read("src/lib/legacy/stageApi.ts"), /t\.kind === "clip" \? useApp\.getState\(\)\.openAsset\("model", t\.archiveId, t\.entry, t\.title\) : /);
});
