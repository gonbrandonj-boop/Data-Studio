// The recipe library and the help for a data.sah that does not open: shown under the key files in the Keys dialog.
// A recipe file says how a server made its data.sah (AES and other layers); it holds no key, only the names of the
// roles key files fill. preferences.json keeps each recipe, where it came from, and the paths bound to its roles.
import { useEffect, useState } from "react";
import { api, errorMessage, type SahRecipeDoc, type SahRecipeEntry } from "../../lib/api";
import { hasScript, layerWords, recipeNotes, roleNames, scriptRolesWords, showsKeyWrites } from "./sahRecipe";
import { Button } from "../../components/ui/primitives";
import { SahRecipeEditor, type EditorProps } from "./SahRecipeEditor";

/** What the editor is open on: a library recipe (its place) or a new one. */
type Editing = Omit<EditorProps, "onSave" | "onClose"> & { at: number | null; opened: number };

const NEW_RECIPE = JSON.stringify({ format: "sah-recipe", version: 1, name: "", layers: [] }, null, 2);

/** The library: Import, Export, Remove, enable, and a key file for each role; each change is saved at once. */
export function SahRecipes() {
  const [recipes, setRecipes] = useState<SahRecipeEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [editing, setEditing] = useState<Editing | null>(null);
  useEffect(() => {
    let live = true;
    api.prefsGet().then(
      (p) => {
        if (!live) return;
        setRecipes(p.sahRecipes ?? []);
      },
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, []);
  const save = async (next: SahRecipeEntry[]) => {
    setBusy(true);
    setError(null);
    try {
      const p = await api.prefsSetSahRecipes(next);
      setRecipes(p.sahRecipes ?? []);
      return true;
    } catch (e) {
      setError(errorMessage(e));
      return false;
    } finally {
      setBusy(false);
    }
  };
  const run = async (step: () => Promise<void>) => {
    setError(null);
    try {
      await step();
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const importOne = () =>
    run(async () => {
      const path = await api.pickFile("Choose a data.sah recipe file", ["json"], "Recipe files");
      if (!path || !recipes) return;
      const doc = await api.sahRecipeRead(path);
      const added = new Date().toISOString().slice(0, 10);
      await save([...recipes, { doc, enabled: true, source: `imported from ${path}`, added, roles: {} }]);
    });
  const exportOne = (r: SahRecipeEntry) =>
    run(async () => {
      const path = await api.saveFile("Save the recipe (no keys are written)", `${r.doc.name || "recipe"}.json`, ["json"], "Recipe files");
      if (path) await api.sahRecipeWrite(path, r.doc);
    });
  const update = (i: number, change: Partial<SahRecipeEntry>) => recipes && save(recipes.map((r, j) => (j === i ? { ...r, ...change } : r)));
  const bind = (i: number, role: string) =>
    run(async () => {
      const path = await api.pickFile(`Choose the key file for the role “${role}”`);
      const entry = recipes?.[i];
      if (path && entry) await update(i, { roles: { ...entry.roles, [role]: path } });
    });
  const edit = (r: SahRecipeEntry, at: number | null) =>
    setEditing({ at, opened: Date.now(), text: JSON.stringify(r.doc, null, 2), roles: r.roles, scripts: r.scripts ?? false, keyWrites: r.keyWrites ?? false });
  const editFile = () =>
    run(async () => {
      const path = await api.pickFile("Choose a recipe file to edit", ["json"], "Recipe files");
      if (path) setEditing({ at: null, opened: Date.now(), text: await api.sahRecipeText(path), roles: {}, scripts: false, keyWrites: false });
    });
  /** The edited recipe kept: in place of the one edited, or added; bindings to roles it no longer has are dropped. */
  const keep = async (at: number | null, doc: SahRecipeDoc, bound: Record<string, string>) => {
    if (!recipes) return;
    const roles = Object.fromEntries(roleNames(doc).flatMap((n) => (bound[n] ? [[n, bound[n]]] : [])));
    const added = new Date().toISOString().slice(0, 10);
    const next = at === null ? [...recipes, { doc, enabled: true, source: "made in the editor", added, roles }] : recipes.map((r, j) => (j === at ? { ...r, doc, roles } : r));
    if (!(await save(next))) throw new Error("The recipe was not saved: see the reason under the recipes");
    // Saved as a new one: later saves replace it.
    if (at === null) setEditing((e) => e && { ...e, at: recipes.length });
  };
  return (
    <div className="mt-4">
      <h3 className="mb-2 border-t border-line pt-4 text-base font-semibold tracking-tight">Recipes</h3>
      <p className="pb-2 text-sm text-text-2">
        Import a recipe if automatic detection fails. It describes how the server encoded <code>data.sah</code>, including AES, compression,
        XOR or a script. Recipes contain only key file names. You choose which files to use for each role.
      </p>
      {recipes?.length === 0 && <p className="py-1 text-xs text-text-2">No recipes yet.</p>}
      {recipes?.map((r, i) =>
        r.unread ? (
          // Kept as the preferences hold it and sent back unchanged; its recipe is not read here.
          <div key={`${i}-unread`} className="border-b border-line py-1">
            <div className="flex items-center gap-2">
              <span className="min-w-0 flex-1 truncate text-xs text-text-2">Recipe {i + 1} (not read)</span>
              <Button tone="ghost" disabled={busy} onClick={() => void save(recipes.filter((_, j) => j !== i))}>
                Remove
              </Button>
            </div>
            <p className="text-2xs text-warn" data-selectable>
              This recipe is kept but not used: {r.problem || "it did not read"}.
            </p>
          </div>
        ) : (
          <div key={`${i}-${r.doc.name ?? ""}`} className="border-b border-line py-1">
            <div className="flex items-center gap-2">
              <input type="checkbox" checked={r.enabled} disabled={busy} title="Tried when a data.sah opens" onChange={(e) => void update(i, { enabled: e.target.checked })} />
              <span className="min-w-0 flex-1 truncate text-xs text-text-0" title={r.doc.about || undefined}>
                {r.doc.name || `Recipe ${i + 1}`} <span className="text-text-3">({layerWords(r.doc)})</span>
              </span>
              <Button tone="ghost" disabled={busy} onClick={() => edit(r, i)}>
                Edit / Inspect…
              </Button>
              <Button tone="ghost" disabled={busy} onClick={() => void exportOne(r)}>
                Export…
              </Button>
              <Button tone="ghost" disabled={busy} onClick={() => void save(recipes.filter((_, j) => j !== i))}>
                Remove
              </Button>
            </div>
            <p className="truncate text-2xs text-text-3" title={r.source}>
              {r.source || "made here"}
              {r.added ? `, ${r.added}` : ""}
            </p>
            {hasScript(r.doc.layers) && (
              <label className="flex items-center gap-2 text-2xs text-text-3">
                <input type="checkbox" checked={r.scripts ?? false} disabled={busy} onChange={(e) => void update(i, { scripts: e.target.checked })} />
                Allow its scripts to run (sandboxed; off unless you turn it on). They see: {scriptRolesWords(r.facts)}
              </label>
            )}
            {showsKeyWrites(r) && (
              <label className="flex items-center gap-2 text-2xs text-text-3">
                <input type="checkbox" checked={r.keyWrites ?? false} disabled={busy} onChange={(e) => void update(i, { keyWrites: e.target.checked })} />
                Allow key writes <span className="text-warn">({r.facts?.keyWritesWarning})</span>
              </label>
            )}
            {recipeNotes(r).length > 0 && (
              <ul className="list-disc pl-4 text-2xs text-warn" data-selectable>
                {recipeNotes(r).map((n, k) => (
                  <li key={k}>{n}</li>
                ))}
              </ul>
            )}
            {roleNames(r.doc).map((role) => (
              <p key={role} className="flex items-center gap-2 text-2xs text-text-3">
                <span className="min-w-0 flex-1 truncate" title={r.roles[role]} data-selectable>
                  {role}: {r.roles[role] ?? "no key file yet"}
                </span>
                <button type="button" className="text-gold hover:underline" disabled={busy} onClick={() => void bind(i, role)}>
                  Choose…
                </button>
              </p>
            ))}
          </div>
        ),
      )}
      <div className="pt-2">
        <Button disabled={busy || recipes === null} onClick={() => void importOne()}>
          Import a recipe file…
        </Button>
        <Button tone="ghost" disabled={busy || recipes === null} onClick={() => void editFile()}>
          Edit a recipe file…
        </Button>
        <Button tone="ghost" disabled={busy || recipes === null} onClick={() => setEditing({ at: null, opened: Date.now(), text: NEW_RECIPE, roles: {}, scripts: false, keyWrites: false })}>
          New recipe…
        </Button>
      </div>
      {editing && (
        <SahRecipeEditor
          key={editing.opened}
          {...editing}
          onSave={(doc, roles) => keep(editing.at, doc, roles)}
          onClose={() => setEditing(null)}
        />
      )}
      {error && (
        <p className="mt-2 text-2xs text-warn" data-selectable>
          {error}
        </p>
      )}
      <SahHelp />
    </div>
  );
}

/** What a data.sah's bytes say, and with its index in plain form, what an xor or a stream cipher did to it. */
function SahHelp() {
  const [words, setWords] = useState<string[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const look = async (withPlain: boolean) => {
    setError(null);
    const path = await api.pickFile("Choose the data.sah that does not open", ["sah"], "data.sah");
    if (!path) return;
    const plain = withPlain ? await api.pickFile("Choose the same index in plain form (an old client's data.sah)", ["sah"], "data.sah") : null;
    if (withPlain && !plain) return;
    setBusy(true);
    try {
      setWords(await api.sahHelp(path, plain));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="mt-4">
      <h3 className="mb-2 border-t border-line pt-4 text-base font-semibold tracking-tight">Troubleshoot a data.sah file</h3>
      <div className="flex gap-2">
        <Button tone="ghost" disabled={busy} onClick={() => void look(false)}>
          What its bytes say…
        </Button>
        <Button tone="ghost" disabled={busy} onClick={() => void look(true)}>
          Compare with its plain form…
        </Button>
      </div>
      {words && (
        <ul className="mt-2 list-disc pl-4 text-2xs text-text-2" data-selectable>
          {words.map((w, i) => (
            <li key={i}>{w}</li>
          ))}
        </ul>
      )}
      {error && (
        <p className="mt-2 text-2xs text-warn" data-selectable>
          {error}
        </p>
      )}
    </div>
  );
}
