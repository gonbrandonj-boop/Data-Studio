// The format a texture is written in, chosen in the texture editor's header. A choice only builds the replacement: the
// editor compares, discards and saves it as it does one built from a file (`commands/texture_format.rs`).

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage, type TextureInfo } from "../lib/api";
import { useApp } from "../stores/app";
import { formatBuilt, readOnly } from "./legacy/ownRules";

interface Formats {
  own: string;
  chosen: string;
  formats: { id: string; label: string }[];
}

const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none disabled:text-text-3";

/** `busy` is the editor's: a format change, a Replace and a save wait for one another. */
export function TextureFormat({ info, after, busy, setBusy }: { info: TextureInfo; after: (next: TextureInfo, compareTo?: "current" | "side") => void; busy: boolean; setBusy: (busy: boolean) => void }) {
  const [formats, setFormats] = useState<Formats | null>(null);
  const { textureId, revision } = info;
  const toast = useApp((s) => s.toast);

  const fixed = readOnly(info);
  useEffect(() => {
    if (fixed) return;
    let cancelled = false;
    invoke<Formats>("texture_formats", { textureId })
      .then((f) => !cancelled && setFormats(f))
      .catch((e) => !cancelled && toast("error", errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [textureId, revision, fixed, toast]);

  const choose = async (id: string) => {
    setBusy(true);
    try {
      const next = await invoke<TextureInfo>("texture_set_format", { textureId, format: id });
      after(next, next.replacement ? "side" : "current");
      const label = formats?.formats.find((f) => f.id === id)?.label ?? id;
      if (next.replacement) toast("info", formatBuilt(label, next.currentBytes, next.replacement.report.size));
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const choices = formats && !fixed ? formats.formats : [];
  return (
    <label className="flex flex-col">
      <span className="text-2xs text-text-3">Format</span>
      {formats && choices.length > 1 ? (
        <select
          className={SELECT}
          value={formats.chosen}
          disabled={busy}
          onChange={(e) => void choose(e.target.value)}
          title="The format this texture is written in. Only formats the game reads for this file are listed. Nothing is written until you save; Discard changes it back."
        >
          {choices.map((f) => (
            <option key={f.id} value={f.id}>
              {f.label}
              {f.id === formats.own ? " (now)" : ""}
            </option>
          ))}
        </select>
      ) : (
        <span className="font-mono text-xs whitespace-nowrap text-text-0">{info.current.format}</span>
      )}
    </label>
  );
}
