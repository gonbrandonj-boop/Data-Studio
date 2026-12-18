// The recipe editor in the Keys dialog: a recipe's JSON, checked by the engine as it is typed, saved to the library or
// exported; under it the step inspector, which opens a data.sah with it one layer at a time and offers its hints'
// patches, and, once a client opens, "This opened right". Key files are named by path; no key byte comes here.
import { useEffect, useState } from "react";
import { api, errorMessage, type SahInspection, type SahRecipeChecked, type SahRecipeDoc } from "../../lib/api";
import { Button } from "../../components/ui/primitives";
import { roleNames } from "./sahRecipe";
import { applyPatch, hexGroups, RECENT_PROFILES, withRecent } from "./sahInspect";
import { useApp } from "../../stores/app";

/** Exports `doc` to a recipe file the user picks, and says what went out in clear with it. */
export async function exportRecipe(doc: SahRecipeDoc) {
  const path = await api.saveFile("Save the recipe (no keys are written)", `${doc.name || "recipe"}.json`, ["json"], "Recipe files");
  if (!path) return;
  const notes = await api.sahRecipeWrite(path, doc);
  useApp.getState().toast(notes.length ? "warn" : "ok", [`Recipe exported to ${path}.`, ...notes].join(" "), notes.length ? "message" : undefined);
}

export interface EditorProps {
  /** The recipe's text to start from. */
  text: string;
  /** The key file bound to each role, by path. */
  roles: Record<string, string>;
  scripts: boolean;
  keyWrites: boolean;
  /** Keeps the checked recipe in the library (in place of the one edited, or as a new one). */
  onSave: (doc: SahRecipeDoc, roles: Record<string, string>) => Promise<void>;
  onClose: () => void;
}

export function SahRecipeEditor({ text: initial, roles: bound, scripts, keyWrites, onSave, onClose }: EditorProps) {
  const [text, setText] = useState(initial);
  const [checked, setChecked] = useState<SahRecipeChecked | null>(null);
  const [roles, setRoles] = useState(bound);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    // Checked a moment after typing stops.
    const t = setTimeout(() => {
      api.sahRecipeCheck(text).then(
        (c) => live && setChecked(c),
        (e: unknown) => live && setError(errorMessage(e)),
      );
    }, 250);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [text]);
  const run = async (step: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await step();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const doc = checked?.doc ?? null;
  const exportIt = () =>
    run(async () => {
      if (doc) await exportRecipe(doc);
    });
  const bind = (role: string) =>
    run(async () => {
      const path = await api.pickFile(`Choose the key file for the role “${role}”`);
      if (path) setRoles({ ...roles, [role]: path });
    });
  return (
    <div className="mt-2 rounded-sm border border-line bg-bg-1 p-3">
      <div className="mb-2 flex items-center gap-2">
        <h4 className="min-w-0 flex-1 truncate text-sm font-semibold">Recipe editor{doc?.name ? `: ${doc.name}` : ""}</h4>
        <Button tone="primary" disabled={busy || !doc} onClick={() => void run(() => onSave(doc!, roles))}>
          Save to library
        </Button>
        <Button tone="ghost" disabled={busy || !doc} onClick={() => void exportIt()}>
          Export…
        </Button>
        <Button tone="ghost" onClick={onClose}>
          Close
        </Button>
      </div>
      <textarea
        aria-label="Recipe JSON"
        spellCheck={false}
        className="h-56 w-full rounded-sm border border-line-strong bg-bg-2 p-2 font-mono text-xs text-text-0 focus:border-gold/70 focus:outline-none"
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      {checked?.problem && (
        <p className="text-2xs text-warn" data-selectable>
          {checked.problem}
        </p>
      )}
      {doc && <p className="text-2xs text-text-3">The recipe checks.</p>}
      {(checked?.notes.length ?? 0) > 0 && (
        <ul className="list-disc pl-4 text-2xs text-warn" data-selectable>
          {checked!.notes.map((n, k) => (
            <li key={k}>{n}</li>
          ))}
        </ul>
      )}
      {doc &&
        roleNames(doc).map((role) => (
          <p key={role} className="flex items-center gap-2 text-2xs text-text-3">
            <span className="min-w-0 flex-1 truncate" title={roles[role]} data-selectable>
              {role}: {roles[role] ?? "no key file yet"}
            </span>
            <button type="button" className="text-gold hover:underline" disabled={busy} onClick={() => void bind(role)}>
              Choose…
            </button>
          </p>
        ))}
      {error && (
        <p className="mt-1 text-2xs text-warn" data-selectable>
          {error}
        </p>
      )}
      {doc && (
        <SahInspect
          doc={doc}
          roles={roles}
          scripts={scripts}
          keyWrites={keyWrites}
          onApply={(patch) => {
            try {
              setText(applyPatch(text, patch));
            } catch (e) {
              setError(errorMessage(e));
            }
          }}
        />
      )}
    </div>
  );
}

