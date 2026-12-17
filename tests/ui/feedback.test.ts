import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  FEEDBACK_URL,
  feedbackPayload,
  feedbackProblem,
  feedbackText,
  osName,
  sendFeedback,
  TEXT_MAX,
  TITLE_MAX,
} from "../../src/features/about/feedback.ts";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

test("the payload holds the kind, the typed words, the version and the OS, nothing else", () => {
  const feature = feedbackPayload("feature", { title: "  Dark tables  ", text: "Please" }, "0.1.0", "windows");
  assert.deepEqual(feature, { kind: "feature", title: "Dark tables", text: "Please", version: "0.1.0", os: "windows" });
  const bug = feedbackPayload("bug", { title: "Crash", text: "It closed", steps: "Opened a map" }, "0.1.0", "linux");
  assert.deepEqual(Object.keys(bug).sort(), ["kind", "os", "text", "title", "version"]);
  assert.equal(bug.kind, "bug");
  // The bug's own field goes into the text, under its question.
  assert.ok(bug.text.startsWith("It closed"));
  assert.ok(bug.text.includes("What I did / what happened:\nOpened a map"));
  // An empty optional field adds nothing.
  assert.equal(feedbackPayload("bug", { title: "x", text: "y", steps: "  " }, "1", "macos").text, "y");
});

test("the OS is a bare family name, never the full user agent", () => {
  assert.equal(osName("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36"), "windows");
  assert.equal(osName("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15"), "macos");
  assert.equal(osName("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36"), "linux");
  assert.equal(osName("something else"), "other");
});

test("a title is required and every field has a limit", () => {
  assert.equal(feedbackProblem({ title: "ok", text: "" }), null);
  assert.ok(feedbackProblem({ title: "   ", text: "words" }));
  assert.ok(feedbackProblem({ title: "x".repeat(TITLE_MAX + 1), text: "" }));
  assert.equal(feedbackProblem({ title: "x".repeat(TITLE_MAX), text: "" }), null);
  assert.ok(feedbackProblem({ title: "ok", text: "x".repeat(TEXT_MAX + 1) }));
  assert.ok(feedbackProblem({ title: "ok", text: "", steps: "x".repeat(TEXT_MAX + 1) }));
});

test("with no server address the form offers Copy, and the text to copy holds what was typed", async () => {
  assert.equal(FEEDBACK_URL, "");
  const text = feedbackText(feedbackPayload("bug", { title: "Crash", text: "It closed", steps: "Opened a map" }, "0.1.0", "windows"));
  assert.ok(text.includes("Report a bug: Crash"));
  assert.ok(text.includes("It closed"));
  assert.ok(text.includes("Opened a map"));
  assert.ok(text.includes("0.1.0") && text.includes("windows"));
  // Nothing is sent without an address.
  await assert.rejects(sendFeedback("", feedbackPayload("feature", { title: "a", text: "" }, "1", "linux"), () => {
    throw new Error("fetch must not run");
  }));
  const form = read("../../src/features/about/FeedbackDialog.tsx");
  assert.ok(form.includes("FEEDBACK_URL ?"), "Send only when an address is set");
  assert.ok(form.includes("Sending is not set up yet"));
  assert.ok(form.includes(">Copy<") || form.includes("Copy\n"));
});

test("sending posts JSON and a failure is an error the form shows, keeping the words", async () => {
  const payload = feedbackPayload("feature", { title: "a", text: "b" }, "1", "linux");
  let seen: { url: string; init: RequestInit } | null = null;
  await sendFeedback("https://example.test/f", payload, async (url, init) => {
    seen = { url: String(url), init: init! };
    return new Response(null, { status: 204 });
  });
  assert.equal(seen!.url, "https://example.test/f");
  assert.equal(seen!.init.method, "POST");
  assert.deepEqual(JSON.parse(String(seen!.init.body)), payload);
  await assert.rejects(sendFeedback("https://example.test/f", payload, async () => new Response("no", { status: 500 })), /500/);
  const form = read("../../src/features/about/FeedbackDialog.tsx");
  // A failure sets the state only: the typed fields are separate state and stay.
  assert.ok(form.includes(`setState({ step: "failed"`));
});

