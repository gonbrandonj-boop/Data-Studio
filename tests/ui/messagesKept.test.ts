// A message that left the screen can be read again (docs/REDESIGN.md C11; src/components/messageRules.ts).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { MOST_SAID, saidShown, saidWith, unreadOf, unreadSaid, type SaidLine } from "../../src/components/messageRules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const line = (id: number, tone: SaidLine["tone"] = "info"): SaidLine => ({ id, tone, text: `said ${id}`, at: 1000 + id });

test("every message is kept in the order it was said, and past the most kept the oldest go", () => {
  let list: SaidLine[] = [];
  for (let i = 1; i <= 3; i++) list = saidWith(list, line(i));
  assert.deepEqual(list.map((l) => l.id), [1, 2, 3]);
  for (let i = 4; i <= MOST_SAID + 5; i++) list = saidWith(list, line(i));
  assert.equal(list.length, MOST_SAID);
  assert.deepEqual([list[0].id, list.at(-1)?.id], [6, MOST_SAID + 5], "the newest stay");
});

test("the panel shows the newest first, and the warnings and errors alone when asked", () => {
  const list = [line(1, "ok"), line(2, "warn"), line(3, "info"), line(4, "error")];
  assert.deepEqual(saidShown(list, false).map((l) => l.id), [4, 3, 2, 1]);
  assert.deepEqual(saidShown(list, true).map((l) => l.id), [4, 2]);
  assert.deepEqual(list.map((l) => l.id), [1, 2, 3, 4], "the kept list is not turned round");
});

test("a message is written down when it is said, not when it is closed, and the bottom bar and a command open the panel", () => {
  const store = read("src/stores/app.ts");
  assert.match(store, /toasts: keepToasts\(s\.toasts, \{ id, tone, text, sticky \}\), said: saidWith\(s\.said, \{ id, tone, text, at: Date\.now\(\) \}\)/);
  assert.match(store, /dismissToast: \(id\) => set\(\(s\) => \(\{ toasts: s\.toasts\.filter\(\(t\) => t\.id !== id\) \}\)\),/, "closing a message takes nothing from what was said");
  assert.match(read("src/components/Shell.tsx"), /\(\["jobs", "logs", "said", "shelf"\] as const\)\.map/);
  assert.match(read("src/components/jobs/SessionPanel.tsx"), /tab === "logs" \? <SessionOutput \/> : tab === "jobs" \? <SessionJobs \/> : tab === "said" \? <SessionSaid \/> : /);
  assert.match(read("src/features/commandRules.ts"), /id: "view\.messages", label: "Show or hide Messages: everything the studio said"/);
  assert.match(read("src/features/commands.ts"), /"view\.messages": \(\) => toggleBottom\("said"\),/);
});

test("the bottom bar counts the warnings and errors not looked at yet; opening Messages reads them", () => {
  const line = (id: number, tone: SaidLine["tone"]): SaidLine => ({ id, tone, text: `m${id}`, at: id });
  const list = [line(1, "info"), line(2, "warn"), line(3, "error"), line(4, "success"), line(5, "warn")];
  assert.equal(unreadOf(list, null), 3, "before the panel was opened: every warning and error of the run");
  assert.equal(unreadOf(list, 3), 1, "after it showed the third line: what came later");
  assert.equal(unreadOf(list, 5), 0);
  assert.equal(unreadOf([], null), 0);
  assert.equal(unreadOf([line(9, "info")], null), 0, "what only informs asks for no look");
  assert.equal(unreadSaid(1), "1 warning or error not read yet");
  assert.equal(unreadSaid(4), "4 warnings or errors not read yet");
  const shell = read("src/components/Shell.tsx");
  assert.match(shell, /useEffect\(\(\) => void \(reading && newest !== null && setReadTo\(newest\)\), \[reading, newest\]\);/);
  assert.match(shell, /const unread = reading \? 0 : unreadOf\(said, readTo\);/, "while the panel is open nothing is unread");
  assert.match(shell, /t === "said" && unread > 0 && <span data-unread title=\{unreadSaid\(unread\)\}/);
});
