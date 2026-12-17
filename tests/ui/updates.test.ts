import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { checkUpdates, compareVersions, downloadRelease, fileUrl, MANIFEST_MAX, parseReleases, type Release, SIZE_MAX, UPDATES_URL } from "../../src/features/about/updates.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const LIST = "https://updates.test/studio/updates.json";
const release = (version: string, over: object = {}) => ({ version, date: "2026-12-15", notes: ["A line"], file: `${version}/data-studio-${version}.zip`, size: 3, sha256: "a".repeat(64), ...over }) as Release;
const list = (...releases: unknown[]) => JSON.stringify({ releases });
const answer = (body: BodyInit | null, init?: ResponseInit) => async () => new Response(body, init);
const never = () => {
  throw new Error("fetch must not run");
};

test("versions compare as numbers", () => {
  assert.ok(compareVersions("0.10.0", "0.9.0") > 0);
  assert.ok(compareVersions("0.9.9", "1.0.0") < 0);
  assert.equal(compareVersions("1.2.3", "1.2.3"), 0);
});

test("the list is sorted by version, whatever its order", () => {
  assert.deepEqual(parseReleases(list(release("0.9.0"), release("0.10.0"), release("0.2.0"))).map((r) => r.version), ["0.10.0", "0.9.0", "0.2.0"]);
});

