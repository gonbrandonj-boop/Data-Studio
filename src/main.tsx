import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import "@fontsource/ibm-plex-sans/400.css";
import "@fontsource/ibm-plex-sans/500.css";
import "@fontsource/ibm-plex-sans/600.css";
import "@fontsource-variable/jetbrains-mono";
import "./styles/index.css";
import { App } from "./App";
import { applyMotion, savedMotion } from "./lib/motion.ts";
import { applyTheme, savedTheme } from "./lib/theme.ts";

/** The address of the window `data-studio.exe --test-gizmos` opens and never shows (features/selftest/run.ts). */
const SELF_TEST = "#self-test=";
const selfTest = location.hash.startsWith(SELF_TEST) ? location.hash.slice(SELF_TEST.length) : null;

const root = document.getElementById("root");
if (selfTest !== null) {
  // The studio is not started in that window: the self-test runs, reports, and the program ends.
  // A self-test that does not load says so at once, so the program does not wait its whole time for a report.
  import("./features/selftest/run.ts")
    .then((m) => m.runSelfTest(selfTest))
    .catch((e: unknown) => invoke("self_test_report", { report: { refused: `the self-test did not load: ${e instanceof Error ? e.message : String(e)}` } }))
    .catch((e: unknown) => console.error("the self-test's report was not taken", e));
} else {
  applyTheme(savedTheme());
  applyMotion(savedMotion());
  if (root) {
    createRoot(root).render(
      <StrictMode>
        <App />
      </StrictMode>,
    );
  }
}
