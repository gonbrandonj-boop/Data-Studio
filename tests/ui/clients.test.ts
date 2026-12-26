// The Clients list of the left rail (src/components/clientsRules.ts): folding, names, pins, order, what is kept.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  MOST_KEPT,
  MOST_NAME,
  NO_CLIENTS,
  afterFront,
  cleanName,
  clientsFromKept,
  clientsToKeep,
  fold,
  foldAll,
  foldOthers,
  identityOf,
  isFolded,
  leastHeight,
  sectionsOf,
  marksOf,
  move,
  moveWhy,
  ordered,
  pin,
  rename,
  rowStep,
  profileChip,
  rowTitle,
  shownName,
  step,
  type ClientsKept,
} from "../../src/components/clientsRules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const key = (k: string, more: Partial<{ altKey: boolean; ctrlKey: boolean; shiftKey: boolean; metaKey: boolean }> = {}) => ({ key: k, altKey: false, ctrlKey: false, shiftKey: false, metaKey: false, ...more });
const OPEN = ["a", "b", "c", "d"];

test("a client is known by its place, which a restart keeps; one without a place by its path", () => {
  assert.equal(identityOf({ path: "C:\\Clients\\EP4\\data.sah", client: { place: "ep4-1a2b" } }), "ep4-1a2b");
  assert.equal(identityOf({ path: "C:\\Packs\\one.zip", client: null }), "C:\\Packs\\one.zip");
  // Two clients whose files have the same name are two clients.
  assert.notEqual(identityOf({ path: "C:\\A\\data.sah", client: { place: "a-1" } }), identityOf({ path: "C:\\B\\data.sah", client: { place: "b-2" } }));
});

test("folding one client leaves the others as they are, and several stay unfolded together", () => {
  let k = fold(NO_CLIENTS, "b", true);
  assert.deepEqual(OPEN.map((id) => isFolded(k, id)), [false, true, false, false]);
  k = fold(k, "d", true);
  assert.deepEqual(OPEN.map((id) => isFolded(k, id)), [false, true, false, true]);
  assert.equal(fold(k, "b", true), k, "folded already: nothing changes");
  k = fold(k, "b", false);
  assert.deepEqual(k.folded, ["d"]);
});

test("Collapse others, Collapse all and Expand all speak of the open clients only", () => {
  const remembered = fold(NO_CLIENTS, "closed-one", true);
  assert.deepEqual(foldOthers(fold(remembered, "b", true), "b", OPEN).folded, ["closed-one", "a", "c", "d"]);
  assert.deepEqual(foldAll(remembered, OPEN, true).folded, ["closed-one", "a", "b", "c", "d"]);
  assert.deepEqual(foldAll(foldAll(remembered, OPEN, true), OPEN, false).folded, ["closed-one"], "a client not open keeps what was remembered");
});

test("with the automatic collapse on, the client in front is unfolded and the others fold; off, nothing moves", () => {
  const off = fold(NO_CLIENTS, "a", true);
  assert.equal(afterFront(off, OPEN, "a"), off);
  const on = { ...off, auto: true };
  assert.deepEqual(afterFront(on, OPEN, "a").folded, ["b", "c", "d"]);
  assert.equal(afterFront(on, OPEN, null), on, "no client in front: as it was");
  assert.equal(afterFront(on, OPEN, "gone"), on);
});

test("a client's own name: one line, trimmed, bounded; an empty one gives its folder's name back", () => {
  assert.equal(cleanName("  Live   EP6\n copy "), "Live EP6 copy");
  assert.equal([...cleanName("x".repeat(200))].length, MOST_NAME);
  const k = rename(NO_CLIENTS, "a", "  Test server ");
  assert.equal(shownName(k, "a", "data.sah"), "Test server");
  assert.equal(shownName(k, "b", "data.sah"), "data.sah");
  assert.deepEqual(rename(k, "a", "   ").names, {});
});

test("the pinned clients come first; inside each group the user's order, then the order of opening", () => {
  const clients = OPEN.map((identity) => ({ identity }));
  const shown = (k: ClientsKept) => ordered(k, clients).map((c) => c.identity).join("");
  assert.equal(shown(NO_CLIENTS), "abcd");
  assert.equal(shown(pin(NO_CLIENTS, "c", true)), "cabd");
  assert.equal(shown(pin(pin(NO_CLIENTS, "c", true), "c", false)), "abcd");
  const moved = move(NO_CLIENTS, OPEN, "d", "a", false);
  assert.equal(shown(moved), "dabc");
  assert.equal(shown(move(moved, ["d", "a", "b", "c"], "d", "b", true)), "abdc");
  // A client that opens later, never moved, comes after those the user placed.
  assert.equal(ordered(moved, [...clients, { identity: "e" }]).map((c) => c.identity).join(""), "dabce");
});