test("About, Suggest a feature and Report a bug sit in the sidebar and load on first use", () => {
  const shell = read("../../src/components/Shell.tsx");
  assert.ok(shell.includes(`lazy(() => import("../features/about/AboutDialog"))`));
  assert.ok(shell.includes(`lazy(() => import("../features/about/FeedbackDialog"))`));
  for (const label of ["About", "Suggest a feature", "Report a bug"]) assert.ok(shell.includes(`label="${label}"`), label);
  const about = read("../../src/features/about/AboutDialog.tsx");
  assert.ok(about.includes("Developed by Velocity and Beno"));
  const conf = JSON.parse(read("../../src-tauri/tauri.conf.json")) as { productName: string };
  assert.equal(conf.productName, "Data Studio");
});

test("what was typed outlives the dialog: kept per kind until it is sent", async () => {
  const { clearDraft, draftOf, keepDraft } = await import("../../src/features/about/feedback.ts");
  assert.deepEqual(draftOf("bug"), { title: "", text: "", steps: "" });
  keepDraft("bug", { title: "Crash", text: "It closed", steps: "Opened a map" });
  keepDraft("feature", { title: "Dark", text: "", steps: "" });
  // Closed by Escape, the backdrop or X, then opened again: the same words.
  assert.deepEqual(draftOf("bug"), { title: "Crash", text: "It closed", steps: "Opened a map" });
  assert.equal(draftOf("feature").title, "Dark");
  clearDraft("bug");
  assert.deepEqual(draftOf("bug"), { title: "", text: "", steps: "" });
  assert.equal(draftOf("feature").title, "Dark", "the other kind is kept");
  clearDraft("feature");
  const form = read("../../src/features/about/FeedbackDialog.tsx");
  assert.ok(form.includes("useState(() => draftOf(kind))"), "the dialog opens with the kept words");
  assert.ok(form.includes("keepDraft(kind,"), "each keystroke is kept outside the dialog");
  // Cleared only once it was sent.
  assert.match(form, /await sendFeedback\([^)]*\)\);[\s\S]{0,160}clearDraftIf\(kind, sent\);\s*setState\(\{ step: "sent" \}\)/);
  assert.equal(form.match(/clearDraftIf\(/g)?.length, 1);
  // A dialog of the other kind is a new one, with that kind's words.
  assert.ok(read("../../src/components/Shell.tsx").includes("<FeedbackDialog key={dialog} kind={dialog}"));
});

test("the sent text has a total limit, only https is used, redirects are refused and a slow server times out", async () => {
  const { SENT_MAX } = await import("../../src/features/about/feedback.ts");
  const big = { title: "t", text: "x".repeat(TEXT_MAX), steps: "y".repeat(TEXT_MAX) };
  assert.ok(feedbackPayload("bug", big, "1", "windows").text.length > SENT_MAX);
  assert.match(feedbackProblem(big) ?? "", /together/);
  assert.equal(feedbackProblem({ title: "t", text: "x".repeat(TEXT_MAX), steps: "y".repeat(SENT_MAX - TEXT_MAX - 40) }), null);
  const never = () => {
    throw new Error("fetch must not run");
  };
  await assert.rejects(sendFeedback("https://example.test/f", feedbackPayload("bug", big, "1", "windows"), never), /together/);
  const payload = feedbackPayload("feature", { title: "a", text: "b" }, "1", "linux");
  await assert.rejects(sendFeedback("http://example.test/f", payload, never), /https/);
  await assert.rejects(sendFeedback("not a url", payload, never), /https/);
  let init: RequestInit | undefined;
  await sendFeedback("https://example.test/f", payload, async (_url, i) => ((init = i), new Response(null, { status: 204 })));
  assert.equal(init?.redirect, "error");
  assert.ok(init?.signal instanceof AbortSignal);
  await assert.rejects(
    sendFeedback("https://example.test/f", payload, async () => {
      throw new DOMException("signal timed out", "TimeoutError");
    }),
    /did not answer within 15 s/,
  );
});

test("a send that ends after the form was opened again clears the draft only if nothing was typed since", async () => {
  const { keepDraft, draftOf, clearDraftIf } = await import("../../src/features/about/feedback.ts");
  keepDraft("feature", { title: "A", text: "first", steps: "" });
  clearDraftIf("feature", { title: "A", text: "first and more" });
  assert.equal(draftOf("feature").text, "first", "words typed since stay");
  clearDraftIf("feature", { title: "A", text: "first" });
  assert.equal(draftOf("feature").text, "", "the sent draft goes");
});
