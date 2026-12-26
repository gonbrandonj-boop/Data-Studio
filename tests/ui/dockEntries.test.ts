// The bottom bar's entries that are commands (src/components/frame/dockEntries.ts, DockCommands.tsx): Direction D
// v31's dock names References, History, Changes and Problems before Jobs and Output. Here each is one of the studio's
// own commands, so a name, its reason when off and what it does are written once.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DOCK_COMMANDS } from "../../src/components/frame/dockEntries.ts";
import { COMMANDS } from "../../src/features/commandRules.ts";

const read = (path: string) => readFileSync(path, "utf8");

test("the bottom bar's command entries are the design's four, in its order, and each is a command of the studio", () => {
  assert.deepEqual(DOCK_COMMANDS.map((d) => d.label), ["References", "History", "Changes", "Problems"]);
  for (const d of DOCK_COMMANDS) {
    assert.ok(COMMANDS.some((c) => c.id === d.id), `${d.id} is declared`);
    assert.ok(d.title.startsWith(`${d.label}: `), "the tooltip starts with the name the bar shows");
  }
  assert.equal(new Set(DOCK_COMMANDS.map((d) => d.id)).size, DOCK_COMMANDS.length);
});

test("an entry runs its command as the menus do, and one that cannot run says why and is still pressable", () => {
  const bar = read("src/components/frame/DockCommands.tsx");
  assert.match(bar, /onClick=\{\(\) => void runCommand\(d\.id\)\}/, "the command is asked again when it runs");
  assert.match(bar, /aria-disabled=\{why \? true : undefined\}/, "off is said, not a dead button: the press says the reason");
  assert.doesNotMatch(bar, /\sdisabled=/, "never the disabled attribute");
  assert.match(bar, /title=\{why \? `\$\{d\.title\}\. \$\{why\}` : d\.title\}/);
  assert.match(bar, /aria-label=\{d\.label\}/, "the name stays for a screen reader where the word is hidden");
  assert.match(bar, /setTimeout\(\(\) => setReady\(true\), AFTER_START\)/, "the commands' code is not part of the studio's start");
  const shell = read("src/components/Shell.tsx");
  assert.match(shell, /<DockCommands \/>\s*\{\(\["jobs", "logs", "said", "shelf"\] as const\)/, "before Jobs, Output, Messages and Shelf, which stay");
  const css = read("src/styles/studio.css");
  assert.match(css, /@media \(max-width: 1639px\) \{\s*\.dock-tab > \.dock-word \{ display: none; \}/, "their words give way first in a narrower window");
});
