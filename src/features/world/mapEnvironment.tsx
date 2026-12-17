// The map inspector's non-spatial views: a map's environment (sky, colours, fog, terrain layers, asset lists), an
// ENVT timeline on a 24-hour axis, a WATR water layout and a MANI motion. Values come from the decoded document; edits
// go through the properties panel (the table session).

import { useMemo, useState, type ReactNode } from "react";
import { Info } from "lucide-react";
import type { MapTerrainInfo } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { cx } from "../../components/ui/primitives";
import { activeRecord, clock, fmt, fmtV3, type EnvDoc, type ManiDoc, type MapSel, type WaterDoc, type WorldDoc } from "./mapModel";

function Card({ title, note, children, className }: { title: string; note?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={cx("rounded-md border border-line bg-bg-1", className)}>
      <header className="flex h-8 items-center border-b border-line px-3 text-xs font-semibold text-text-0">{title}</header>
      <div className="p-3">{children}</div>
      {note && (
        <footer className="flex gap-1.5 border-t border-line px-3 py-2 text-2xs leading-relaxed text-text-2">
          <Info size={11} className="mt-0.5 shrink-0 text-text-3" />
          <div className="min-w-0">{note}</div>
        </footer>
      )}
    </section>
  );
}

function Rows({ rows }: { rows: [string, ReactNode][] }) {
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-xs">
      {rows.map(([k, v]) => (
        <div key={k} className="contents">
          <dt className="text-text-2">{k}</dt>
          <dd className="min-w-0 truncate text-right font-mono text-text-0 tabular" data-selectable>
            {v}
          </dd>
        </div>
      ))}
    </dl>
  );
}

/** `TruncatedByte`: truncate, 0 outside int32 or not finite, keep the low byte. */
function truncatedByte(v: number): number {
  const t = Math.trunc(v);
  if (!Number.isFinite(t) || t < -2147483648 || t > 2147483647) return 0;
  return (t | 0) & 0xff;
}

function Swatch({ rgb, alpha = 1, label }: { rgb: [number, number, number]; alpha?: number; label: string }) {
  return (
    <span
      role="img"
      aria-label={label}
      title={label}
      className="inline-block h-4 w-7 shrink-0 rounded-xs border border-line-strong"
      style={{
        background: `linear-gradient(rgba(${rgb[0]},${rgb[1]},${rgb[2]},${alpha}), rgba(${rgb[0]},${rgb[1]},${rgb[2]},${alpha})), repeating-conic-gradient(#444 0 25%, #222 0 50%) 0 0 / 8px 8px`,
      }}
    />
  );
}

function NameList({ names, used, empty }: { names: string[]; used?: (i: number) => number; empty: string }) {
  if (names.length === 0) return <div className="text-xs text-text-3">{empty}</div>;
  return (
    <ul className="max-h-56 overflow-y-auto">
      {names.map((n, i) => (
        <li key={i} className="flex items-center gap-2 py-px text-xs">
          <span className="w-8 shrink-0 text-right font-mono text-2xs text-text-3 tabular">{i}</span>
          <span className={cx("min-w-0 flex-1 truncate font-mono", n.startsWith("#") ? "text-warn/90" : "text-text-0")} data-selectable title={n}>
            {n || '""'}
          </span>
          {used && <span className="shrink-0 font-mono text-2xs text-text-2 tabular">{used(i) ? `×${used(i)}` : "unused"}</span>}
        </li>
      ))}
    </ul>
  );
}

