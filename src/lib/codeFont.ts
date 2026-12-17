import { create } from "zustand";

/** The font and size of the text editor; `font` empty: the studio's own. */
export interface CodeFont {
  font: string;
  size: number;
}

/** Fonts of Windows itself; one this PC lacks shows as the studio's own. */
export const CODE_FONTS = ["Cascadia Mono", "Consolas", "Courier New", "Lucida Console"];
export const CODE_SIZES = [10, 11, 12, 12.5, 13, 14, 15, 16, 18, 20, 24];

const KEY = "studio.codeFont";
const DEFAULT: CodeFont = { font: "", size: 12.5 };

/** The saved choice; each part that is missing or not one of the choices is the studio's own. */
export function readCodeFont(store: Pick<Storage, "getItem">): CodeFont {
  try {
    const kept = (JSON.parse(store.getItem(KEY) ?? "null") ?? {}) as Partial<CodeFont>;
    return {
      font: CODE_FONTS.find((f) => f === kept.font) ?? DEFAULT.font,
      size: CODE_SIZES.find((s) => s === kept.size) ?? DEFAULT.size,
    };
  } catch {
    return DEFAULT;
  }
}

export const useCodeFont = create<CodeFont>(() => readCodeFont({ getItem: (key) => localStorage.getItem(key) }));

export function setCodeFont(change: Partial<CodeFont>): void {
  useCodeFont.setState(change);
  try {
    localStorage.setItem(KEY, JSON.stringify(useCodeFont.getState()));
  } catch {
    // It holds for this run; the choice just does not survive a restart.
  }
}
