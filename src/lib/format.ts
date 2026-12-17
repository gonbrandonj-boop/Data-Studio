import type { FormatCategory, SupportLevel } from "./api";

/** The server's ItemID of an item's key: type x 1000 + type id. */
export const itemIdOf = (key: number): number => (key >> 8) * 1000 + (key & 255);
/** An id as people know it: an item's type, type id and ItemID, any other as it is. */
export const shownKey = (target: string, key: number | string): string => (target === "item" && typeof key === "number" ? `${key >> 8}:${key & 255} (${itemIdOf(key)})` : String(key));

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KiB", "MiB", "GiB", "TiB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v < 10 ? v.toFixed(2) : v < 100 ? v.toFixed(1) : v.toFixed(0)} ${units[i]}`;
}

export function formatCount(n: number): string {
  return n.toLocaleString("en-US");
}

export function formatTime(ms: number): string {
  const d = new Date(ms);
  return d.toLocaleTimeString("en-GB", { hour12: false });
}

export function formatDate(ms: number): string {
  return new Date(ms).toLocaleString("en-GB", { dateStyle: "medium", timeStyle: "short" });
}

export function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export const SUPPORT_LABEL: Record<SupportLevel, string> = {
  editable: "Editable",
  read_only: "Read-only",
  recognized: "Recognized",
};

export const SUPPORT_HINT: Record<SupportLevel, string> = {
  editable: "Read and write, tested against real files",
  read_only: "Content decoded and verified; no writer yet",
  recognized: "Known format; nothing decoded yet (kept byte-for-byte)",
};

export const CATEGORY_LABEL: Record<FormatCategory, string> = {
  archive: "Archives",
  table: "Tables",
  text: "Text",
  model: "Models",
  animation: "Animation",
  effect: "Effects",
  world: "Worlds",
  texture: "Textures",
  audio: "Audio",
  config: "Configuration",
  other: "Other",
};
