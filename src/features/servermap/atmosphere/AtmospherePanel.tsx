// The map tab's Atmosphere and sound: the client's world\<n>.wld fog and sky names, its music zones and ambient sounds
// (which file, the radius, the boxes), each change an edit of the tab's client draft as the 3D view's moves are
// (useMove3D), saved with the server map. The Studio view draws the fog while "Draw the map's fog" is on; Game draws
// it with "As players see it". The map's .env (Episode 8: time of day, light, weather) opens in its own tab, whose Edit
// view edits it. What no reader names is shown, not edited, and listed. Loaded when it opens (MapPage).

import { useEffect, useMemo, useState, type RefObject } from "react";
import { Eye, X } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { editInTurn, markOf, NO_DRAFT, mapEditApi, type MapDraft, type MapOp } from "../../../lib/legacy/mapEditApi";
import { mapsApi } from "../../../lib/legacy/mapsApi";
import { clientKey } from "../../../lib/drafts";
import { useApp } from "../../../stores/app";
import { Button, IconButton, Switch, TextInput } from "../../../components/ui/primitives";
import type { MapSel, WorldDoc } from "../../world/mapModel";
import { showWorldTab } from "../../legacy/openMap";
import type { StageHandle } from "../MapStage";
import { atmosphereOf, fogWhy, NO_MUSIC, setOp, skyOp, HEARD_TIMES } from "./atmosphere";

const SKY = ["Dome", "Lower cloud", "Upper cloud"];
const BOX = [["minX", "minimum", "x"], ["minZ", "minimum", "z"], ["minY", "minimum", "y"], ["maxX", "maximum", "x"], ["maxZ", "maximum", "z"], ["maxY", "maximum", "y"]] as const;
/** What the panel shows and does not edit, and why. */
const READ_ONLY = [
  "The map's three colours: no reader says what the game does with them (Episode 8 takes its colours from the .env).",
  "A sound zone's sounds: their count is stored before them, so another sound would move every byte after it.",
  "A .env step's third colour and its lighting values f0, f1, f2 and f5: the reader names them unused.",
  "A .env step's four sky names: each is stored after its length, so a new one would move every byte after it.",
];

/** A number typed in place: kept on Enter or leaving the field, when it is a number and not the one shown. */
function NumberCell({ label, value, disabled, onCommit }: { label: string; value: number; disabled: boolean; onCommit: (v: number) => void }) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  const keep = () => {
    const v = Number(text);
    if (text.trim() !== "" && Number.isFinite(v) && Math.fround(v) !== Math.fround(value)) onCommit(v);
    else setText(String(value));
  };
  return (
    <TextInput aria-label={label} title={label} value={text} disabled={disabled} inputMode="decimal" className="h-7 w-20 font-mono text-xs" onChange={(e) => setText(e.target.value)} onBlur={keep} onKeyDown={(e) => e.key === "Enter" && keep()} />
  );
}

function NameCell({ label, value, disabled, onCommit }: { label: string; value: string; disabled: boolean; onCommit: (v: string) => void }) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const keep = () => (text !== value ? onCommit(text) : undefined);
  return <TextInput aria-label={label} value={text} disabled={disabled} placeholder="(none)" className="h-7 min-w-0 flex-1 font-mono text-xs" onChange={(e) => setText(e.target.value)} onBlur={keep} onKeyDown={(e) => e.key === "Enter" && keep()} />;
}

const selectClass = "h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-2 px-1 text-xs text-text-0 focus:border-gold/70 focus:outline-none";

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-1.5 border-t border-line pt-2">
      <h3 className="text-2xs font-semibold text-text-2">{title}</h3>
      {children}
    </section>
  );
}

export interface AtmosphereProps {
  tableId: number;
  archiveId: number;
  number: number;
  /** The client's world\<n>.wld: its entry, the SHA-256 it was read with, and the file as read. */
  entry: number;
  read: string;
  file: WorldDoc;
  draft: MapDraft | null;
  handle: RefObject<StageHandle | null>;
  select: (s: MapSel) => void;
  onClose: () => void;
}

