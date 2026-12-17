// A picture (DDS, TGA, BMP, JPG, PNG) or a WAV sound replaced in its own form and saved into the client's change list,
// a picture saved as another kind, and one copied to the clipboard. The texture and sound editors each make one call here.

import { createElement as h, Fragment, useState, type ChangeEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Copy, FileAudio, ImageUp, Play, Save, SaveAll, Trash2 } from "lucide-react";
import { api, errorMessage, type SoundInfo, type TextureInfo } from "../../lib/api";
import { keepChanges, useChanges, type ClientChanges } from "../../lib/legacy/editApi";
import { useSaver, type Say } from "../../lib/savers";
import { useApp } from "../../stores/app";
import { Button, TextInput } from "../../components/ui/primitives";
import { builtText, hotspotBoxes, hotspotOf, isCursor, listenChoices, PICTURE_KINDS, readOnly, replacesOwn, splitName } from "./ownRules";

interface Replaced {
  kind: string;
  chosen: string | null;
  notes: string[];
}

export interface Saved {
  client: ClientChanges;
}

/** The index a client's view shows (its change list's, else its tree's); null once it is closed. */
export function seenOf(archiveId: number): string | null {
  const client = useApp.getState().archives[archiveId]?.client;
  return client ? (useChanges.getState()[archiveId]?.indexSha256 ?? client.indexSha256) : null;
}

const say = (e: unknown) => useApp.getState().toast("error", errorMessage(e));

/** Saves with `save` (given the client's index as seen) and shows the change list; `refresh` gives the editor's info
 *  first, so a tab reopened shows nothing pending. */
export async function saveOwn(archiveId: number, save: (seen: string | null) => Promise<Saved>, refresh: () => Promise<void>, all?: Say): Promise<boolean> {
  const saved = await save(seenOf(archiveId));
  await refresh();
  keepChanges(saved.client);
  (all ?? useApp.getState().toast)("ok", "Kept in the client's change list: saving the list puts it into data.saf.");
  return true;
}

/** The picture's largest level on the clipboard, as a PNG. */
async function copyPicture(info: TextureInfo): Promise<void> {
  const { width, height } = info.current;
  const rgba = await api.textureLevel(info.textureId, false, 0);
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  canvas.getContext("2d")?.putImageData(new ImageData(new Uint8ClampedArray(rgba), width, height), 0, 0);
  const png = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/png"));
  if (!png) throw new Error("the picture could not be made a PNG");
  await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
}

type AfterPicture = (next: TextureInfo, compareTo?: "current" | "side") => void;

/** Replace keeping the format, Discard, Save, Save as and Copy picture, for the texture editor's header. */
export function OwnPicture({ tabKey, info, after, busy, setBusy }: { tabKey: string; info: TextureInfo; after: AfterPicture; busy: boolean; setBusy: (busy: boolean) => void }) {
  const [hot, setHot] = useState<[string, string]>(["", ""]);
  const own = !readOnly(info);
  const { textureId, archiveId } = info;
  const run = (what: () => Promise<void>) => async () => {
    setBusy(true);
    try {
      await what();
    } catch (e) {
      say(e);
    } finally {
      setBusy(false);
    }
  };
  const replace = run(async () => {
    const hotspot = hotspotOf(hot[0], hot[1]);
    const file = await api.pickFile("Replace, keeping this picture's kind", ["png", "dds", "tga", "bmp", "jpg", "jpeg"], "Images");
    if (!file) return;
    const built = await invoke<Replaced>("legacy_texture_replace", { textureId, file, hotspot });
    after(await api.textureInfo(textureId), "side");
    useApp.getState().toast("info", `${builtText(built)} Compare it, then save it.`, built.notes.length ? "message" : undefined);
  });
  const discard = run(async () => after(await api.textureClearReplacement(textureId), "current"));
  const keep = async (all?: Say) => {
    setBusy(true);
    try {
      return await saveOwn(archiveId, (seen) => invoke<Saved>("legacy_texture_save", { textureId, seen }), async () => after(await api.textureInfo(textureId), "current"), all);
    } finally {
      setBusy(false);
    }
  };
  const save = run(async () => void (await keep()));
  useSaver(own && info.replacement && !busy ? tabKey : null, keep);
  const saveAs = run(async () => {
    const [name, ext] = splitName(info.title);
    const file = await api.saveFile("Save the picture as", `${name}.${PICTURE_KINDS.includes(ext) ? ext : "png"}`, PICTURE_KINDS, "Pictures");
    if (!file) return;
    const notes = await invoke<string[]>("legacy_texture_save_as", { textureId, target: file });
    useApp.getState().toast("ok", [`Saved as ${file}.`, ...notes].join(" "));
  });
  const copy = run(async () => {
    await copyPicture(info);
    useApp.getState().toast("ok", "The picture is on the clipboard as a PNG.");
  });
  // A cursor's hotspot for the next Replace; empty keeps the cursor's (its kind names it). While a
  // replacement waits, the boxes show its hotspot, locked, and say why.
  const boxes = hotspotBoxes(info, hot);
  const hotspot = (i: 0 | 1, axis: string) =>
    h(TextInput, { key: axis, "aria-label": `Hotspot ${axis}`, placeholder: axis, inputMode: "numeric", value: boxes.values[i], disabled: busy || boxes.locked !== null, className: "w-12 font-mono", onChange: (e: ChangeEvent<HTMLInputElement>) => setHot(i ? [hot[0], e.target.value] : [e.target.value, hot[1]]) });
  const ownButtons = own && [
    isCursor(info) && h("span", { key: "h", className: "flex items-center gap-1 text-xs text-text-2", title: boxes.locked ?? "The hotspot the next Replace writes; empty keeps the cursor's" }, boxes.locked ? "Hotspot of the replacement" : "Hotspot", hotspot(0, "x"), hotspot(1, "y")),
    h(Button, { key: "r", tone: "ghost", icon: ImageUp, disabled: busy, onClick: replace, title: "Build a replacement from a PNG, DDS, TGA, BMP or JPG file, written as this file is, or in the format chosen" }, "Replace…"),
    info.replacement && h(Button, { key: "d", tone: "ghost", icon: Trash2, disabled: busy, onClick: discard }, "Discard"),
    info.replacement && h(Button, { key: "s", tone: "primary", icon: Save, disabled: busy, onClick: save, title: "Save the replacement in this file's own form, or in the format chosen" }, "Save"),
  ];
  return h(
    Fragment,
    null,
    h("div", { className: "mx-1 h-4 w-px bg-line-strong" }),
    ownButtons,
    h(Button, { tone: "ghost", icon: SaveAll, disabled: busy, onClick: saveAs, title: "Save this picture as a .dds, .tga, .bmp, .png or .jpg file" }, "Save as…"),
    h(Button, { tone: "ghost", icon: Copy, disabled: busy, onClick: copy, title: "Copy the picture to the clipboard" }, "Copy picture"),
  );
}

