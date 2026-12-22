// A client's episode profile: the row in its Properties and the dialog behind it. A profile says which form each of
// the client's tables is expected in (src-tauri/src/legacy/profiles.rs); giving a client one changes how nothing is
// read or saved, it only lists the tables that are in another form. The dialog also takes a profile file in (shown
// before it is written), writes one out, and takes one out of the registry.

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Modal } from "../../components/Modal";
import { Banner } from "../../components/ui/Banner";
import { Button, cx } from "../../components/ui/primitives";
import { api, errorMessage } from "../../lib/api";
import { tableLeaf } from "../../lib/legacy/evidenceWords";
import { checkText, exportName, listed, profileLine, profileShort, type ClientProfile, type Imported, type Profile, type Registry } from "../../lib/legacy/profileWords";
import { useApp } from "../../stores/app";

const read = (id: number) => invoke<ClientProfile>("legacy_client_profile", { id });

/** The row in a client's Properties: the profile it was given, and a way to the dialog. */
export function ClientEpisodeProfile({ archiveId }: { archiveId: number }) {
  const [got, setGot] = useState<{ of: number; client?: ClientProfile; error?: string } | null>(null);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    let live = true;
    read(archiveId)
      .then((client) => live && setGot({ of: archiveId, client }))
      .catch((e) => live && setGot({ of: archiveId, error: errorMessage(e) }));
    return () => {
      live = false;
    };
  }, [archiveId]);
  const now = got?.of === archiveId ? got : null; // another client's answer is never shown under this one
  const short = profileShort(now?.client ?? null);
  return (
    <div className="mt-2 flex items-center justify-between gap-2 border-t border-line pt-2 text-xs text-text-2">
      <span className="shrink-0 whitespace-nowrap" title="Which episode's forms this client's tables are expected in. You give it; the studio checks the tables against it and changes nothing by it.">Episode profile</span>
      <span className="flex min-w-0 items-center gap-2">
        <span className={cx("truncate text-right", now?.error || short.warn ? "text-warn" : "text-text-0")}>{now?.error ? "Not read" : short.text}</span>
        <button type="button" className="shrink-0 underline hover:text-text-0" onClick={() => setOpen(true)}>Choose…</button>
      </span>
      {open && <EpisodeProfiles archiveId={archiveId} onClose={() => setOpen(false)} onChanged={(client) => setGot({ of: archiveId, client })} />}
    </div>
  );
}

