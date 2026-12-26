import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { NAV } from "../../src/components/nav.ts";
const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("the sidebar has Home first, then the studio's own entries; none of them needs a project", () => {
  assert.deepEqual(NAV.map((g) => [g.title, g.items.map((i) => i.id)]), [[null, ["home"]], ["Studio", ["settings", "keys"]]]);
  assert.deepEqual(NAV.flatMap((g) => g.items).filter((i) => i.needsProject).map((i) => i.id), []);
});

// The owner, 2026-12-20: Settings opens without a project (they open archives and folders, and keep no projects).
test("Settings opens with no project: the sidebar and the map's menu open it, and only the project's part waits for one", () => {
  const settings = NAV.flatMap((g) => g.items).find((i) => i.id === "settings");
  assert.deepEqual(settings, { id: "settings", label: "Settings", kind: "settings" });
  const app = read("src/App.tsx");
  assert.match(app, /case "settings":\s*return \(\s*<Suspense fallback=\{<Loading \/>\}>\s*<Settings \/>\s*<\/Suspense>\s*\);/, "the page is drawn whether a project is open or not");
  const page = read("src/features/Settings.tsx");
  assert.match(page, /const project = useApp\(\(s\) => s\.project\);/, "no project is not an error of the page");
  assert.match(page, /\{project && <OldClient project=\{project\} \/>\}/, "the project's own part is shown only with one");
  assert.match(page, /<SettingsPage title="Settings" subtitle=\{project \? project\.manifest\.name : "The studio's own, kept on this PC"\}>/);
  const menu = read("src/features/servermap/MapPage.tsx");
  assert.match(menu, /\{ name: "Settings…", run: \(\) => useApp\.getState\(\)\.openScreen\("settings", "Settings"\) \}/, "the map's menu gives no reason not to open it");
  assert.ok(!/Settings are kept with a project/.test(menu));
  assert.match(read("src/components/Shell.tsx"), /settings: Settings,/, "the sidebar's row has its icon");
  // A project opened or closed resets the tabs; the Settings tab is the studio's own and stays (found in review).
  assert.match(read("src/stores/app.ts"), /const kept = get\(\)\.tabs\.filter\(\(t\) => .* \|\| t\.kind === "settings" \|\| t\.kind === "scene"\);/);
});
