// An old client's file is named exactly by its reader. The screens reach React and
// Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("the exact format is asked of the command the app registers", () => {
  assert.match(read("src/lib/legacy/exactApi.ts"), /invoke<Exact \| null>\("legacy_exact_format", \{ id, at \}\)/);
  assert.match(read("src-tauri/src/lib.rs"), /commands::legacy_exact::legacy_exact_format,/);
  assert.match(read("src-tauri/src/commands/legacy_exact.rs"), /pub async fn legacy_exact_format\(\s*app: AppHandle,\s*id: u64,\s*at: TextAt,/);
});

test("the Inspector loads the exact format of an old client's entry lazily, the general line its fallback", () => {
  const inspector = read("src/features/Inspector.tsx");
  assert.match(inspector, /<Suspense fallback=\{general\}>\s*<LegacyFormat archiveId=\{inspector\.archiveId\} detail=\{d\} general=\{general\} \/>\s*<\/Suspense>/);
  assert.doesNotMatch(inspector, /exactApi/, "the exact format's code stays out of the startup chunk");
  assert.match(read("src/features/legacy/route.ts"), /export const LegacyFormat = lazy\(\(\) => import\("\.\/LegacyFormat"\)\);/);
});

test("the exact name comes first with its badge, a staged copy's data.saf form below it, the general line last", () => {
  const format = read("src/features/legacy/LegacyFormat.tsx");
  // Asked once the selection settles; another entry's answer is dropped.
  assert.match(format, /const asked = setTimeout\(\(\) => \{\s*exactFormat\(archiveId, \{ entry: detail\.index \}\)/);
  assert.match(format, /live = false;\s*clearTimeout\(asked\);/);
  const name = format.indexOf("{exact ? exact.name : \"Reading its exact format…\"}");
  const saf = format.indexOf("{exact.saf}");
  const general = format.indexOf("{format.label}</span>");
  assert.ok(name > 0 && saf > name && general > saf, "name, then data.saf's form, then the general line");
  assert.match(format, /\{exact && <SupportBadge level=\{exact\.support \?\? format\.support\} \/>\}/);
  assert.match(format, /if \(exact === null\) return <>\{general\}<\/>;/);
});

test("each file beside data.sah shows its exact format in the lazy Client folder", () => {
  assert.match(read("src/features/legacy/route.ts"), /export const ClientFolder = lazy\(\(\) => import\("\.\/ClientFolder"\)\);/);
  assert.match(read("src/features/legacy/ClientFolder.tsx"), /exactFormat\(archiveId, \{ root: f\.name \}\)/);
});
