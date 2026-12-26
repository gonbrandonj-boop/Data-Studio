// How the record stage's lamps are arranged (Direction D v31's "Studio" list over the stage): three arrangements of the
// same three lamps and the room's light, and how bright the picture is. Numbers only: stage.ts sets the lamps by them,
// and "studio" at full brightness is the stage exactly as it was before there was a choice.

export type StudioLight = "studio" | "rim" | "even";

/** `turn`: the lamps turned round the model by so many degrees (the icon capture's "Direction"); left out, as they stand. */
export interface Studio { light: StudioLight; gain: number; turn?: number }

/** The stage as it opens. */
export const AS_LIT: Studio = { light: "studio", gain: 1 };

/** How far the brightness goes, in hundredths. */
export const GAIN = { least: 50, most: 175, step: 5 } as const;

export const STUDIOS: [StudioLight, string, string][] = [
  ["studio", "Studio", "A lamp from the front and two from behind, as the stage opens"],
  ["rim", "Rim", "Lit from behind: the outline of the model and the shape of its edges"],
  ["even", "Even", "The same light from every side and no shadow: the texture's colours as they were painted"],
];

/** What a look sets: each lamp, the room's light, the picture's exposure and how dark the shadow on the floor is. */
export interface LampLook { keyI: number; rimI: number; rim2I: number; env: number; exposure: number; shadow: number }

/** Each arrangement as a share of the stage's own look: the front lamp, the two behind, the room, the shadow. */
const SHARE: Record<StudioLight, [key: number, rim: number, rim2: number, env: number, shadow: number]> = {
  studio: [1, 1, 1, 1, 1],
  rim: [0.3, 1.6, 1.6, 0.45, 0.6],
  even: [0.2, 0, 0, 2.1, 0],
};

/** A brightness kept inside what the slider offers; anything that is no number is full brightness. */
export const gainOf = (gain: number): number => (Number.isFinite(gain) ? Math.min(GAIN.most, Math.max(GAIN.least, Math.round(gain * 100))) / 100 : 1);

/** The stage's look under an arrangement. "studio" at full brightness gives the look back unchanged. */
export function litAs<T extends LampLook>(base: T, studio: Studio): T {
  const [key, rim, rim2, env, shadow] = SHARE[studio.light] ?? SHARE.studio;
  return { ...base, keyI: base.keyI * key, rimI: base.rimI * rim, rim2I: base.rim2I * rim2, env: base.env * env, exposure: base.exposure * gainOf(studio.gain), shadow: base.shadow * shadow };
}

/** The arrangement or the brightness is not the stage's own. */
export const isLitAnew = (s: Studio): boolean => s.light !== "studio" || gainOf(s.gain) !== 1;

/** The words on the tool: "Studio", the arrangement chosen, and the brightness where it was moved. */
export function studioName(s: Studio): string {
  const name = STUDIOS.find(([k]) => k === s.light)?.[1] ?? "Studio";
  const gain = gainOf(s.gain);
  return gain === 1 ? name : `${name} · ${Math.round(gain * 100)} %`;
}