test("a bad list is an error, never an empty one", () => {
  for (const text of ["", "<html>", "null", "[]", "{}", list(), list(null), `{"releases":{}}`, list(release("0.1.0"), release("0.1.0"))]) assert.throws(() => parseReleases(text), /version list/, text);
  const bad: object[] = [
    ...["1.0", "v1.0.0", "1.0.0-beta", "01.0.0", "1.0.0 ", "1.0.99999999999999999999", 1].map((version) => ({ version })),
    ...["2026-13-01", "2026-02-30", "15.12.2026", "", null].map((date) => ({ date })),
    ...["text", [], [""], ["  "], [1], ["a\nb"], ["a\u202eb"], ["a\u200bb"], ["a\u2028b"], ["a\u2066b"], ["\ufeffa"], ["x".repeat(1001)], Array(101).fill("x")].map((notes) => ({ notes })),
    ...["../a.zip", "a/../b.zip", "/a.zip", "//evil.test/a.zip", "https://evil.test/a.zip", "data:a.zip", "a\\b.zip", "%2e%2e/a.zip", "a//b.zip", "./a.zip", "a.zip?x", "a.zip#x", "a.exe", "", 5].map((file) => ({ file })),
    ...[0, -1, 1.5, "3", null, SIZE_MAX + 1, 2 ** 60].map((size) => ({ size })),
    ...["A".repeat(64), "a".repeat(63), "g".repeat(64), `${"a".repeat(64)}\n`, undefined].map((sha256) => ({ sha256 })),
    ...["text", null, [], [null], [{ title: "A" }], [{ title: "", items: ["x"] }], [{ title: "A", items: [] }], [{ title: "A", items: ["a\nb"] }], [{ title: "A", items: Array(201).fill("x") }], Array(51).fill({ title: "A", items: ["x"] })].map((changes) => ({ changes })),
  ];
  for (const over of bad) assert.throws(() => parseReleases(list(release("0.2.0"), release("0.1.0", over))), /version list is not valid \(release 2/, JSON.stringify(over));
});

test("a release may bring its full changelog, and needs none", () => {
  const changes = [{ title: "Items", items: ["**New:** a line"] }];
  assert.deepEqual(parseReleases(list(release("0.2.0", { changes }), release("0.1.0"))), [release("0.2.0", { changes }), release("0.1.0")]);
});

test("a release's file stays under the list's own folder", () => {
  assert.equal(fileUrl(LIST, "0.2.0/data-studio-0.2.0.zip"), "https://updates.test/studio/0.2.0/data-studio-0.2.0.zip");
  for (const file of ["../a.zip", "/a.zip", "https://evil.test/studio/a.zip", "\\\\evil.test\\a.zip", "0.2.0/%2e%2e/%2e%2e/a.zip"]) assert.throws(() => fileUrl(LIST, file), /folder/, file);
});

test("the check reads over https only, follows no redirect, times out and says why it failed", async () => {
  let init: RequestInit | undefined;
  const found = await checkUpdates(LIST, async (_url, i) => ((init = i), new Response(list(release("0.2.0")))));
  assert.equal(found[0]!.version, "0.2.0");
  assert.equal(init?.redirect, "error");
  assert.equal(init?.body, undefined, "nothing is sent");
  assert.ok(init?.signal instanceof AbortSignal);
  for (const url of ["http://updates.test/updates.json", "not a url", ""]) await assert.rejects(checkUpdates(url, never), /https/);
  await assert.rejects(checkUpdates(LIST, answer("no", { status: 403 })), /403/);
  await assert.rejects(checkUpdates(LIST, answer("x".repeat(MANIFEST_MAX + 1))), /too large/);
  await assert.rejects(checkUpdates(LIST, async () => Promise.reject(new TypeError("Failed to fetch"))), /could not be reached/);
  await assert.rejects(checkUpdates(LIST, async () => Promise.reject(new DOMException("signal timed out", "TimeoutError"))), /did not answer within 15 s/);
});

test("a download is handed over only whole, with the listed size and SHA-256, and can be stopped", async () => {
  const bytes = new Uint8Array([1, 2, 3]);
  const good = release("0.2.0", { sha256: createHash("sha256").update(bytes).digest("hex") });
  const going = new AbortController();
  let seen: { url: string; init: RequestInit } | undefined;
  const blob = await downloadRelease(LIST, good, going.signal, async (url, init) => ((seen = { url: String(url), init: init! }), new Response(bytes)));
  assert.deepEqual(new Uint8Array(await blob.arrayBuffer()), bytes);
  assert.equal(seen!.url, "https://updates.test/studio/0.2.0/data-studio-0.2.0.zip");
  assert.equal(seen!.init.redirect, "error");
  assert.equal(seen!.init.signal, going.signal, "only closing the dialog stops it: no time limit");
  await assert.rejects(downloadRelease(LIST, good, going.signal, answer(new Uint8Array([1, 2]))), /size/);
  await assert.rejects(downloadRelease(LIST, good, going.signal, answer(new Uint8Array([1, 2, 3, 4]))), /larger/);
  await assert.rejects(downloadRelease(LIST, good, going.signal, answer(new Uint8Array([1, 2, 4]))), /checksum/);
  await assert.rejects(downloadRelease(LIST, good, going.signal, answer("no", { status: 404 })), /404/);
  // Closed while the last bytes came in: nothing is handed over to be saved.
  const closed = new AbortController();
  await assert.rejects(downloadRelease(LIST, good, closed.signal, async () => (closed.abort(), new Response(bytes))), { name: "AbortError" });
});

/** A fresh copy of the module: its once-per-run check has not run. */
let copies = 0;
const fresh = async () => (await import(`../../src/features/about/updates.ts?run=${++copies}`)) as typeof import("../../src/features/about/updates.ts");

test("at the app's start the list is read once, and only a newer version is told", async () => {
  const run = await fresh();
  const told: string[] = [];
  let reads = 0;
  const get = async () => (reads++, new Response(list(release("0.2.0"), release("0.10.0"))));
  // StrictMode runs the effect twice, and the sidebar may be mounted again: each gets the version, for its dot.
  const both = await Promise.all([run.checkAtStart(LIST, "0.9.0", (v) => told.push(v), get), run.checkAtStart(LIST, "0.9.0", (v) => told.push(v), get)]);
  assert.deepEqual([both, await run.checkAtStart(LIST, "0.9.0", (v) => told.push(v), get)], [["0.10.0", "0.10.0"], "0.10.0"]);
  assert.deepEqual([reads, told], [1, ["0.10.0"]]);
  for (const installed of ["0.10.0", "0.11.0"]) assert.equal(await (await fresh()).checkAtStart(LIST, installed, (v) => told.push(v), get), null, installed);
  assert.equal(told.length, 1);
});

test("a failed check at the start is quiet, and with no address nothing is fetched", async (t) => {
  const warn = t.mock.method(console, "warn", () => {});
  const tell = () => assert.fail("nothing to tell");
  for (const get of [answer("{}"), answer("no", { status: 500 }), async () => Promise.reject(new TypeError("Failed to fetch"))]) assert.equal(await (await fresh()).checkAtStart(LIST, "0.1.0", tell, get), null);
  assert.equal(warn.mock.callCount(), 3);
  assert.equal(await (await fresh()).checkAtStart("", "0.1.0", tell, never), null);
  assert.equal(warn.mock.callCount(), 3);
});

test("Check for updates sits in the sidebar, loads on first use and never opens or downloads by itself", () => {
  const shell = read("src/components/Shell.tsx");
  assert.ok(shell.includes(`lazy(() => import("../features/about/UpdatesDialog"))`));
  assert.equal(shell.match(/.*<UpdatesButton.*/g)?.join().trim(), "<UpdatesButton />");
  assert.ok(shell.includes("u.checkAtStart(u.UPDATES_URL, version, tell)"));
  assert.ok(shell.includes("Check for updates"));
  // updates.ts stays out of the startup chunk: only ever a dynamic import.
  assert.ok(!/from "[^"]*about\/updates/.test(shell));
  assert.deepEqual(shell.match(/.*\bsetOpen\(true\).*/g)?.filter((l) => l.includes("Check for updates")).length, 1, "only the button opens it");
  const dialog = read("src/features/about/UpdatesDialog.tsx");
  assert.ok(dialog.includes("Checking for updates is not set up yet"));
  assert.ok(!dialog.includes("dangerouslySetInnerHTML"));
  assert.ok(dialog.includes(`openScreen("changelog", "What's new")`));
  assert.ok(!read("src/features/about/ChangelogPage.tsx").includes("dangerouslySetInnerHTML"));
  // After `vite build`: the feature is in a chunk of its own.
  const dist = new URL("../../dist/assets/", import.meta.url);
  if (!existsSync(dist)) return;
  const scripts = readdirSync(dist).filter((f) => f.endsWith(".js"));
  const holding = (words: string) => scripts.filter((f) => readFileSync(new URL(f, dist), "utf8").includes(words));
  assert.ok(holding("Check for updates").length > 0);
  assert.ok(holding("The version list").length > 0);
  assert.deepEqual(holding("The version list").filter((f) => f.startsWith("index-")), []);
});

test("the page may reach the updates address and no other site", () => {
  const { csp } = (JSON.parse(read("src-tauri/tauri.conf.json")) as { app: { security: { csp: string } } }).app.security;
  const sites = csp.split(";").flatMap((d) => d.trim().split(/\s+/).slice(1)).filter((s) => /^https:|\*/.test(s));
  assert.deepEqual(sites, UPDATES_URL ? [new URL(UPDATES_URL).origin] : []);
});