test("a move across the pinned clients' line is refused, with why, and changes nothing", () => {
  const k = pin(NO_CLIENTS, "a", true);
  assert.match(moveWhy(k, "a", "c") ?? "", /unpin it first/);
  assert.match(moveWhy(k, "c", "a") ?? "", /pin this one first/);
  assert.equal(moveWhy(k, "b", "c"), null);
  assert.equal(move(k, OPEN, "a", "c", true), k);
  assert.equal(move(k, OPEN, "b", "b", true), k);
  assert.equal(move(k, OPEN, "zz", "b", true), k, "a client that is not open is not moved");
});

test("Alt+Up and Alt+Down move a client one place among its own group, and stop at the ends", () => {
  const k = pin(NO_CLIENTS, "a", true);
  const shown = ["a", "b", "c", "d"];
  const order = (x: ClientsKept) => ordered(x, shown.map((identity) => ({ identity }))).map((c) => c.identity).join("");
  assert.equal(order(step(k, shown, "c", -1)), "acbd");
  assert.equal(order(step(k, shown, "c", 1)), "abdc");
  assert.equal(step(k, shown, "b", -1), k, "the first below the pinned ones stays");
  assert.equal(step(k, shown, "a", 1), k, "the only pinned one stays");
  assert.equal(step(k, shown, "d", 1), k);
});

test("what is kept comes back the same; what was never written is left out part by part", () => {
  const k: ClientsKept = { folded: ["a"], names: { b: "Test" }, pinned: ["c"], order: ["c", "a", "b"], auto: true, tags: {}, groups: {} };
  assert.deepEqual(clientsFromKept(clientsToKeep(k)), k);
  assert.deepEqual(clientsFromKept(null), NO_CLIENTS);
  assert.deepEqual(clientsFromKept("{not json"), NO_CLIENTS);
  assert.deepEqual(clientsFromKept(JSON.stringify({ v: 99, folded: ["a"] })), NO_CLIENTS, "another version");
  const odd = clientsFromKept(JSON.stringify({ v: 1, folded: ["a", 7, "", "a"], names: { b: "  B  ", c: 5, d: "" }, pinned: "no", order: null, auto: "yes" }));
  assert.deepEqual(odd, { folded: ["a"], names: { b: "B" }, pinned: [], order: [], auto: false, tags: {}, groups: {} });
  const many = clientsFromKept(JSON.stringify({ v: 1, folded: Array.from({ length: MOST_KEPT + 50 }, (_, i) => `c${i}`) }));
  assert.equal(many.folded.length, MOST_KEPT);
  assert.equal(many.folded.at(-1), `c${MOST_KEPT + 49}`, "the newest stay");
});

test("the list's keys: arrows walk and fold, Alt+arrows reorder a client, F2 renames it; a page's left arrow goes to its client", () => {
  const client = { client: true, open: true };
  const folded = { client: true, open: false };
  const page = { client: false, open: true };
  assert.equal(rowStep(key("ArrowDown"), client), "next");
  assert.equal(rowStep(key("ArrowUp"), page), "prev");
  assert.equal(rowStep(key("Home"), page), "first");
  assert.equal(rowStep(key("End"), client), "last");
  assert.equal(rowStep(key("ArrowRight"), folded), "unfold");
  assert.equal(rowStep(key("ArrowRight"), client), "child");
  assert.equal(rowStep(key("ArrowLeft"), client), "fold");
  assert.equal(rowStep(key("ArrowLeft"), folded), null);
  assert.equal(rowStep(key("ArrowLeft"), page), "parent");
  assert.equal(rowStep(key("ArrowRight"), page), null);
  assert.equal(rowStep(key("F2"), client), "rename");
  assert.equal(rowStep(key("F2"), page), null);
  assert.equal(rowStep(key("ArrowUp", { altKey: true }), client), "up");
  assert.equal(rowStep(key("ArrowDown", { altKey: true }), client), "down");
  assert.equal(rowStep(key("ArrowDown", { altKey: true }), page), null);
  // Enter and Space are the buttons' own: a key that folds never activates or closes a client.
  for (const k of ["Enter", " ", "Delete", "Escape"]) assert.equal(rowStep(key(k), client), null, k);
  assert.equal(rowStep(key("ArrowDown", { ctrlKey: true }), client), null);
});

