// The frame's own small state: Slim (the rail as icons alone, as Direction D v31 has it), kept between runs, the
// Clients list asked for while no client is open, which lasts until one is, and the Records list shown beside the
// page in the Clients list's place (the rail's Records), which lasts until it is switched off. Startup code: tiny.
import { create } from "zustand";

/** Where Slim is kept between runs. */
export const SLIM_KEPT = "studio.slim";
/** Anything but Slim's own kept word is the rail with its labels, as at the first run. */
export const slimFromKept = (kept: string | null): boolean => kept === "on";

function kept(): string | null {
  try {
    return localStorage.getItem(SLIM_KEPT);
  } catch {
    return null; // storage switched off: the rail with its labels
  }
}

export const useFrame = create<{ slim: boolean; listAsked: boolean; records: boolean }>(() => ({ slim: slimFromKept(kept()), listAsked: false, records: false }));

export function setSlim(slim: boolean): void {
  useFrame.setState({ slim });
  try {
    localStorage.setItem(SLIM_KEPT, slim ? "on" : "off");
  } catch {
    // storage switched off: Slim lasts this run
  }
}
