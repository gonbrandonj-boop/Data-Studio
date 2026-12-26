// The file the studio was started with opens once, and the association is a switch on Home and in
// Settings.
// The screens reach React and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("the window asks once for the file it was started with: a patch shows read only, anything else opens as a client", () => {
  // Through its own chunk, after first paint (legacyStartup).
  assert.match(read("src/App.tsx"), /<FileDrop \/>\s*<Suspense fallback=\{null\}>\s*<Launched \/>/);
  const launched = read("src/features/legacy/Launched.tsx");
  assert.match(launched, /associateApi\.launched\(\)/);
  assert.match(launched, /\/\\\.patch\$\/i\.test\(path\)\) setPatch\(path\);\s*else if \(path\) void openClient\(path\);/);
  assert.match(launched, /<ApplyPatches archiveId=\{null\} apply=\{false\} path=\{patch\}/);
  // The lazy dialog's fallback holds keys back while it loads.
  assert.match(launched, /fallback=\{<div role="dialog" aria-busy="true" aria-label="Loading …" \/>\}/);
  // With no client, Apply is never run.
  assert.match(read("src/features/legacy/ApplyPatches.tsx"), /seen === null \|\| archiveId === null\) return;/);
});

test("Home opens the switch without a project, in its own small dialog loaded on first use", () => {
  // Among Home's data tools, as the SData tool's dialog is. On Direction D v31's Home a tool is a card with its mark
  // and a line of what it does, so the tool carries those beside its title; the press is the same.
  const home = read("src/features/Welcome.tsx");
  assert.match(
    home,
    /<Start [^>]*title="[^"]+" onClick=\{\(\) => setFromWindows\(true\)\}>Open \.sah and \.patch from Windows…<\/Start>/,
  );
  assert.match(home, /data: \[[^\]]*"sdata", "windows"\]/, "both stand under Data tools");
  assert.match(home, /const \[fromWindows, setFromWindows\] = useState\(false\);/);
  assert.match(
    home,
    /\{fromWindows && \(\s*<Suspense fallback=\{<div role="dialog" aria-busy="true" aria-label="Loading …" \/>\}>\s*<OpenFromWindowsDialog onClose=\{\(\) => setFromWindows\(false\)\} \/>\s*<\/Suspense>\s*\)\}/,
  );
  assert.match(read("src/features/legacy/route.ts"), /export const OpenFromWindowsDialog = lazy\(\(\) => import\("\.\/OpenFromWindows"\)\);/);
  assert.doesNotMatch(home, /legacy\/OpenFromWindows"/);
  const dialog = read("src/features/legacy/OpenFromWindows.tsx");
  assert.match(dialog, /export default function OpenFromWindowsDialog\(\{ onClose \}: \{ onClose: \(\) => void \}\) \{/);
  assert.match(dialog, /<Modal title="Open from Windows" width=\{560\} onClose=\{onClose\}[^>]*>\s*<OpenFromWindows \/>/);
});

test("Settings keeps the same switch, which shows what Windows has and what a change did", () => {
  assert.match(read("src/features/Settings.tsx"), /<Panel title="Open from Windows">\s*<OpenFromWindows \/>\s*<\/Panel>/);
  assert.match(read("src/features/Settings.tsx"), /import \{ OpenFromWindows \} from "\.\/legacy\/OpenFromWindows";/);
  const sw = read("src/features/legacy/OpenFromWindows.tsx");
  assert.match(sw, /<Switch on=\{on === true\} onChange=\{\(v\) => void change\(v\)\} disabled=\{on === null \|\| busy\}>/);
  assert.match(sw, /setWords\(r\.words\)/);
  // Read from Windows, not the preferences: another copy's Off or a moved studio shows as off.
  assert.match(read("src/lib/legacy/associateApi.ts"), /get: \(\) => invoke<Associated>\("legacy_associate_get"\)/);
  // A refusal never claims that nothing changed in Windows, and the switch reads Windows again after it.
  assert.match(sw, /const now = await associateApi\.get\(\)\.catch\(\(\) => null\);\s*if \(now\) setOn\(now\.on\);\s*setWords\(\[`The change was refused: \$\{errorMessage\(e\)\}`\]\);/);
  assert.doesNotMatch(sw, /Nothing was changed/);
  // No refresh is sent to Windows (it needs unsafe code): the words say when it takes the change.
  assert.match(sw, /Windows may only pick up the change after you sign out and back in, or after a restart\./);
});