export function WorldEnvironment({
  doc,
  terrainInfo,
  selection,
  onSelect,
}: {
  doc: WorldDoc;
  terrainInfo: MapTerrainInfo | null;
  selection: MapSel | null;
  onSelect: (s: MapSel) => void;
}) {
  const musicUse = useMemo(() => {
    const m = new Map<number, number>();
    for (const z of doc.musicZones) m.set(z.asset, (m.get(z.asset) ?? 0) + 1);
    return m;
  }, [doc]);
  const soundUse = useMemo(() => {
    const m = new Map<number, number>();
    for (const s of doc.sounds) m.set(s.asset, (m.get(s.asset) ?? 0) + 1);
    for (const z of doc.soundZones) for (const i of z.sounds) m.set(i, (m.get(i) ?? 0) + 1);
    return m;
  }, [doc]);
  const maniUse = useMemo(() => {
    const m = new Map<number, number>();
    for (const r of doc.maniRows) m.set(r.animation, (m.get(r.animation) ?? 0) + 1);
    return m;
  }, [doc]);
  const roles = ["Dome", "Lower cloud", "Upper cloud"];
  const colorRoles = ["Color 0", "Color 1", "Color 2"];
  return (
    <div className="h-full min-h-0 overflow-y-auto p-4">
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <Card
          title="Map"
          note={
            doc.field ? (
              <>
                A field: {terrainInfo ? `${terrainInfo.side} × ${terrainInfo.side} height samples, 2 units apart, drawn as ${terrainInfo.patches} × ${terrainInfo.patches} patches of 1024 units` : "its height grid is incomplete"}. The
                water layout is read only in the world view.
              </>
            ) : (
              <>A dungeon: its geometry is the DG layout from World\Dungeon and the placed models.</>
            )
          }
        >
          <Rows
            rows={[
              ["Kind", doc.field ? "field" : "dungeon"],
              ...(doc.field
                ? ([
                    ["Extent", `${fmt(doc.extent)} units`],
                    ["Height range", terrainInfo ? `${fmt(terrainInfo.minY, 1)} to ${fmt(terrainInfo.maxY, 1)}` : "—"],
                    ["Water layout", doc.water || "(none)"],
                  ] as [string, string][])
                : ([["Layout", doc.layout || "(none)"]] as [string, string][])),
              ["Effect file", doc.effectFile || "(none)"],
              ["Placements", formatCount(doc.placements.reduce((n, l) => n + l.rows.length, 0))],
              ["Effects", formatCount(doc.effects.length)],
              ["NPCs", formatCount(doc.npcs.length)],
              ["Portals", formatCount(doc.portals.length)],
              ["Named boxes", formatCount(doc.namedBoxes.length)],
              ["Objects (ladders)", formatCount(doc.objects.length)],
              ["MANI rows", formatCount(doc.maniRows.length)],
            ]}
          />
        </Card>
        <Card
          title="Sky"
          note={
            <>
              Dome, lower cloud and upper cloud, each found by its base name in a folder named Sky. The sky, and the
              ENVT timeline, run only in the world view when name 0 is not empty. A dungeon with an empty name 0
              gets fixed names on maps 39, 40, 60 and 81.
            </>
          }
        >
          <Rows rows={doc.skyClouds.map((n, i): [string, string] => [roles[i] ?? `Name ${i}`, n || "(empty)"])} />
        </Card>
        <Card
          title="Colors"
          note={
            <>The official Episode 8 game does not use these colors. Its colors come from the map's .env file.</>
          }
        >
          <ul className="space-y-1.5">
            {doc.colors.map((c, i) => {
              const rgb: [number, number, number] = [truncatedByte(c.x), truncatedByte(c.y), truncatedByte(c.z)];
              return (
                <li key={i} className="flex items-center gap-2 text-xs">
                  <Swatch rgb={rgb} label={`${colorRoles[i] ?? `Color ${i}`}: ${rgb.join(", ")}`} />
                  <span className="min-w-0 flex-1 truncate text-text-1">{colorRoles[i] ?? `Color ${i}`}</span>
                  <span className="font-mono text-text-0 tabular" data-selectable>
                    {fmtV3(c, 3)}
                  </span>
                </li>
              );
            })}
          </ul>
        </Card>
        <Card
          title="Fog"
          note={
            <>The official Episode 8 game does not use these values. Its fog comes from the map's .env file; a dungeon has a fixed fog color.</>
          }
        >
          <Rows
            rows={[
              ["Fog start", fmt(doc.fogStart, 3)],
              ["Fog end", fmt(doc.fogEnd, 3)],
            ]}
          />
        </Card>
        {doc.field && (
          <Card
            title={`Terrain layers (${doc.layers.length})`}
            className="xl:col-span-2"
            note={
              <>
                  Only slots 0 to 7 with a texture draw, each with its own texture. Tile size is world units for one repeat. The step sound
                  (Footstep reference) chooses the sand, grass or earth steps in the official Episode 8 game, for the first 20 slots.
                </>
            }
          >
            <table className="w-full text-xs">
              <thead>
                <tr className="text-left text-2xs text-text-3">
                  <th className="w-12 py-1 font-medium">Slot</th>
                  <th className="py-1 font-medium">Texture</th>
                  <th className="w-24 py-1 text-right font-medium">Tile size</th>
                  <th className="py-1 pl-4 font-medium">Footstep reference</th>
                  <th className="w-24 py-1 font-medium">Draws</th>
                </tr>
              </thead>
              <tbody>
                {doc.layers.map((l, i) => {
                  const sel = selection?.layer === "terrainLayer" && selection.row === i;
                  const draws = i < 8 && l.texture !== "";
                  return (
                    <tr
                      key={i}
                      tabIndex={0}
                      aria-selected={sel}
                      onClick={() => onSelect({ layer: "terrainLayer", row: i })}
                      onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), onSelect({ layer: "terrainLayer", row: i }))}
                      className={cx("cursor-pointer border-t border-line/50 hover:bg-bg-2", sel && "bg-gold/10")}
                    >
                      <td className="py-1 font-mono text-text-2 tabular">{i}</td>
                      <td className="truncate py-1 font-mono text-text-0">
                        {l.texture || <span className="text-text-3">(empty)</span>}
                      </td>
                      <td className="py-1 text-right font-mono text-text-0 tabular">{fmt(l.tileSize, 4)}</td>
                      <td className="truncate py-1 pl-4 font-mono text-text-1">{l.associatedReference || <span className="text-text-3">(empty)</span>}</td>
                      <td className="py-1">{draws ? <span className="text-ok">yes</span> : <span className="text-text-3">no</span>}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </Card>
        )}
        <Card
          title={`Music (${doc.musicAssets.length})`}
          note="Music zones name these by index; 0xFFFFFFFF is no music. The count is the zones using each."
        >
          <NameList names={doc.musicAssets} used={(i) => musicUse.get(i) ?? 0} empty="No music names." />
        </Card>
        <Card
          title={`Sounds (${doc.soundAssets.length})`}
          note="Ambient sounds and sound zones name these by index; a sound zone's out-of-range index plays nothing. The count is the ambient sounds and zone entries using each."
        >
          <NameList names={doc.soundAssets} used={(i) => soundUse.get(i) ?? 0} empty="No sound names." />
        </Card>
        <Card title={`MANI motions (${doc.maniAssets.length})`} note="Entity\MAni motions, named by index from the MANI rows. The count is the rows using each.">
          <NameList names={doc.maniAssets} used={(i) => maniUse.get(i) ?? 0} empty="No motions." />
        </Card>
      </div>
    </div>
  );
}

// ---- ENVT ----------------------------------------------------------------------------------------------------------

function rgbAt(bytes: number[] | null, k: number): [number, number, number] | null {
  if (!bytes || bytes.length < k * 3 + 3) return null;
  return [bytes[k * 3]!, bytes[k * 3 + 1]!, bytes[k * 3 + 2]!];
}

/** Inclusive minute windows of a record on the day (two when the start is after the end). */
function windows(startMinute: number, endMinute: number): [number, number][] {
  if (!Number.isFinite(startMinute) || !Number.isFinite(endMinute)) return [];
  const s = Math.max(0, Math.min(1439, startMinute));
  const e = Math.max(0, Math.min(1439, endMinute));
  return startMinute <= endMinute ? [[s, e + 1]] : [[s, 1440], [0, e + 1]];
}

export function EnvTimeline({ doc, selection, onSelect }: { doc: EnvDoc; selection: MapSel | null; onSelect: (s: MapSel) => void }) {
  const [minute, setMinute] = useState(720);
  const [weather, setWeather] = useState(false);
  // Which record is active at every minute, for clear and for weather (the first match wins).
  const active = useMemo(() => {
    const runs = (w: boolean) => {
      const out: { from: number; to: number; record: number | null }[] = [];
      for (let m = 0; m < 1440; m++) {
        const r = activeRecord(doc.records, m, w);
        const last = out[out.length - 1];
        if (last && last.record === r) last.to = m + 1;
        else out.push({ from: m, to: m + 1, record: r });
      }
      return out;
    };
    return { clear: runs(false), weather: runs(true) };
  }, [doc]);
  const probe = activeRecord(doc.records, minute, weather);
  const fill = (i: number | null) => {
    const c = i === null ? null : rgbAt(doc.records[i]?.colors ?? null, 0);
    return c ? `rgb(${c[0]},${c[1]},${c[2]})` : "#3a3a42";
  };
  // The label sits on a colour from the data, so its ink is picked by that colour's brightness, not by the theme.
  const ink = (i: number | null) => {
    const c = i === null ? null : rgbAt(doc.records[i]?.colors ?? null, 0);
    return c && c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114 > 140 ? "#0e0e10" : "#f6f6f8";
  };
  const pct = (m: number) => `${(m / 1440) * 100}%`;
  const label = "w-24 shrink-0 truncate pr-2 text-right font-mono text-2xs whitespace-nowrap";
  return (
    <div className="h-full min-h-0 overflow-y-auto p-4">
      <Card
        title={`Day timeline (${doc.records.length} record${doc.records.length === 1 ? "" : "s"})`}
        note={
          <>
            A record holds an inclusive window of minutes; a start after its end wraps past midnight. At each minute the client takes the first
            record whose window holds it and whose weather flag matches the weather,
            so a later record under an earlier one never shows. With no matching record the current light and fog stay (on the first step: the
            stock fog color and full light). Bars show color 0 (light) with color 1
            (fog) along their foot.
          </>
        }
      >
        <div className="relative" aria-label="Environment records on a 24-hour timeline">
          {/* Hour ruler */}
          <div className="flex">
            <div className={label} />
            <div className="relative h-4 flex-1">
              {Array.from({ length: 9 }, (_, k) => (
                <span key={k} className="absolute -translate-x-1/2 font-mono text-2xs text-text-3 tabular" style={{ left: pct(k * 180) }}>
                  {String(k * 3).padStart(2, "0")}:00
                </span>
              ))}
            </div>
          </div>
          <div className="relative">
            {/* Hour lines and the probe minute, over every lane */}
            <div className="pointer-events-none absolute inset-y-0 right-0 left-24">
              {Array.from({ length: 25 }, (_, h) => (
                <span key={h} className={cx("absolute inset-y-0 w-px", h % 6 === 0 ? "bg-line-strong" : "bg-line/60")} style={{ left: pct(h * 60) }} />
              ))}
              <span className="absolute inset-y-0 z-[2] w-0.5 bg-gold-strong" style={{ left: pct(minute) }} />
            </div>
            {doc.records.map((r, i) => {
              const sel = selection?.layer === "records" && selection.row === i;
              const fog = rgbAt(r.colors, 1);
              return (
                <div key={i} className="flex h-[18px] items-center">
                  <div className={cx(label, sel ? "text-gold" : "text-text-2")}>
                    {i} · {r.weather ? "weather" : "clear"}
                  </div>
                  <div className="relative h-full flex-1">
                    {windows(r.startMinute, r.endMinute).map(([a, b], k) => (
                      <button
                        key={k}
                        type="button"
                        onClick={() => onSelect({ layer: "records", row: i })}
                        aria-label={`Record ${i}: ${clock(r.startMinute)} to ${clock(r.endMinute)}, ${r.weather ? "weather" : "clear"}`}
                        title={`Record ${i}: ${clock(r.startMinute)}–${clock(r.endMinute)}${r.weather ? ", weather" : ", clear"}`}
                        className={cx("absolute top-0.5 bottom-0.5 z-[1] overflow-hidden rounded-xs border", sel ? "border-text-0" : "border-bg-0")}
                        style={{ left: pct(a), width: pct(Math.max(b - a, 1)), background: fill(i) }}
                      >
                        {fog && <span className="absolute inset-x-0 bottom-0 h-1" style={{ background: `rgb(${fog[0]},${fog[1]},${fog[2]})` }} />}
                      </button>
                    ))}
                  </div>
                </div>
              );
            })}
            <div className="h-2" />
            {(["clear", "weather"] as const).map((w) => (
              <div key={w} className="flex h-[18px] items-center">
                <div className={cx(label, "text-text-1")}>active {w}</div>
                <div className="relative h-full flex-1">
                  {active[w].map((run, n) =>
                    run.record === null ? (
                      <span
                        key={n}
                        title={`${clock(run.from)}–${clock(run.to - 1)}: no record`}
                        className="absolute top-0.5 bottom-0.5"
                        style={{
                          left: pct(run.from),
                          width: pct(run.to - run.from),
                          background: "repeating-linear-gradient(45deg, var(--color-bg-1) 0 3px, var(--color-line-strong) 3px 5px)",
                        }}
                      />
                    ) : (
                      <button
                        key={n}
                        type="button"
                        onClick={() => onSelect({ layer: "records", row: run.record! })}
                        title={`${clock(run.from)}–${clock(run.to - 1)}: record ${run.record}`}
                        aria-label={`${w}, ${clock(run.from)} to ${clock(run.to - 1)}: record ${run.record}`}
                        className="absolute top-0.5 bottom-0.5 z-[1] overflow-hidden border-r border-bg-0 px-1 text-left font-mono text-2xs leading-[14px]"
                        style={{ left: pct(run.from), width: pct(run.to - run.from), background: fill(run.record), color: ink(run.record) }}
                      >
                        {run.to - run.from >= 45 ? run.record : ""}
                      </button>
                    ),
                  )}
                </div>
              </div>
            ))}
          </div>
        </div>
        <div className="mt-3 flex flex-wrap items-center gap-3 text-xs">
          <label className="flex items-center gap-2">
            <span className="text-text-2">Minute</span>
            <input
              type="range"
              min={0}
              max={1439}
              value={minute}
              onChange={(e) => setMinute(Number(e.target.value))}
              aria-label="Minute of the day"
              className="w-64"
            />
            <span className="w-12 font-mono text-text-0 tabular">{clock(minute)}</span>
          </label>
          <label className="flex items-center gap-1.5">
            <input type="checkbox" checked={weather} onChange={(e) => setWeather(e.target.checked)} />
            <span className="text-text-1">Weather</span>
          </label>
          <span className="text-text-1">
            Active:{" "}
            {probe === null ? (
              <span className="text-text-3">no record (the current light and fog stay)</span>
            ) : (
              <button type="button" className="font-mono text-gold hover:text-gold-strong" onClick={() => onSelect({ layer: "records", row: probe })}>
                record {probe}
              </button>
            )}
          </span>
        </div>
      </Card>
      <Card
        title="Records"
        className="mt-4"
        note={
          <>
            Colors: 0 light, 1 fog, 2 unused. Sky names: dome, lower cloud, upper cloud, fourth layer. Lighting: f3 divides the static-world light
            and f4 the character light; f0, f1, f2 and f5 are unused.
          </>
        }
      >
        <div className="overflow-x-auto">
          <table className="w-full text-xs">
            <thead>
              <tr className="text-left text-2xs whitespace-nowrap text-text-3">
                <th className="py-1 pr-2 font-medium">#</th>
                <th className="py-1 pr-3 font-medium">Window</th>
                <th className="py-1 pr-3 font-medium">Weather</th>
                <th className="py-1 pr-3 font-medium">Colors</th>
                <th className="py-1 pr-3 font-medium">Sky names</th>
                <th className="py-1 pr-3 font-medium">Lighting</th>
                <th className="py-1 text-right font-medium">Transition</th>
              </tr>
            </thead>
            <tbody>
              {doc.records.map((r, i) => {
                const sel = selection?.layer === "records" && selection.row === i;
                return (
                  <tr
                    key={i}
                    tabIndex={0}
                    aria-selected={sel}
                    onClick={() => onSelect({ layer: "records", row: i })}
                    onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), onSelect({ layer: "records", row: i }))}
                    className={cx("cursor-pointer border-t border-line/50 align-top hover:bg-bg-2", sel && "bg-gold/10")}
                  >
                    <td className="py-1 pr-2 font-mono text-text-2 tabular">{i}</td>
                    <td className="py-1 pr-3 font-mono whitespace-nowrap text-text-0 tabular">
                      {clock(r.startMinute)}–{clock(r.endMinute)}
                      {r.startMinute > r.endMinute && <span className="ml-1 text-2xs text-text-3">(wraps)</span>}
                    </td>
                    <td className="py-1 pr-3">{r.weather ? <span className="text-info">weather</span> : <span className="text-text-2">clear</span>}</td>
                    <td className="py-1 pr-3">
                      {r.colors ? (
                        <span className="flex gap-1">
                          {[0, 1, 2].map((k) => {
                            const c = rgbAt(r.colors, k);
                            return c ? <Swatch key={k} rgb={c} label={`${["light", "fog", "unused"][k]}: ${c.join(", ")}`} /> : null;
                          })}
                        </span>
                      ) : (
                        <span className="text-text-3">not readable as bytes</span>
                      )}
                    </td>
                    <td className="max-w-[260px] py-1 pr-3 font-mono text-2xs text-text-1">
                      {r.skyNames.map((n, k) => (
                        <div key={k} className="truncate" title={n}>
                          {n || <span className="text-text-3">(empty)</span>}
                        </div>
                      ))}
                    </td>
                    <td className="py-1 pr-3 font-mono text-2xs whitespace-nowrap text-text-1 tabular">{r.lighting.map((v) => fmt(v, 2)).join(" ")}</td>
                    <td className="py-1 text-right font-mono text-text-0 tabular">{fmt(r.transitionMilliseconds)} ms</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </Card>
    </div>
  );
}

// ---- WATR ----------------------------------------------------------------------------------------------------------

export function WaterPanel({ doc }: { doc: WaterDoc }) {
  const c = Number.isFinite(doc.color) ? doc.color >>> 0 : 0;
  const argb = [(c >>> 24) & 255, (c >>> 16) & 255, (c >>> 8) & 255, c & 255] as const;
  return (
    <div className="h-full min-h-0 overflow-y-auto p-4">
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <Card
          title="Water layout"
          note={
            <>
              On every field map the water quad spans x and z from -2048 to 3072 at y = 0, its uv running from 0 to 1024 / tile;
              its vertex color is the ARGB color. A frame advances every interval / 2 real
              milliseconds, at most once per rendered frame.
            </>
          }
        >
          <Rows
            rows={[
              ["Tile", fmt(doc.tile, 4)],
              ["UV range", doc.tile !== 0 && Number.isFinite(doc.tile) ? fmt(1024 / doc.tile, 4) : "not finite"],
              [
                "Color (ARGB)",
                <span key="c" className="inline-flex items-center gap-2">
                  <Swatch rgb={[argb[1], argb[2], argb[3]]} alpha={argb[0] / 255} label={`ARGB ${argb.join(", ")}`} />
                  0x{c.toString(16).toUpperCase().padStart(8, "0")}
                </span>,
              ],
              ["Alpha, red, green, blue", argb.join(", ")],
              ["Interval", `${fmt(doc.interval)} ms per frame`],
              ["Frame step", Number.isFinite(doc.interval) ? `${fmt(doc.interval / 2, 1)} real ms` : "—"],
              ["Frames", formatCount(doc.textures.length)],
            ]}
          />
        </Card>
        <Card title={`Frames (${doc.textures.length})`} note="Frame textures from Entity\Water, names already ending in dds; an empty name is a frame without texture.">
          <NameList names={doc.textures} empty="No frames." />
        </Card>
      </div>
    </div>
  );
}

// ---- MANI ----------------------------------------------------------------------------------------------------------

export function ManiPanel({ doc }: { doc: ManiDoc }) {
  const on = (v: number) => (v !== 0 ? <span className="text-ok">on ({fmt(v)})</span> : <span className="text-text-3">off</span>);
  return (
    <div className="h-full min-h-0 overflow-y-auto p-4">
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <Card title="Timing" note="A step runs when the elapsed time reaches interval milliseconds.">
          <Rows rows={[["Interval", `${fmt(doc.interval)} ms`]]} />
        </Card>
        <Card title="Swing" note="Rocks by swing step until |angle| reaches swing limit, then reverses and pauses swing pause milliseconds.">
          <Rows
            rows={[
              ["Swing", on(doc.swing)],
              ["Axis", fmtV3(doc.swingAxis, 4)],
              ["Limit", fmt(doc.swingLimit, 4)],
              ["Step", fmt(doc.swingStep, 4)],
              ["Pause", `${fmt(doc.swingPause)} ms`],
            ]}
          />
        </Card>
        <Card title="Orbit" note="Adds orbit step (radians) each step and resets to 0 once it reaches 360 (an original quirk); the offset is (0, 0, 1) rotated about the orbit axis, times the radius.">
          <Rows
            rows={[
              ["Orbit", on(doc.orbit)],
              ["Axis", fmtV3(doc.orbitAxis, 4)],
              ["Step", fmt(doc.orbitStep, 4)],
              ["Radius", fmt(doc.orbitRadius, 4)],
            ]}
          />
        </Card>
        <Card title="Spin" note="Adds spin step (radians) each step and resets to 0 once it reaches 360.">
          <Rows
            rows={[
              ["Spin", on(doc.spin)],
              ["Axis", fmtV3(doc.spinAxis, 4)],
              ["Step", fmt(doc.spinStep, 4)],
            ]}
          />
        </Card>
        <Card
          title="Move"
          note="Runs back and forth along direction × distance at speed, the speed multiplied by acceleration each step, pausing move pause milliseconds at each end; a zero-length path divides by zero."
        >
          <Rows
            rows={[
              ["Move", on(doc.move)],
              ["Pause", `${fmt(doc.movePause)} ms`],
              ["Direction", fmtV3(doc.moveDirection, 4)],
              ["Speed", fmt(doc.moveSpeed, 4)],
              ["Acceleration", fmt(doc.moveAcceleration, 4)],
              ["Distance", fmt(doc.moveDistance, 4)],
            ]}
          />
        </Card>
        <Card title="Unused" note="Offset +28 of the legacy record: read by no client code.">
          <Rows rows={[["unused_11c", fmt(doc.unused11c, 4)]]} />
        </Card>
      </div>
    </div>
  );
}