export default function AtmospherePanel({ tableId, archiveId, number, entry, read, file, draft, handle, select, onClose }: AtmosphereProps) {
  const toast = useApp((s) => s.toast);
  const key = clientKey(tableId);
  const d = draft ?? NO_DRAFT;
  const doc = useMemo(() => atmosphereOf(file, d.base && d.base !== read ? [] : d.ops), [file, d, read]);
  const stale = !!d.base && d.base !== read;
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [drawFog, setDrawFog] = useState(true);
  const [env, setEnv] = useState<number | null | undefined>(undefined);

  useEffect(() => {
    let live = true;
    mapsApi.files(archiveId, [`World\\${number}.env`]).then(([e]) => live && setEnv(e ?? null), () => live && setEnv(null));
    return () => void (live = false);
  }, [archiveId, number]);

  // The map's own fog in the Studio view while the switch is on and the fog is one the game draws.
  const fog = drawFog && fogWhy(doc.fogStart, doc.fogEnd) === null ? ([doc.fogStart, doc.fogEnd] as [number, number]) : null;
  useEffect(() => {
    const s = handle.current;
    if (!s) return;
    s.mapFog = fog;
    s.draw();
    return () => ((s.mapFog = null), s.draw());
  }, [handle, fog?.[0], fog?.[1]]); // eslint-disable-line react-hooks/exhaustive-deps

  const store = useMemo(
    () => ({
      get: () => (useApp.getState().drafts[key] as MapDraft | undefined) ?? NO_DRAFT,
      set: (next: MapDraft) => useApp.getState().setDraft(key, next, markOf(next)),
    }),
    [key],
  );
  const commit = (op: MapOp) => {
    setBusy(true);
    const call = (next: MapDraft) => mapEditApi.edit(archiveId, entry, next.name ?? null, next.base ?? read, next.ops, null);
    const add = (now: MapDraft): MapDraft => ({ ...now, base: now.base ?? read, ops: [...now.ops, op] });
    void editInTurn(key, store, add, call)
      .catch((e: unknown) => void toast("error", `The change was not kept: ${errorMessage(e)}`, "message"))
      .finally(() => setBusy(false));
  };
  const off = busy || stale;
  const why = fogWhy(doc.fogStart, doc.fogEnd);

  const boxFields = (list: string, row: number, z: { minimum: WorldDoc["musicZones"][number]["minimum"]; maximum: WorldDoc["musicZones"][number]["maximum"] }) => (
    <div className="grid grid-cols-3 gap-1 pl-2">
      {BOX.map(([col, corner, axis]) => (
        <NumberCell key={col} label={`${col} of row ${row + 1}`} value={z[corner][axis]} disabled={off} onCommit={(v) => commit(setOp(list, row, col, v))} />
      ))}
    </div>
  );
  const look = (layer: string, row: number) => (
    <IconButton icon={Eye} label="Look at it" onClick={() => select({ layer, row })} />
  );

  return (
    <div role="dialog" aria-label="Atmosphere and sound" className="flex max-h-[70vh] w-96 flex-col gap-2 overflow-y-auto rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1">
      <header className="flex items-center justify-between">
        <h2 className="text-xs font-semibold text-text-0">Atmosphere and sound · world\{number}.wld</h2>
        <IconButton icon={X} label="Close" onClick={onClose} />
      </header>
      {stale && <p role="note" className="text-warn">The tab's edits began on another reading of this file: nothing is edited here until they are saved or taken back.</p>}

      <Section title="Fog">
        <div className="flex items-center gap-2">
          <span>From</span>
          <NumberCell label="Fog start" value={doc.fogStart} disabled={off} onCommit={(v) => commit(setOp("fog", 0, "start", v))} />
          <span>to</span>
          <NumberCell label="Fog end" value={doc.fogEnd} disabled={off} onCommit={(v) => commit(setOp("fog", 0, "end", v))} />
          <span>units</span>
        </div>
        {why && <p role="note" className="text-warn">The game draws its own fog here: {why}.</p>}
        <Switch on={drawFog} onChange={setDrawFog} title="The Studio view draws the map's fog over a field; Game draws it with As players see it">
          Draw the map's fog
        </Switch>
      </Section>

      <Section title="Sky">
        {doc.skyClouds.length === 0 && <p className="text-text-2">This dungeon names no sky.</p>}
        {doc.skyClouds.map((n, i) => (
          <label key={i} className="flex items-center gap-2">
            <span className="w-20 shrink-0">{SKY[i] ?? `Name ${i + 1}`}</span>
            <NameCell label={SKY[i] ?? `Sky ${i + 1}`} value={n} disabled={off} onCommit={(v) => commit(skyOp(i, v))} />
          </label>
        ))}
        <p className="text-2xs text-text-2">Each is found by its base name in a folder named Sky; an empty dome means no sky.</p>
      </Section>

      <Section title="Colours (shown, not edited)">
        {doc.colors.map((c, i) => (
          <p key={i} className="font-mono" data-selectable>{`Colour ${i + 1}: ${c.x}, ${c.y}, ${c.z}`}</p>
        ))}
      </Section>

      <Section title="Time of day, weather and seasons">
        {env === undefined ? (
          <p className="text-text-2">Looking for world\{number}.env…</p>
        ) : env === null ? (
          <p>This client has no world\{number}.env: the map has no time-of-day steps and no weather.</p>
        ) : (
          <div className="flex items-center gap-2">
            <Button onClick={() => showWorldTab(archiveId, env, `world\\${number}.env`)}>Open world\{number}.env</Button>
            <span className="text-2xs text-text-2">Its Edit view sets each step's hours, light and fog colours, light divisors, weather and blend time.</span>
          </div>
        )}
        <p className="text-2xs text-text-2">No old client's files hold seasons: there are none to edit.</p>
      </Section>

      <Section title={`Music zones (${doc.musicZones.length})`}>
        {doc.musicZones.map((z, i) => (
          <div key={i} className="flex flex-col gap-1">
            <div className="flex items-center gap-1">
              <button type="button" className="w-12 shrink-0 text-left hover:text-text-0" onClick={() => setOpen(open === `music:${i}` ? null : `music:${i}`)} aria-expanded={open === `music:${i}`}>Zone {i + 1}</button>
              <select aria-label={`Music of zone ${i + 1}`} className={selectClass} disabled={off} value={z.asset === NO_MUSIC ? "none" : String(z.asset)} onChange={(e) => commit(setOp("music", i, "file", e.target.value === "none" ? NO_MUSIC : Number(e.target.value)))}>
                <option value="none">No music</option>
                {doc.musicAssets.map((n, k) => <option key={k} value={k}>{n || `(empty ${k})`}</option>)}
                {z.asset !== NO_MUSIC && z.asset >= doc.musicAssets.length && <option value={z.asset}>{`music ${z.asset} (not in the list)`}</option>}
              </select>
              {look("music", i)}
            </div>
            {open === `music:${i}` && boxFields("music", i, z)}
          </div>
        ))}
      </Section>

      <Section title={`Ambient sounds (${doc.sounds.length}), heard within radius x ${HEARD_TIMES}`}>
        {doc.sounds.map((s, i) => (
          <div key={i} className="flex items-center gap-1">
            <span className="w-12 shrink-0">Sound {i + 1}</span>
            <select aria-label={`File of sound ${i + 1}`} className={selectClass} disabled={off} value={String(s.asset)} onChange={(e) => commit(setOp("sounds", i, "file", Number(e.target.value)))}>
              {doc.soundAssets.map((n, k) => <option key={k} value={k}>{n || `(empty ${k})`}</option>)}
              {s.asset >= doc.soundAssets.length && <option value={s.asset}>{`sound ${s.asset} (not in the list)`}</option>}
            </select>
            <NumberCell label={`Radius of sound ${i + 1}`} value={s.radius} disabled={off} onCommit={(v) => commit(setOp("sounds", i, "radius", v))} />
            {look("sounds", i)}
          </div>
        ))}
      </Section>

      <Section title={`Sound zones (${doc.soundZones.length})`}>
        {doc.soundZones.map((z, i) => (
          <div key={i} className="flex flex-col gap-1">
            <div className="flex items-center gap-1">
              <button type="button" className="w-12 shrink-0 text-left hover:text-text-0" onClick={() => setOpen(open === `zone:${i}` ? null : `zone:${i}`)} aria-expanded={open === `zone:${i}`}>Zone {i + 1}</button>
              <span className="min-w-0 flex-1 truncate font-mono" title={z.sounds.map((k) => doc.soundAssets[k] ?? `sound ${k}`).join(", ")}>
                {z.sounds.map((k) => doc.soundAssets[k] ?? `sound ${k}`).join(", ") || "(no sound)"}
              </span>
              {look("soundZones", i)}
            </div>
            {open === `zone:${i}` && boxFields("soundZones", i, z)}
          </div>
        ))}
      </Section>

      <Section title="Shown, not edited">
        <ul className="list-disc pl-4 text-2xs text-text-2">
          {READ_ONLY.map((w) => <li key={w}>{w}</li>)}
        </ul>
      </Section>
    </div>
  );
}
