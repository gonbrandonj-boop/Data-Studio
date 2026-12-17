// Check for updates (sidebar): reads the version list when it opens, shows the highlights of each, and downloads
// a newer version once it is asked to.
import { useEffect, useRef, useState } from "react";
import { ScrollText } from "lucide-react";
import { version } from "../../../package.json";
import { errorMessage } from "../../lib/api";
import { formatBytes } from "../../lib/format";
import { Badge, Button } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { Modal } from "../../components/Modal";
import { checkUpdates, compareVersions, downloadRelease, UPDATES_URL, type Release } from "./updates";

type CheckState = { step: "checking" } | { step: "failed"; error: string } | { step: "done"; releases: Release[] };
type SaveState = { step: "idle" | "loading" | "saved" } | { step: "failed"; error: string };

const fileName = (r: Release) => `data-studio-${r.version}.zip`;

/** Hands the checked file to the webview, which saves it, as a rule in the Downloads folder. */
function save(blob: Blob, name: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = name;
  a.click();
  // The webview reads the file after the click; it never says when it is done.
  setTimeout(() => URL.revokeObjectURL(a.href), 60_000);
}

export default function UpdatesDialog({ onClose }: { onClose: () => void }) {
  const [check, setCheck] = useState<CheckState>({ step: "checking" });
  const [saving, setSaving] = useState<SaveState>({ step: "idle" });
  const going = useRef<AbortController>(null);
  const releases = check.step === "done" ? check.releases : [];
  const newest = releases[0];
  const newer = newest && compareVersions(newest.version, version) > 0 ? newest : null;

  const look = () => {
    setCheck({ step: "checking" });
    checkUpdates(UPDATES_URL).then(
      (found) => setCheck({ step: "done", releases: found }),
      (e: unknown) => setCheck({ step: "failed", error: errorMessage(e) }),
    );
  };
  useEffect(() => {
    if (UPDATES_URL) look();
    // Closing the dialog stops a download.
    return () => going.current?.abort();
  }, []);

  const download = async (release: Release) => {
    const stop = (going.current = new AbortController());
    setSaving({ step: "loading" });
    try {
      save(await downloadRelease(UPDATES_URL, release, stop.signal), fileName(release));
      setSaving({ step: "saved" });
    } catch (e) {
      if (!stop.signal.aborted) setSaving({ step: "failed", error: errorMessage(e) });
    }
  };

  return (
    <Modal
      title="Check for updates"
      onClose={onClose}
      width={480}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>
            Close
          </Button>
          {releases.some((r) => r.changes) && (
            <Button
              icon={ScrollText}
              // Closing the window would stop a download.
              disabled={saving.step === "loading"}
              onClick={() => {
                useApp.getState().openScreen("changelog", "What's new");
                onClose();
              }}
            >
              Full changelog
            </Button>
          )}
          {check.step === "failed" && (
            <Button tone="primary" onClick={look}>
              Check again
            </Button>
          )}
          {newer && (
            <Button tone="primary" disabled={saving.step === "loading"} onClick={() => void download(newer)}>
              {saving.step === "loading" ? "Downloading …" : saving.step === "idle" ? "Download" : "Download again"}
            </Button>
          )}
        </>
      }
    >
      <div className="flex flex-col gap-3" aria-busy={check.step === "checking" && !!UPDATES_URL}>
        <p className="text-sm text-text-1" role="status">
          {!UPDATES_URL
            ? `Checking for updates is not set up yet. You have version ${version}.`
            : check.step === "checking"
              ? "Checking …"
              : check.step === "done" && (newer ? `Version ${newer.version} is available (${formatBytes(newer.size)}). You have ${version}.` : `You are up to date (version ${version}).`)}
        </p>
        {check.step === "failed" && (
          <p className="text-xs text-err" role="alert">
            Not checked: {check.error}.
          </p>
        )}
        {newer && (
          <p className="text-xs text-text-1" role="status">
            {saving.step === "loading" && "Downloading … Closing this window stops it."}
            {saving.step === "saved" && `The download is complete and matches the version list. Look for ${fileName(newer)} in your Downloads folder. Once it is there, close the studio, then unpack it over the old one.`}
          </p>
        )}
        {saving.step === "failed" && (
          <p className="text-xs text-err" role="alert">
            Not downloaded: {saving.error}. Nothing was saved.
          </p>
        )}
        {releases.map((r) => (
          <section key={r.version} className="border-t border-line pt-3">
            <h3 className="flex items-center gap-2 text-sm font-semibold text-text-0">
              {r.version}
              {r.version === version && <Badge>Installed</Badge>}
              {compareVersions(r.version, version) > 0 && <Badge tone="gold">New</Badge>}
              <span className="ml-auto text-xs font-normal text-text-2">{r.date}</span>
            </h3>
            <ul className="mt-1.5 list-disc pl-4 text-xs break-words text-text-1">
              {r.notes.map((note, i) => (
                <li key={i}>{note}</li>
              ))}
            </ul>
          </section>
        ))}
        {UPDATES_URL && <p className="text-2xs text-text-3">Checked when the studio starts and when this window opens. It only reads the version list. The studio adds nothing about you or your files; the server sees your IP address, as any website does.</p>}
      </div>
    </Modal>
  );
}
