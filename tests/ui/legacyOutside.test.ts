import { test } from "node:test";
import assert from "node:assert/strict";
import { askAgain, offerQuestion, openedText, waitingText } from "../../src/features/legacy/outside.ts";

// A kept copy is in Windows' temporary folder, which Windows may empty.
const TEMP_WORDS = "Windows may empty its temporary folder (Disk Cleanup, Storage Sense): put it back, or save it elsewhere.";

const offer = { n: 3, archiveId: 1, name: "Data\\readme.txt", file: "D:\\Temp\\Data Studio\\open\\3\\readme.txt", size: 2048, sha256: "ab" };

test("a changed copy's question names the file, its copy and size, and what yes and Cancel do", () => {
  const q = offerQuestion(offer);
  assert.equal(q.title, "Put the changed Data\\readme.txt back?");
  assert.ok(q.text.includes(offer.file) && q.text.includes("2.00 KiB"), q.text);
  assert.match(q.text, /one Replace of Data\\readme\.txt in the change list, which Undo takes back/);
  assert.match(q.text, /Cancel changes nothing: the copy stays where it is, also when the studio closes, and is asked about again/);
  assert.ok(q.text.endsWith(`asked about again the next time the studio starts. ${TEMP_WORDS}`), q.text);
  assert.equal(q.yes, "Put it back");
});

test("the opened copy's words say where it is and when it is offered back", () => {
  const text = openedText("readme.txt", offer.file);
  assert.ok(text.startsWith(`readme.txt opens outside the studio from a copy: ${offer.file}.`), text);
  assert.match(text, /come back to the studio: a changed copy is offered as a Replace/);
  assert.match(text, /the copy goes only if it holds what the studio wrote, or what was put back and is still staged; anything else saved in its folder stays/);
});

test("an offer closed by another question is asked again; one the user cancelled is not", () => {
  assert.equal(askAgain(null), false);
  assert.equal(askAgain({ title: "Another question" }), true);
});

test("copies waiting for their client are named with their copy and client, once or several", () => {
  const one = { name: "Data\\readme.txt", file: offer.file, client: "C:\\Games\\EP4" };
  const text = waitingText([one]);
  assert.ok(text.startsWith("A file changed outside the studio waits to be put back: Data\\readme.txt ("), text);
  assert.ok(text.includes(offer.file) && text.includes("from the client in C:\\Games\\EP4"), text);
  assert.ok(text.includes(`Open its client, then come back to the studio: it is asked about then. ${TEMP_WORDS}`), text);
  assert.match(text, /Delete the copy there if you no longer want it\.$/);
  assert.match(waitingText([one, { ...one, name: "Data\\b.dds" }]), /^2 files changed outside the studio wait to be put back: .*; Data\\b\.dds .*Open the client each came from/);
});