function EpisodeProfiles({ archiveId, onClose, onChanged }: { archiveId: number; onClose: () => void; onChanged: (c: ClientProfile) => void }) {
  const toast = useApp((s) => s.toast);
  const askConfirm = useApp((s) => s.askConfirm);
  const [registry, setRegistry] = useState<Registry | null>(null);
  const [client, setClient] = useState<ClientProfile | null>(null);
  const [shown, setShown] = useState<string | null>(null); // the profile whose tables are listed
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [incoming, setIncoming] = useState<{ path: string; dry: Imported } | null>(null);

  const load = useCallback(async () => {
    try {
      const [r, c] = await Promise.all([invoke<Registry>("profiles_list"), read(archiveId)]);
      setRegistry(r);
      setClient(c);
      onChanged(c);
      setShown((was) => (was && r.profiles.some((p) => p.id === was) ? was : (c.profile?.id ?? r.profiles[0]?.id ?? null)));
    } catch (e) {
      setError(errorMessage(e));
    }
    // `onChanged` is left out: the row makes a new one each render, and it only sets the row's own state.
  }, [archiveId]);
  useEffect(() => void load(), [load]);

  const run = async (work: () => Promise<unknown>, done?: string) => {
    setBusy(true);
    setError(null);
    try {
      await work();
      if (done) toast("ok", done);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const give = (profile: string | null) => run(() => invoke<ClientProfile>("legacy_set_client_profile", { id: archiveId, profile }));

  const pick = async () => {
    const path = await api.pickFile("Choose a profile file", ["json", "toml"], "Profile files");
    if (!path) return;
    setError(null);
    try {
      setIncoming({ path, dry: await invoke<Imported>("profiles_import", { path, dry: true }) });
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const takeIn = (path: string, name: string) => {
    setIncoming(null);
    void run(() => invoke<Imported>("profiles_import", { path, dry: false }), `Profile "${name}" is in the registry`);
  };
  const writeOut = async (p: Profile, toml: boolean) => {
    const path = await api.saveFile(`Save the profile "${p.name}"`, exportName(p, toml), [toml ? "toml" : "json"], "Profile files");
    if (path) void run(() => invoke("profiles_export", { id: p.id, path }), `Profile "${p.name}" saved to ${path}`);
  };
  const takeOut = (p: Profile) =>
    askConfirm({
      title: `Take "${p.name}" out of the registry?`,
      text: "Its file in the studio's own folder is deleted. Save it to a file first if you want it back later. A client that was given it keeps the name and says the profile is not there.",
      yes: "Take it out",
      onYes: () => void run(() => invoke("profiles_remove", { id: p.id }), `Profile "${p.name}" was taken out`),
      onNo: () => undefined,
    });

  const all = registry ? listed(registry.profiles) : [];
  const detail = all.find((p) => p.id === shown) ?? null;
  return (
    <Modal title="Episode profile" width={760} onClose={onClose} footer={<Button tone="ghost" onClick={onClose}>Close</Button>}>
      <div className="flex min-h-0 flex-col gap-3 overflow-y-auto px-4 py-3 text-sm text-text-1">
        <p>
          A profile says which form each table of a client is expected in. Give this client one and the studio lists the tables that are in another form. It changes how nothing is read or saved, and nothing is written into the client's folder.
        </p>
        {error && <Banner tone="err" title="Not done">{error}</Banner>}
        {incoming && (
          <section aria-label="The profile file you chose" className="rounded-sm border border-gold/60 p-3">
            <p className="text-text-0">
              {incoming.dry.replaces ? `"${incoming.dry.profile.name}" replaces the profile of the same id. What changes:` : "This profile would be added:"}
            </p>
            <ul className="mt-1 list-disc pl-4 text-xs" data-selectable>
              {incoming.dry.changes.map((c) => <li key={c}>{c}</li>)}
            </ul>
            <p className="mt-1 text-2xs break-all text-text-3">From {incoming.path}. Nothing is written until you press the button; the file you chose stays where it is.</p>
            <div className="mt-2 flex justify-end gap-2">
              <Button tone="ghost" onClick={() => setIncoming(null)}>Cancel</Button>
              <Button tone="primary" disabled={busy} onClick={() => takeIn(incoming.path, incoming.dry.profile.name)}>{incoming.dry.replaces ? "Replace it" : "Add it"}</Button>
            </div>
          </section>
        )}
        {client && (
          <section aria-label="This client" className="rounded-sm border border-line p-3">
            <p className={cx("font-semibold", client.other.length + client.unread.length > 0 || client.missing ? "text-warn" : "text-text-0")}>{checkText(client)}</p>
            {client.other.length > 0 && (
              <ul className="mt-2 flex flex-col gap-1.5 text-xs" data-selectable>
                {client.other.map((o) => (
                  <li key={o.path}>
                    <span className="font-mono text-text-0" title={o.path}>{tableLeaf(o.path)}</span> is {o.form}. {o.pinned ? "The profile names" : `${client.profile?.name ?? "The profile"} has`}: {o.expected.join("; or ")}.
                  </li>
                ))}
              </ul>
            )}
            {client.unread.length > 0 && (
              <ul className="mt-2 list-disc pl-4 text-xs" data-selectable>
                {client.unread.map((u) => <li key={u}>{u}</li>)}
              </ul>
            )}
            {client.fromProject && <p className="mt-2 text-xs text-text-2">Nobody chose this here: it is the episode set for this client's project. Choose another, or None, and that stands instead; the project's own setting is left as it is.</p>}
            {client.other.length > 0 && <p className="mt-2 text-xs text-text-2">To put a table in another form, open it and use Format. Nothing is changed from here.</p>}
          </section>
        )}
        {!registry && !error && <p className="text-text-2">Reading the registry…</p>}
        {registry && (
          <div className="grid grid-cols-[minmax(0,5fr)_minmax(0,6fr)] gap-3">
            <fieldset className="flex min-w-0 flex-col gap-1" disabled={busy}>
              <legend className="mb-1 text-xs text-text-2">This client's profile</legend>
              <label className={cx("flex cursor-pointer items-start gap-2 rounded-sm border px-2 py-1.5", client?.chosen ? "border-line" : "border-gold/60")}>
                <input type="radio" name="episode-profile" className="mt-1 accent-gold" checked={!client?.chosen} onChange={() => void give(null)} />
                <span className="min-w-0">
                  <span className="block text-text-0">None</span>
                  <span className="block text-2xs text-text-2">Its tables are not checked against a profile</span>
                </span>
              </label>
              {all.map((p) => (
                <label key={p.id} className={cx("flex cursor-pointer items-start gap-2 rounded-sm border px-2 py-1.5", client?.chosen === p.id ? "border-gold/60" : "border-line")} onMouseEnter={() => setShown(p.id)} onFocus={() => setShown(p.id)}>
                  <input type="radio" name="episode-profile" className="mt-1 accent-gold" checked={client?.chosen === p.id} onChange={() => (setShown(p.id), void give(p.id))} />
                  <span className="min-w-0">
                    <span className="block truncate text-text-0">{p.name}</span>
                    <span className="block text-2xs text-text-2">{profileLine(p, all)}</span>
                  </span>
                </label>
              ))}
              <div className="mt-2 flex flex-wrap gap-2">
                <Button tone="ghost" onClick={() => void pick()}>Add a profile file…</Button>
              </div>
              <p className="text-2xs break-all text-text-3" data-selectable>Your profiles are kept in {registry.folder}. A profile file names a table's form by the short name shown beside it on the right.</p>
            </fieldset>
            <section aria-label="The profile's tables" className="min-w-0 rounded-sm border border-line p-3 text-xs">
              {detail ? (
                <>
                  <div className="flex items-baseline justify-between gap-2">
                    <h4 className="truncate text-sm font-semibold text-text-0">{detail.name}</h4>
                    <span className="shrink-0 font-mono text-2xs text-text-3">{detail.id}</span>
                  </div>
                  <p className="mt-1 leading-snug text-text-2">{detail.evidence}</p>
                  {detail.notes && <p className="mt-1 leading-snug wrap-anywhere" data-selectable>{detail.notes}</p>}
                  <dl className="mt-2 flex max-h-[min(300px,34vh)] flex-col gap-1.5 overflow-auto" tabIndex={0} data-selectable>
                    {detail.tables.map((t) => (
                      <div key={t.table}>
                        <dt className="font-mono text-2xs text-text-0">
                          {t.table}
                          {t.pinned && <span className="ml-2 font-sans text-gold">named by the profile</span>}
                        </dt>
                        {t.forms.map((f, i) => (
                          <dd key={f.id} className="leading-snug">
                            {i > 0 && "or "}
                            {f.label} <span className="font-mono text-2xs text-text-3" title="The name a profile file gives this form">{f.id}</span>
                            {f.note && <span className="text-text-3"> ({f.note})</span>}
                          </dd>
                        ))}
                      </div>
                    ))}
                  </dl>
                  {!detail.builtin && (
                    <div className="mt-3 flex flex-wrap gap-2 border-t border-line pt-2">
                      <Button tone="ghost" disabled={busy} onClick={() => void writeOut(detail, false)}>Save as JSON…</Button>
                      <Button tone="ghost" disabled={busy} onClick={() => void writeOut(detail, true)}>Save as TOML…</Button>
                      <Button tone="danger" disabled={busy} onClick={() => takeOut(detail)}>Take out…</Button>
                    </div>
                  )}
                </>
              ) : (
                <p className="text-text-2">Point at a profile to see its tables.</p>
              )}
            </section>
          </div>
        )}
        {registry && registry.diagnostics.length > 0 && (
          <Banner tone="warn" title="Profile files that are left out">
            <ul className="list-disc pl-4" data-selectable>
              {registry.diagnostics.map((d) => <li key={`${d.profile}:${d.text}`}><span className="font-mono">{d.profile}</span>: {d.text}</li>)}
            </ul>
          </Banner>
        )}
      </div>
    </Modal>
  );
}