let playing: HTMLAudioElement | null = null;

/** The sound (or its replacement) heard as 16-bit PCM: an IMA ADPCM sound too. */
async function listen(soundId: number, replacement: boolean): Promise<void> {
  playing?.pause();
  const bytes = await invoke<ArrayBuffer>("legacy_sound_listen", { soundId, replacement });
  const url = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
  const audio = new Audio(url);
  audio.onended = () => URL.revokeObjectURL(url);
  playing = audio;
  await audio.play();
}

/** Replace keeping the encoding and channels, Listen, Discard and Save, for the sound editor's header. */
export function OwnSound({ tabKey, info, after }: { tabKey: string; info: SoundInfo; after: (next: SoundInfo) => void }) {
  const [busy, setBusy] = useState(false);
  const own = !readOnly(info);
  const hears = listenChoices(info);
  const { soundId, archiveId } = info;
  const keep = (all?: Say) =>
    saveOwn(archiveId, (seen) => invoke<Saved>("legacy_sound_save", { soundId, seen }), async () => after(await api.soundInfo(soundId)), all);
  useSaver(own && info.replacement && !busy ? tabKey : null, keep);
  if (!own && hears.length === 0) return null;
  const run = (what: () => Promise<void>) => async () => {
    setBusy(true);
    try {
      await what();
    } catch (e) {
      say(e);
    } finally {
      setBusy(false);
    }
  };
  const replace = run(async () => {
    const file = await api.pickFile("Replace, keeping this sound's encoding and channels", ["wav"], "WAV");
    if (!file) return;
    const built = await invoke<Replaced>("legacy_sound_replace", { soundId, file });
    after(await api.soundInfo(soundId));
    useApp.getState().toast("info", `${builtText(built)} Listen to it, then save it.`, built.notes.length ? "message" : undefined);
  });
  const discard = run(async () => after(await api.soundClearReplacement(soundId)));
  const save = run(async () => void (await keep()));
  return h(
    Fragment,
    null,
    h("div", { className: "mx-1 h-4 w-px bg-line-strong" }),
    replacesOwn(info) && h(Button, { tone: "ghost", icon: FileAudio, disabled: busy, onClick: replace, title: "Build a replacement from a WAV file, written as this sound is (its encoding, channels and other chunks)" }, "Replace…"),
    ...hears.map((c) => h(Button, { key: c.label, tone: "ghost", icon: Play, disabled: busy, onClick: run(() => listen(soundId, c.replacement)), title: "Hear it as 16-bit PCM (an IMA ADPCM sound decoded)" }, c.label)),
    own && info.replacement && h(Button, { tone: "ghost", icon: Trash2, disabled: busy, onClick: discard }, "Discard"),
    own && info.replacement && h(Button, { tone: "primary", icon: Save, disabled: busy, onClick: save, title: "Save the replacement in this sound's own form" }, "Save"),
  );
}
