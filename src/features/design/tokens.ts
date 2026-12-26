// What the design sample shows (DesignSample.tsx), and what a test holds it to: every token named here is one the
// stylesheet defines, in both themes (tests/ui/designSample.test.ts).

export interface Shown {
  /** The custom property, without its two dashes. */
  token: string;
  /** What it is for, in a few words. */
  use: string;
}

export const SURFACES: Shown[] = [
  { token: "color-bg-1", use: "The window" },
  { token: "color-bg-0", use: "A panel, a page" },
  { token: "color-bg-2", use: "Raised on a panel" },
  { token: "color-bg-3", use: "Pointed at" },
  { token: "color-bg-4", use: "Pressed, chosen" },
];
export const LINES: Shown[] = [
  { token: "color-line", use: "Hairline" },
  { token: "color-line-strong", use: "Around a control" },
  { token: "color-edge", use: "A field's edge" },
];
export const TEXTS: Shown[] = [
  { token: "color-text-0", use: "Values, heads" },
  { token: "color-text-1", use: "Labels" },
  { token: "color-text-2", use: "Hints" },
  { token: "color-text-3", use: "Small print" },
];
export const ACCENTS: Shown[] = [
  { token: "color-main-0", use: "The main button, from" },
  { token: "color-main-1", use: "The main button, to" },
  { token: "background-color-gold", use: "Fill: what is chosen" },
  { token: "background-color-gold-strong", use: "The fill, pointed at" },
  { token: "text-color-gold", use: "Text, links" },
  { token: "text-color-gold-strong", use: "Strong text" },
  { token: "color-gold", use: "The ring, a chosen line" },
  { token: "color-gold-ink", use: "The label on the fill" },
];
export const STATES: Shown[] = [
  { token: "color-ok", use: "Saved, confirmed" },
  { token: "color-warn", use: "Unsaved, a warning" },
  { token: "color-err", use: "Refused, danger" },
  { token: "color-info", use: "For your information" },
];
export const SHAPES: Shown[] = [
  { token: "radius-xs", use: "A field, a chip" },
  { token: "radius-sm", use: "A button, a row" },
  { token: "radius-md", use: "A panel, a tab" },
];

/** The sizes of type, largest first: the class that draws each, and the pixels its token gives. */
export const SIZES = [
  { name: "Home's lit card", px: "46", className: "text-4xl font-semibold tracking-tighter", sample: "Item.SData" },
  { name: "The studio's name", px: "32", className: "text-3xl font-semibold tracking-tight", sample: "Data Studio" },
  { name: "A lit title on a low window", px: "26", className: "text-2xl font-semibold tracking-tight", sample: "Open a client" },
  { name: "A list's head on Home", px: "22", className: "text-xl font-semibold tracking-tight", sample: "Clients" },
  { name: "Document title", px: "18", className: "text-lg font-semibold tracking-tight", sample: "EP5 · Item.SData" },
  { name: "Body", px: "13.5", className: "text-base", sample: "Open a client, change what you need, and save it back." },
  { name: "Label, button, panel head", px: "13", className: "text-sm font-medium", sample: "Save to change list" },
  { name: "Hint", px: "12.5", className: "text-xs", sample: "Saves a table 2 seconds after your last edit." },
  { name: "Small print", px: "12", className: "text-2xs", sample: "16,949 rows · windows-1252" },
] as const;
/** The custom properties behind [`SIZES`], smallest first. */
export const SIZE_TOKENS = ["text-2xs", "text-xs", "text-sm", "text-base"] as const;

/** Shared parts the redesign names that are not built as shared parts yet. */
export const MISSING: string[] = [
  "A number field that takes arithmetic, drags, and shows its unit",
  "A choice with a search box (combo)",
  "Checkbox and radio drawn by the studio (the browser's are used)",
  "A slider",
  "A menu and a right-click menu as one shared part (each screen has its own)",
  "A toolbar that folds into \"More\" by itself",
  "A tree as a shared part",
  "A tooltip with the key beside the name (the browser's title is used)",
  "A progress bar with what is being done and Cancel",
  "Three densities for every list, chosen once",
];
