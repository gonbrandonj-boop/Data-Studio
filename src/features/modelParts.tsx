// What every screen that draws a model shares: its textures, its meshes for the viewport, and the character a look is worn by.

import { useEffect, useState } from "react";
import { api, errorMessage, type ItemLook, type LookBody, type MeshBuffers, type ModelInfo } from "../lib/api";
import { useApp } from "../stores/app";
import type { ViewMesh, ViewTexture } from "../components/ModelViewport";

type Textures = Record<number, ViewTexture | null>;

/** The textures of the model's resolved references, once each; one that fails is a toast and draws untextured. `of`: the model they
 *  belong to, the one before `info` until its own are here. */
export function useTextures(info: ModelInfo | null): { of: ModelInfo | null; textures: Textures } {
  const toast = useApp((s) => s.toast);
  const [loaded, setLoaded] = useState<{ of: ModelInfo | null; textures: Textures }>({ of: null, textures: {} });
  useEffect(() => {
    if (!info) return;
    let cancelled = false;
    const slots = [...new Set(info.meshes.map((m) => m.texture).filter((t): t is number => t !== null && info.textures[t]?.resolved != null))];
    void (async () => {
      const out: Textures = {};
      // Asked all at once: a body's ten textures one after another kept its model bare for longer.
      await Promise.all(slots.map(async (slot) => {
        try {
          out[slot] = await api.modelTexture(info.modelId, slot);
        } catch (e) {
          if (cancelled) return; // another body replaced this document
          out[slot] = null;
          toast("warn", `Texture ${info.textures[slot]?.name}: ${errorMessage(e)}`);
        }
      }));
      if (!cancelled) setLoaded({ of: info, textures: out });
    })();
    return () => {
      cancelled = true;
    };
  }, [info, toast]);
  return loaded;
}

export function viewMeshes(info: ModelInfo, buffers: MeshBuffers[], textures: Textures): ViewMesh[] {
  return buffers.map((b, i) => {
    const t = info.meshes[i]?.texture;
    return { name: info.meshes[i]?.name ?? `mesh ${i}`, positions: b.positions, normals: b.normals, uvs: b.uvs, indices: b.indices, texture: t !== null && t !== undefined ? (textures[t] ?? null) : null, alphaMode: info.meshes[i]?.alpha ?? undefined, unlit: info.meshes[i]?.unlit };
  });
}

/** Whether a look is drawn on a character (a mount on its rider's race). */
export const isWorn = (look: ItemLook): boolean => ["armour", "costume", "transform", "cloak", "mount"].includes(look.kind);

/** Race, its name, and its classes as [job, name] (looks.rs `CLASS_RACES`). */
const RACES: [number, string, [number, string][]][] = [
  [0, "Human", [[0, "Fighter"], [1, "Defender"], [5, "Priest"]]],
  [1, "Elf", [[2, "Ranger"], [3, "Archer"], [4, "Mage"]]],
  [3, "Deatheater", [[0, "Warrior"], [1, "Guardian"], [3, "Hunter"]]],
  [2, "Vail", [[2, "Assassin"], [4, "Pagan"], [5, "Oracle"]]],
];

/** A character in words: its race and class, and its sex ("Human Fighter, woman"). `short`: without the race, which
 *  the class names by itself ("Fighter, woman"). */
export function bodyName(b: LookBody, short = false): string {
  const race = RACES.find(([r]) => r === b.race);
  const job = race?.[2].find(([j]) => j === b.job)?.[1];
  const who = job && short ? job : `${race?.[1] ?? "Character"}${job ? ` ${job}` : ""}`;
  return `${who}, ${b.sex === 1 ? "woman" : "man"}`;
}

/** The character a look is drawn on. A mount depends on its rider's race alone. `bodies`: the only ones offered (an old
 *  client's item: those that may wear it); none or empty, every one. `says`: the bar's own words in place of "Worn by"
 *  (a weapon is held). */
export function BodyBar({ body, raceOnly, onChange, bodies, says }: { body: LookBody; raceOnly: boolean; onChange: (b: LookBody) => void; bodies?: LookBody[]; says?: string }) {
  const select = "h-7 min-w-0 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none";
  const offers = (race: number, job?: number, sex?: number) =>
    !bodies?.length || bodies.some((b) => b.race === race && (job === undefined || b.job === job) && (sex === undefined || b.sex === sex));
  const pick = (value: string) => {
    const [race, job] = value.split(":").map(Number);
    // A class offered for one sex only keeps that one.
    const sex = offers(race!, job!, body.sex) ? body.sex : (bodies?.find((b) => b.race === race && b.job === job)?.sex ?? body.sex);
    onChange({ ...body, race: race!, job: job!, sex });
  };
  // A rider of the race picked: the first offered, when only some are.
  const rider = (race: number) => bodies?.find((b) => b.race === race) ?? { ...body, race };
  return (
    <div className="flex items-center gap-2 border-b border-line bg-bg-1 px-4 py-1.5 text-xs text-text-2">
      <span className="whitespace-nowrap">{says ?? (raceOnly ? "Ridden by" : "Worn by")}</span>
      {raceOnly ? (
        <select aria-label="Race" className={select} value={body.race} onChange={(e) => onChange(rider(Number(e.target.value)))}>
          {RACES.filter(([race]) => offers(race)).map(([race, name]) => (
            <option key={race} value={race}>
              {name}
            </option>
          ))}
        </select>
      ) : (
        <>
          <select aria-label="Class" className={select} value={`${body.race}:${body.job}`} onChange={(e) => pick(e.target.value)}>
            {RACES.filter(([race]) => offers(race)).map(([race, name, classes]) => (
              <optgroup key={race} label={name}>
                {classes.filter(([job]) => offers(race, job)).map(([job, label]) => (
                  <option key={job} value={`${race}:${job}`}>
                    {name} {label}
                  </option>
                ))}
              </optgroup>
            ))}
          </select>
          <select aria-label="Sex" className={select} value={body.sex} onChange={(e) => onChange({ ...body, sex: Number(e.target.value) })}>
            {offers(body.race, body.job, 0) && <option value={0}>Man</option>}
            {offers(body.race, body.job, 1) && <option value={1}>Woman</option>}
          </select>
        </>
      )}
    </div>
  );
}
