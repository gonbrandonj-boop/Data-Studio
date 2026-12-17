// The values of an emitter in plain words, as the game's code reads them. What it does not read, or not in a proven way, is in [`otherOf`].

import { BLENDS, type EditRecord } from "./edits.ts";

export interface FieldOf {
  field: keyof EditRecord;
  label: string;
  /** `real`, `whole`: a number, or three for x, y and z. `flag`: not 0 is on. */
  kind: "real" | "whole" | "flag";
  options?: [number, string][];
  unit?: string;
  hint?: string;
  /** Which number of a list, when it is shown alone. */
  at?: number;
}

/** A flag ticked or not. Ticked again it is what the file has (`own`), which is not always 1. */
export const flagged = (on: boolean, own: number | null | undefined): number => (on ? own || 1 : 0);

/** Whether Ctrl+Z there is the text's own: a box that is typed in, not a tick or a color. */
export const typedIn = ({ tagName, type }: { tagName: string; type?: string }): boolean => tagName === "TEXTAREA" || (tagName === "INPUT" && type === "text");

const AXES: [number, string][] = [[0, "Not at all"], [1, "Around x"], [2, "Around y"], [3, "Around z"]];

export const GROUPS: { title: string; fields: FieldOf[] }[] = [
  {
    title: "Emission",
    fields: [
      { field: "minimumRate", label: "Rate, from", kind: "real", unit: "a second" },
      { field: "maximumRate", label: "Rate, to", kind: "real", unit: "a second", hint: "From 1 to 1 is one picture, after the emission time" },
      { field: "emissionDuration", label: "Emission time", kind: "real", unit: "s" },
      { field: "continueEmission", label: "Goes on after it (loop)", kind: "flag" },
      { field: "minimumLifetime", label: "Life, from", kind: "real", unit: "s" },
      { field: "maximumLifetime", label: "Life, to", kind: "real", unit: "s", hint: "0: a picture never goes. Not possible with the loop on" },
    ],
  },
  {
    title: "Picture",
    fields: [
      { field: "sourceBlend", label: "Blend, the picture", kind: "whole", options: BLENDS.map((name, i) => [i, `${i} ${name}`]) },
      { field: "destinationBlend", label: "Blend, what is behind", kind: "whole", options: BLENDS.map((name, i) => [i, `${i} ${name}`]) },
      { field: "baseAxis", label: "Stands", kind: "whole", options: [[0, "Facing the camera"], [1, "Flat on the ground"], [2, "Upright"], [3, "As the effect is turned"]] },
      { field: "alternateUv", label: "Mirrors its texture", kind: "flag" },
      { field: "frameInterval", label: "Each texture stays", kind: "real", unit: "s" },
      { field: "animationLoop", label: "Textures and mesh start again (loop)", kind: "flag" },
    ],
  },
  {
    title: "Place, speed and direction",
    fields: [
      { field: "position", label: "Place", kind: "real" },
      { field: "spawnHalfExtents", label: "Born up to this far from it", kind: "real" },
      { field: "minimumVelocity", label: "Speed, from", kind: "real" },
      { field: "maximumVelocity", label: "Speed, to", kind: "real" },
      { field: "randomizeVelocity", label: "New speed at every step", kind: "flag" },
      { field: "motionMode", label: "Moves", kind: "whole", options: [[0, "Straight"], [1, "Round, in x and z"], [2, "Round, in y and x"], [3, "Round, in z and y"]] },
      { field: "angularSpeed", label: "Goes round by", kind: "real", unit: "rad/s" },
    ],
  },
  {
    title: "Gravity and pull",
    fields: [
      { field: "accelerationEnabled", label: "Gravity", kind: "flag" },
      { field: "acceleration", label: "Gravity pulls", kind: "real" },
      { field: "attractionEnabled", label: "Pulled to a point", kind: "flag" },
      { field: "attractionTarget", label: "The point", kind: "real" },
      { field: "attractionStrength", label: "How strong", kind: "real" },
    ],
  },
  {
    title: "Turning",
    fields: [
      { field: "spinEnabled", label: "Spins", kind: "flag" },
      { field: "spinSpeed", label: "Spins by", kind: "real", unit: "rad/s" },
      { field: "randomSpin", label: "Each by chance, up to that", kind: "flag" },
      { field: "rotationAxis", label: "Spins", kind: "whole", options: AXES },
      { field: "initialAngleAxis", label: "Born turned", kind: "whole", options: AXES },
      { field: "minimumAngleDegrees", label: "Turned, from", kind: "whole", unit: "degrees" },
      { field: "maximumAngleDegrees", label: "Turned, to", kind: "whole", unit: "degrees" },
    ],
  },
];

const EF3: FieldOf[] = [
  { field: "ef3RenderFields", at: 0, label: "EF3 value 1", kind: "whole", hint: "Not 0: a mesh hides what is behind it. A picture never does." },
  { field: "ef3RenderFields", at: 1, label: "EF3 value 2", kind: "whole", hint: "1: drawn on the ground, which the player here does not show." },
];
/** Values whose whole meaning is not proven. */
export const otherOf = (signature: string): FieldOf[] => [{ field: "unknown44", label: "Number 16 of the record", kind: "real", hint: "The game takes it from the file and does nothing with it." }, ...(signature === "EF3" ? EF3 : [])];

/** A number as typed; null: it is none. */
export function numberOf(text: string, whole: boolean): number | null {
  const n = Number(text.trim().replace(",", "."));
  return text.trim() === "" || !Number.isFinite(n) || (whole && !Number.isInteger(n)) ? null : n;
}
