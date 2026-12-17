// An old client's effects: an .EFT, .3DE or .Seff of a client opens in the effect inspector by its
// own kind, loaded on first use, and the command takes what the UI sends. The view reaches React and Tauri, so
// its source is read, not run; the inspector itself is checked in the app.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { isLegacyEffect } from "../../src/features/legacy/meshNames.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a client's effect goes to the legacy reader by its own extension, and no other effect does", () => {
  assert.ok(isLegacyEffect("Effect\\Monster\\Fire.EFT"));
  assert.ok(isLegacyEffect("data\\Effect\\3DE\\ring.3de"));
  assert.ok(isLegacyEffect("Effect\\Weapon.Seff"));
  assert.ok(!isLegacyEffect("Effect\\fire.xyz"));
  assert.ok(!isLegacyEffect("Effect\\3DE"));
  assert.ok(!isLegacyEffect("readme.txt"));
  const effect = /^\s*effect: \[([^\]]*)\]/m.exec(read("src/features/assets.ts"))?.[1] ?? "";
  for (const id of ["legacy-eft", "legacy-3de", "legacy-seff"]) assert.ok(effect.includes(`"${id}"`), `${id} opens in the effect inspector`);
  const tab = read("src/features/AssetTab.tsx");
  assert.match(tab, /if \(type === "effect" && isLegacyEffect\(title\)\)/);
});

test("the effect view loads on first use, shows the effect's view, and sends what the Rust command takes", () => {
  assert.match(read("src/features/legacy/route.ts"), /export const LegacyEffect = lazy\(\(\) => import\("\.\/LegacyEffect"\)\);/);
  assert.match(read("src/features/legacy/LegacyEffect.tsx"), /import \{ Viewer \} from "\.\.\/ModelViewer";/);
  assert.match(read("src/features/ModelViewer.tsx"), /^export function Viewer\(/m);
  assert.match(read("src/lib/legacy/modelsApi.ts"), /invoke<ModelInfo>\("legacy_effect_open", \{ archiveId, entry \}\)/);
  const params = /pub async fn legacy_effect_open\(([^)]*)\)/.exec(read("src-tauri/src/commands/legacy_models.rs"))?.[1] ?? "";
  for (const key of ["archive_id: u64", "entry: usize"]) assert.ok(params.includes(key), `legacy_effect_open takes ${key}`);
  assert.match(read("src-tauri/src/lib.rs"), /commands::legacy_models::legacy_effect_open,/);
});
