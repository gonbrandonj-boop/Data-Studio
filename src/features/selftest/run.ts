// The page's side of `data-studio.exe --test-gizmos` (src-tauri/src/self_test.rs): the program opens this page in a
// window that is never shown, with the name of a self-test after `#self-test=` in its address; the page runs it here
// and tells the program what it found, which prints it and ends. The studio itself is not started in that window
// (main.tsx), and the studio's own window never has that address.

import { invoke } from "@tauri-apps/api/core";
import { viewChecks } from "./viewChecks.ts";

/** Runs the self-test named `name` and reports it. A name that is none, and a test that stops, are reported as
 *  refused: the program fails the start with those words. */
export async function runSelfTest(name: string): Promise<void> {
  let report: unknown;
  try {
    report = name === "view" ? { ...viewChecks(), page: navigator.userAgent } : { refused: `no self-test is named ${name}` };
  } catch (e) {
    report = { refused: `the self-test stopped: ${e instanceof Error ? e.message : String(e)}` };
  }
  // Told once. If the program does not take it (the studio itself was opened with this address), nothing more is done.
  await invoke("self_test_report", { report }).catch((e: unknown) => console.error("the self-test's report was not taken", e));
}
