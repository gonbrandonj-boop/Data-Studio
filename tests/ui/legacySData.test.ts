// The SData tool: Home opens it, loaded on first use, and it sends what the Rust command takes.
// The screens reach React and Tauri, so their source is read, not run; the dialog itself is checked in the app.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("Home opens the SData tool, loaded on first use, with keys held back while it loads", () => {
  const home = read("src/features/Welcome.tsx");
  assert.match(home, /<Start [^>]*onClick=\{\(\) => setSDataTool\(true\)\}>\s*Encrypt or decrypt an SData…\s*<\/Start>/);
  assert.match(home, /const \[sdataTool, setSDataTool\] = useState\(false\);/);
  assert.match(
    home,
    /\{sdataTool && \(\s*<Suspense fallback=\{<div role="dialog" aria-busy="true" aria-label="Loading …" \/>\}>\s*<SDataTool onClose=\{\(\) => setSDataTool\(false\)\} \/>\s*<\/Suspense>\s*\)\}/,
  );
  // Lazy: Home takes it from route.ts, the only place that names its module.
  assert.match(home, /import \{ (?:\w+, )*SDataTool(?:, \w+)* \} from "\.\/legacy\/route";/);
  assert.doesNotMatch(home, /legacy\/SDataTool"/);
  assert.match(read("src/features/legacy/route.ts"), /export const SDataTool = lazy\(\(\) => import\("\.\/SDataTool"\)\);/);
});

test("the SData tool sends the path and the way the Rust command takes", () => {
  const tool = read("src/features/legacy/SDataTool.tsx");
  assert.ok(tool.includes('invoke<Written>("legacy_sdata", { path: file, way })'));
  assert.match(tool, /type Way = "encrypt" \| "decrypt";/);
  const params = /pub async fn legacy_sdata\(([^)]*)\)/.exec(read("src-tauri/src/commands/legacy_sdata.rs"))?.[1] ?? "";
  for (const key of ["path", "way"]) assert.ok(new RegExp(`\\b${key}: `).test(params), `legacy_sdata takes ${key}`);
  assert.match(read("src-tauri/src/legacy/sdata_tool.rs"), /#\[serde\(rename_all = "camelCase"\)\]\s*pub enum Way \{\s*Encrypt,\s*Decrypt,\s*\}/);
  assert.match(read("src-tauri/src/lib.rs"), /commands::legacy_sdata::legacy_sdata,/);
});