/** The step inspector, and the owner's confirmation once a client opens. */
function SahInspect({
  doc,
  roles,
  scripts,
  keyWrites,
  onApply,
}: {
  doc: SahRecipeDoc;
  roles: Record<string, string>;
  scripts: boolean;
  keyWrites: boolean;
  onApply: (patch: Parameters<typeof applyPatch>[1]) => void;
}) {
  const [file, setFile] = useState<string | null>(null);
  const [seen, setSeen] = useState<SahInspection | null>(null);
  const [label, setLabel] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async (step: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await step();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const inspect = (path: string) =>
    run(async () => {
      setFile(path);
      setLabel(null);
      setSeen(await api.sahInspect(path, doc, roles, scripts));
    });
  const pick = async () => {
    const path = await api.pickFile("Choose the data.sah (or data.saf) to open with this recipe", ["sah", "saf"], "Client files");
    if (path) await inspect(path);
  };
  const open = () => ({ sah: file!, doc, roles, scripts, keyWrites });
  const confirm = (inProfile: boolean) =>
    run(async () => {
      const profile = inProfile ? await api.pickFile("Choose the key profile to keep the fingerprint in", ["json"], "Key profiles") : null;
      if (inProfile && !profile) return;
      const out = await api.saveFile("Save the owner fingerprint (hashes only)", "owner-fingerprint.json", ["json"], "Fingerprints");
      if (!out) return;
      setLabel(await api.sahOwnerConfirm(open(), out, profile, new Date().toISOString().slice(0, 10)));
      if (profile) localStorage.setItem(RECENT_PROFILES, JSON.stringify(withRecent(localStorage.getItem(RECENT_PROFILES), profile)));
    });
  const check = () =>
    run(async () => {
      const fp = await api.pickFile("Choose an owner fingerprint, or a key profile keeping one", ["json"], "Fingerprints");
      if (fp) setLabel(await api.sahOwnerLabel(open(), fp));
    });
  const nm = seen?.nearMiss;
  const isIndex = file?.toLowerCase().endsWith(".sah") ?? false;
  return (
    <div className="mt-3 border-t border-line pt-2">
      <div className="flex items-center gap-2">
        <h4 className="min-w-0 flex-1 truncate text-sm font-semibold" title={file ?? undefined}>
          Step inspector{file ? `: ${file}` : ""}
        </h4>
        <Button tone="ghost" disabled={busy} onClick={() => void pick()}>
          Choose a file…
        </Button>
        <Button tone="ghost" disabled={busy || !file} onClick={() => file && void inspect(file)}>
          Inspect again
        </Button>
      </div>
      {busy && <p className="text-2xs text-text-3">Working…</p>}
      {seen && (
        <table className="mt-1 w-full text-2xs" data-selectable>
          <thead className="text-left text-text-3">
            <tr>
              <th className="pr-2 font-medium">#</th>
              <th className="pr-2 font-medium">Layer</th>
              <th className="pr-2 text-right font-medium">In</th>
              <th className="pr-2 text-right font-medium">Out</th>
              <th className="pr-2 text-right font-medium">Entropy</th>
              <th className="font-medium">First bytes</th>
            </tr>
          </thead>
          <tbody className="text-text-1">
            {seen.layers.map((l, i) => (
              <tr key={i}>
                <td className="pr-2">{i + 1}</td>
                <td className="pr-2">{l.kindWords}</td>
                <td className="pr-2 text-right">{l.inLen}</td>
                <td className="pr-2 text-right">{l.outLen}</td>
                <td className="pr-2 text-right">{l.entropy.toFixed(2)}</td>
                <td className="font-mono">{l.head ? hexGroups(l.head) : "—"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {nm && (
        <div className="mt-1 text-2xs" data-selectable>
          <p className={nm.opened ? "text-text-1" : "text-warn"}>
            {nm.opened ? "Every layer opened." : nm.failing ? `Layer ${nm.failing.layer} (${nm.failing.kindWords}) failed: ${nm.failing.reason}` : "It did not open."}
          </p>
          {nm.lastStructured && (
            <p className="text-text-3">
              Last structured layer: {nm.lastStructured.layer} ({nm.lastStructured.why})
            </p>
          )}
          {nm.hints.map((h, i) => (
            <p key={i} className="flex items-center gap-2 text-text-2">
              <span className="min-w-0 flex-1">{h.message}</span>
              {h.suggestedPatch && (
                <button type="button" className="text-gold hover:underline" onClick={() => onApply(h.suggestedPatch!)}>
                  Apply
                </button>
              )}
            </p>
          ))}
        </div>
      )}
      {nm?.opened && isIndex && (
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <Button disabled={busy} onClick={() => void confirm(false)} title="Hashes its index and every entry of the data.saf beside it">
            This opened right…
          </Button>
          <Button tone="ghost" disabled={busy} onClick={() => void confirm(true)}>
            This opened right, keep in a profile…
          </Button>
          <Button tone="ghost" disabled={busy} onClick={() => void check()}>
            Check against a fingerprint…
          </Button>
        </div>
      )}
      {label && (
        <p className="mt-1 text-2xs text-text-1" data-selectable>
          Label: {label}
        </p>
      )}
      {error && (
        <p className="mt-1 text-2xs text-warn" data-selectable>
          {error}
        </p>
      )}
    </div>
  );
}