test("a client's marks say what needs a look in words, and its row's tooltip holds its whole path", () => {
  const quiet = marksOf({ unsaved: 0, profile: true, cutOff: 0, setup: { server: null, connections: [] } });
  assert.deepEqual(quiet, { unsaved: 0, warnings: [], writing: false });
  assert.deepEqual(marksOf({ unsaved: 0, profile: true, cutOff: 0, setup: undefined }).warnings, [], "a setup not read yet is no warning");
  const loud = marksOf({ unsaved: 2, profile: false, cutOff: 1, setup: { server: { path: "D:\\Server\\Data", gone: "not found" }, connections: [{ state: "writing" }, { state: "offline" }] } });
  assert.equal(loud.unsaved, 2);
  assert.equal(loud.writing, true);
  assert.equal(loud.warnings.length, 4);
  const title = rowTitle("Test server", "C:\\Clients\\EP6 copy\\data.sah", "Episode 6", loud, true);
  assert.match(title, /^Test server\nC:\\Clients\\EP6 copy\\data\.sah\nEpisode 6\nPinned\n2 unsaved documents\n/);
  assert.match(rowTitle("EP8", "C:\\EP8\\data.sah", null, quiet, false), /Profile not known$/);
});

test("a client's row carries its format profile as a chip, and no chip where no profile is known", () => {
  assert.equal(profileChip("Episodes 4 to 6"), "EP4–6");
  assert.equal(profileChip("Episode 8"), "EP8");
  assert.equal(profileChip(null), null);
  assert.equal(profileChip(undefined), null);
  assert.equal(profileChip("Archive"), null, "words that name no episode make no chip");
  const list = readFileSync("src/components/ClientList.tsx", "utf8");
  assert.match(list, /const chip = profileChip\(facts\?\.profile\?\.name\);/);
  assert.match(list, /\{chip && wide && <span className="client-chip" aria-hidden>\{chip\}<\/span>\}/, "the tooltip already says the profile in full");
});

test("the list in the page: a chevron of its own folds, the name activates, and neither closes a client", () => {
  const list = read("src/components/ClientList.tsx");
  // The chevron is a button of its own that says whether its client is unfolded, and only folds.
  assert.match(list, /aria-expanded=\{open\}/);
  assert.match(list, /aria-controls=\{pagesId\}/);
  assert.match(list, /onClick=\{\(\) => toggle\(\)\}/);
  const foldAt = list.indexOf("data-client-fold");
  const chevron = list.slice(foldAt, list.indexOf("data-client-name", foldAt));
  assert.ok(foldAt > 0 && chevron.length > 100, "the chevron's own markup");
  assert.doesNotMatch(chevron, /activate|closeTab/, "the chevron neither activates nor closes");
  // Folded pages are out of the keyboard's and a screen reader's way, and still in the page: nothing of them is closed.
  assert.match(list, /inert=\{!open\}/);
  // Closing goes through the tab's own close, which asks about unsaved work.
  assert.match(list, /useApp\.getState\(\)\.closeTab\(/);
  assert.doesNotMatch(list, /archiveClose|tableClose/);
  // The fold's movement is switched off for those who ask for less motion.
  assert.match(read("src/styles/studio.css"), /prefers-reduced-motion: reduce\)[^}]*\{[^}]*\.client-pages/s);
});

test("a carry swallows only the click its own release makes, and reads where it lands before it lets go of the client", () => {
  const list = read("src/components/ClientList.tsx");
  assert.match(list, /moved\.current = true;\s*setTimeout\(\(\) => \(moved\.current = false\)\);/);
  // The drop is read by the client carried, which the release has already let go of.
  assert.match(list, /const to = target\(e, h\.identity\);\s*setDrop\(null\);\s*if \(to\) set\(move\(kept, shown, h\.identity, to\.identity, to\.after\)\);/);
});

test("the list's state is the store's own, kept apart from the tabs and the client in front", () => {
  const store = read("src/stores/app.ts");
  assert.match(store, /clients: clientsFromKept\(keptClients\(\)\)/);
  assert.match(store, /localStorage\.setItem\(CLIENTS_KEPT, clientsToKeep\(s\.clients\)\)/);
  // A client the user opens comes unfolded; one reopened from the last run keeps what was remembered.
  assert.match(read("src/features/legacy/actions.ts"), /if \(front\) s\.setClients\(fold\(s\.clients, identityOf\(view\), false\)\)/);
});

test("a client's rows: only those it has; Changes only while something of it is not saved", () => {
  assert.deepEqual(sectionsOf({ client: true, unsaved: 0 }), ["tables", "folder", "server", "databases", "effects", "maps", "patches"]);
  assert.equal(sectionsOf({ client: true, unsaved: 2 }).at(-1), "changes");
  assert.deepEqual(sectionsOf({ client: false, unsaved: 3 }), [], "an archive that is no old client has no pages");
});

test("the list keeps a few rows in sight, and a short list takes no more room than it needs", () => {
  assert.equal(leastHeight(0), 0);
  assert.equal(leastHeight(2), 56);
  assert.equal(leastHeight(40), 112);
});
