// Key profiles in the Keys dialog: files naming key files by role and path, and recipe files by path (never a key's
// bytes), with what the owner confirmed of the client. This PC remembers the profile files used lately.
import { useState } from "react";
import { api, errorMessage, type SahKeyProfile } from "../../lib/api";
import { Button, TextInput } from "../../components/ui/primitives";
import { RECENT_PROFILES, withRecent } from "./sahInspect";

const remember = (path: string | null, without?: string) => {
  const all = withRecent(localStorage.getItem(RECENT_PROFILES), path).filter((p) => p !== without);
  localStorage.setItem(RECENT_PROFILES, JSON.stringify(all));
  return all;
};

export function SahProfiles() {
  const [recent, setRecent] = useState(() => withRecent(localStorage.getItem(RECENT_PROFILES), null));
  const [path, setPath] = useState<string | null>(null);
  const [profile, setProfile] = useState<SahKeyProfile | null>(null);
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
  const openAt = (at: string) =>
    run(async () => {
      try {
        setProfile(await api.sahProfileRead(at));
        setPath(at);
        setRecent(remember(at));
      } catch (e) {
        // A file gone or no longer a profile leaves the list.
        setRecent(remember(null, at));
        throw e;
      }
    });
  const openOne = async () => {
    const at = await api.pickFile("Choose a key profile", ["json"], "Key profiles");
    if (at) await openAt(at);
  };
  const create = () =>
    run(async () => {
      const at = await api.saveFile("Save the new key profile (paths only, no keys)", "key-profile.json", ["json"], "Key profiles");
      if (!at) return;
      const made: SahKeyProfile = { format: "sah-key-profile", version: 1, name: "New profile", keys: [], recipes: [] };
      await api.sahProfileWrite(at, made);
      setProfile(made);
      setPath(at);
      setRecent(remember(at));
    });
  const save = () =>
    run(async () => {
      if (path && profile) await api.sahProfileWrite(path, profile);
    });
  const change = (next: Partial<SahKeyProfile>) => profile && setProfile({ ...profile, ...next });
  const addKey = () =>
    run(async () => {
      const file = await api.pickFile("Choose a key file for the profile");
      if (file && profile) change({ keys: [...profile.keys, { role: profile.keys.length ? `key${profile.keys.length + 1}` : "key", path: file }] });
    });
  const addRecipe = () =>
    run(async () => {
      const file = await api.pickFile("Choose a recipe file for the profile", ["json"], "Recipe files");
      if (file && profile) change({ recipes: [...profile.recipes, { path: file }] });
    });
  return (
    <div className="mt-4">
      <h3 className="mb-2 border-t border-line pt-4 text-base font-semibold tracking-tight">Key profiles</h3>
      <p className="pb-2 text-sm text-text-2">
        A profile names key files by role and path, and the recipes that use them. It never holds a key.
      </p>
      {recent.map((p) => (
        <p key={p} className="flex items-center gap-2 text-2xs text-text-3">
          <span className="min-w-0 flex-1 truncate font-mono" title={p} data-selectable>
            {p}
          </span>
          <button type="button" className="text-gold hover:underline" disabled={busy} onClick={() => void openAt(p)}>
            Open
          </button>
        </p>
      ))}
      <div className="flex gap-2 pt-2">
        <Button disabled={busy} onClick={() => void create()}>
          New profile…
        </Button>
        <Button tone="ghost" disabled={busy} onClick={() => void openOne()}>
          Open a profile…
        </Button>
      </div>
      {profile && path && (
        <div className="mt-2 flex flex-col gap-1 rounded-sm border border-line bg-bg-1 p-3">
          <p className="truncate font-mono text-2xs text-text-3" title={path} data-selectable>
            {path}
          </p>
          <TextInput aria-label="Profile name" value={profile.name} onChange={(e) => change({ name: e.target.value })} />
          {profile.keys.map((k, i) => (
            <p key={i} className="flex items-center gap-2 text-2xs text-text-3">
              <TextInput
                aria-label="Role"
                className="w-28"
                value={k.role}
                onChange={(e) => change({ keys: profile.keys.map((x, j) => (j === i ? { ...x, role: e.target.value } : x)) })}
              />
              <span className="min-w-0 flex-1 truncate" title={k.path} data-selectable>
                {k.path}
              </span>
              <button type="button" className="text-gold hover:underline" onClick={() => change({ keys: profile.keys.filter((_, j) => j !== i) })}>
                Remove
              </button>
            </p>
          ))}
          {profile.recipes.map((r, i) => (
            <p key={i} className="flex items-center gap-2 text-2xs text-text-3">
              <span className="min-w-0 flex-1 truncate" title={r.path} data-selectable>
                Recipe: {r.path}
              </span>
              <button type="button" className="text-gold hover:underline" onClick={() => change({ recipes: profile.recipes.filter((_, j) => j !== i) })}>
                Remove
              </button>
            </p>
          ))}
          <textarea
            aria-label="Notes"
            placeholder="Notes"
            className="h-16 w-full rounded-sm border border-line-strong bg-bg-2 p-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none"
            value={profile.notes ?? ""}
            onChange={(e) => change({ notes: e.target.value })}
          />
          <p className="text-2xs text-text-3">{profile.ownerFingerprint ? "Keeps an owner fingerprint." : "No owner fingerprint yet."}</p>
          <div className="flex gap-2 pt-1">
            <Button tone="ghost" disabled={busy} onClick={() => void addKey()}>
              Add a key file…
            </Button>
            <Button tone="ghost" disabled={busy} onClick={() => void addRecipe()}>
              Add a recipe file…
            </Button>
            <Button tone="primary" disabled={busy} onClick={() => void save()}>
              Save
            </Button>
          </div>
        </div>
      )}
      {error && (
        <p className="mt-2 text-2xs text-warn" data-selectable>
          {error}
        </p>
      )}
    </div>
  );
}
