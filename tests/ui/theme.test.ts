import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { LESS_MOTION, readMotion } from "../../src/lib/motion.ts";
import { readTheme } from "../../src/lib/theme.ts";

test("dark unless light was chosen", () => {
  assert.equal(readTheme({ getItem: () => "light" }), "light");
  for (const v of [null, "", "dark", "LIGHT", "{}"]) assert.equal(readTheme({ getItem: () => v }), "dark");
});
test("storage that throws means dark", () => {
  assert.equal(readTheme({ getItem: () => { throw new Error("blocked"); } }), "dark");
});

// The real stylesheet: `@theme` holds dark, `:root.light` overrides it.
const css = readFileSync(new URL("../../src/styles/index.css", import.meta.url), "utf8");
function block(open: string): string {
  const at = css.indexOf(open);
  assert.ok(at >= 0, `${open} block is missing from index.css`);
  const start = css.indexOf("{", at) + 1;
  return css.slice(start, css.indexOf("}", start));
}
function declared(body: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const m of body.matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{6})\b/g)) out[m[1]!] = m[2]!;
  return out;
}
const dark = declared(block("@theme static {"));
const light = { ...dark, ...declared(block(":root.light {")) };
const tokens = (theme: "light" | "dark") => (theme === "light" ? light : dark);

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}
const need = (theme: "light" | "dark", name: string): string => {
  const v = tokens(theme)[name];
  assert.ok(v, `${theme}: --${name} is not defined in index.css`);
  return v;
};

test("text reads on every surface, in both themes", () => {
  for (const theme of ["light", "dark"] as const)
    for (const text of ["color-text-0", "color-text-1", "color-text-2", "color-text-3", "text-color-gold", "text-color-gold-strong", "color-ok", "color-warn", "color-err", "color-info"])
      for (const bg of ["color-bg-0", "color-bg-1", "color-bg-2", "color-bg-3"])
        assert.ok(contrast(need(theme, text), need(theme, bg)) >= 4.5, `${theme} ${text} on ${bg}`);
});
// docs/REDESIGN.md, B2: what is chosen or pressed is drawn on bg-4, with the two strongest texts and the accent's text.
test("what is chosen or pressed still reads: the strong texts and the accent on the pressed surface, in both themes", () => {
  for (const theme of ["light", "dark"] as const)
    for (const text of ["color-text-0", "color-text-1", "text-color-gold-strong"])
      assert.ok(contrast(need(theme, text), need(theme, "color-bg-4")) >= 4.5, `${theme} ${text} on color-bg-4: ${contrast(need(theme, text), need(theme, "color-bg-4")).toFixed(2)}`);
});
// The owner's order of 2026-12-23, Direction D v31: its table of roles, in both themes, and no other values. It
// replaces the palette of 2026-12-22 (graphite #0e0f12 / #17191e and the blue #4c8fe6), which this test pinned before.
test("both themes carry Direction D v31's roles: canvas, surface, selection, text, accent, blue and the main button", () => {
  const roles: Record<string, [dark: string, light: string]> = {
    "color-bg-1": ["#0c1119", "#f0f4fa"], // canvas
    "color-bg-0": ["#151e2b", "#ffffff"], // surface
    "color-bg-4": ["#1a385a", "#dcecff"], // selection
    "color-text-0": ["#f0f5fd", "#112239"], // text
    "text-color-gold": ["#92c6ff", "#0b58af"], // accent
    "background-color-gold": ["#7fbaff", "#185fc0"], // blue
    "color-main-0": ["#94c8ff", "#2370d5"], // the main button, from
    "color-main-1": ["#73b4fc", "#1056b5"], // and to
  };
  for (const [name, [d, l]] of Object.entries(roles)) {
    assert.equal(need("dark", name).toLowerCase(), d, `dark ${name}`);
    assert.equal(need("light", name).toLowerCase(), l, `light ${name}`);
  }
  // The field and the frame are set outside the token blocks, once for each theme.
  const base = css.slice(css.indexOf("@layer base {"));
  const [darkRoot, lightRoot] = [base.slice(0, base.indexOf(":root.light {")), base.slice(base.indexOf(":root.light {"))];
  assert.match(darkRoot, /--well: #0b131f;/);
  assert.match(lightRoot, /--well: #f7f9fe;/);
  // The design's running page draws its top bar and rail #0b0f14, not its table's #101721: the page is followed, and
  // #101721 is the bottom bar and the menus' column.
  assert.match(darkRoot, /--chrome: #0b0f14;\s+--chrome-low: #101721;/);
  assert.match(lightRoot, /--chrome: #f8fafd;/);
  // The words on the main button, and the frame's quiet words on the frame.
  const ink = (root: string, name: string) => new RegExp(`--${name}: (#[0-9a-f]{6});`).exec(root)![1]!;
  for (const [theme, root] of [["dark", darkRoot], ["light", lightRoot]] as const) {
    for (const fill of ["color-main-0", "color-main-1"]) assert.ok(contrast(ink(root, "color-main-ink"), need(theme, fill)) >= 4.5, `${theme} main ink on ${fill}`);
    assert.ok(contrast(ink(root, "frame-quiet"), ink(root, "chrome")) >= 4.5, `${theme} quiet words on the frame`);
    for (const text of ["color-text-0", "color-text-1", "color-text-3", "text-color-gold"]) assert.ok(contrast(need(theme, text), ink(root, "chrome")) >= 4.5, `${theme} ${text} on the frame`);
  }
});
test("a field's edge, and the line the keyboard's ring is drawn in, stand out from every surface they are on", () => {
  // WCAG 1.4.11: 3:1 for what shows that a control is one and where the keyboard is.
  for (const theme of ["light", "dark"] as const)
    for (const line of ["color-edge", "color-gold"])
      for (const bg of ["color-bg-0", "color-bg-1", "color-bg-2"])
        assert.ok(contrast(need(theme, line), need(theme, bg)) >= 3, `${theme} ${line} on ${bg}: ${contrast(need(theme, line), need(theme, bg)).toFixed(2)}`);
  // Fields take that edge where their classes ask for line-strong, and a select keeps a ring.
  assert.match(css, /:where\(input, select, textarea, \[role="switch"\] > span\):not\(\.workspace \*\) \{\s+--color-line: var\(--color-edge\);\s+--color-line-strong: var\(--color-edge\);/);
  assert.match(css, /\nselect:focus-visible \{\s+outline: 2px solid var\(--color-gold\);/);
});
test("an icon with no name of its own is kept from a screen reader", () => {
  const sprite = readFileSync("src/features/table/IconSprite.tsx", "utf8");
  assert.match(sprite, /p\.label \? \(\{ role: "img", "aria-label": p\.label \} as const\) : \(\{ "aria-hidden": true \} as const\)/);
  assert.doesNotMatch(sprite, /role="img" aria-label=\{p\.label\}/);
});
test("gold ink reads on every gold fill, in both themes", () => {
  for (const theme of ["light", "dark"] as const)
    for (const fill of ["background-color-gold", "background-color-gold-strong"])
      assert.ok(contrast(need(theme, "color-gold-ink"), need(theme, fill)) >= 4.5, `${theme} ink on ${fill}`);
});
test("both themes define every token the table asks for", () => {
  for (const name of ["color-bg-4", "color-line", "color-line-strong", "color-gold", "color-gold-strong", "color-stage-0", "color-stage-1"])
    for (const theme of ["light", "dark"] as const) need(theme, name);
});

function sources(dir = new URL("../../src/", import.meta.url)): string[] {
  const out: string[] = [];
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === "dev") continue;
    const p = new URL(e.name + (e.isDirectory() ? "/" : ""), dir);
    if (e.isDirectory()) out.push(...sources(p));
    else if (/\.tsx?$/.test(e.name)) out.push(fileURLToPath(p));
  }
  return out;
}
test("no text is smaller than 12 px", () => {
  const small = sources().filter((f) => /text-\[(?:\d|1[01])(?:\.\d+)?px\]/.test(readFileSync(f, "utf8")));
  assert.deepEqual(small, []);
});

test("the accent is the world editor's blue in the whole studio, and its workspace sets no colour of its own", () => {
  // Blue: more blue than red in every accent token, in both themes (gold was the other way round).
  const channels = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as [number, number, number];
  for (const theme of ["light", "dark"] as const)
    for (const name of ["text-color-gold", "text-color-gold-strong", "background-color-gold", "background-color-gold-strong", "color-gold", "color-gold-strong"]) {
      const [r, g, b] = channels(need(theme, name));
      assert.ok(b > g && g > r, `${theme} --${name} is ${need(theme, name)}`);
    }
  // A label on a blue fill: dark ink on the dark theme's light blues, white on the light theme's deep ones, as the
  // design has them ("gold ink reads on every gold fill" above measures both at 4.5:1 or more).
  assert.equal(need("light", "color-gold-ink"), "#ffffff");
  assert.equal(need("dark", "color-gold-ink"), "#061a35");
  assert.doesNotMatch(css, /\.workspace \{[^}]*--(?:text-color|background-color|color)-gold/, "one accent, set in one place");
});

// docs/REDESIGN.md, B6: the studio's motion is two times and one curve, and none of it is written anywhere else.
test("every transition takes its time from the motion tokens, and reduced motion stops them all", () => {
  for (const [name, value] of [["motion-fast", "100ms"], ["motion", "160ms"], ["default-transition-duration", "100ms"]] as const)
    assert.match(css, new RegExp(`\\n\\s+--${name}: ${value};`), name);
  const studio = readFileSync(new URL("../../src/styles/studio.css", import.meta.url), "utf8");
  for (const sheet of [css, studio])
    for (const rule of sheet.matchAll(/\btransition:\s*([^;]+);/g))
      assert.ok(rule[1] === "none" || !/\d(ms|s)\b/.test(rule[1]!), `a transition writes its own time: ${rule[1]}`);
  const own = sources().flatMap((file) => (/servermap|workspace/.test(file) ? [] : [...readFileSync(file, "utf8").matchAll(/\bduration-(\d+|\[[^\]]+\])/g)].map((m) => `${file}: ${m[0]}`)));
  assert.deepEqual(own, [], "a component writes its own duration");
  assert.match(css, /@media \(prefers-reduced-motion: reduce\) \{\s+\* \{\s+transition-duration: 0ms !important;\s+animation-duration: 0ms !important;/);
});

// docs/REDESIGN.md, D23: less motion is also the studio's own choice, at the top of Settings beside the theme.
test("less motion is what Windows asks unless it was chosen here, and it stops what the system's setting stops", () => {
  assert.equal(readMotion({ getItem: () => "less" }), "less");
  for (const v of [null, "", "system", "LESS", "{}"]) assert.equal(readMotion({ getItem: () => v }), "system");
  assert.equal(readMotion({ getItem: () => { throw new Error("blocked"); } }), "system");
  assert.equal(LESS_MOTION, "less-motion");
  assert.match(css, /\n\.less-motion \* \{\s+transition-duration: 0ms !important;\s+animation-duration: 0ms !important;/, "the same two lines as the system's setting");
  const read = (file: string) => readFileSync(new URL(`../../src/${file}`, import.meta.url), "utf8");
  assert.match(read("main.tsx"), /applyTheme\(savedTheme\(\)\);\s+applyMotion\(savedMotion\(\)\);/, "before the first frame, as the theme is");
  const view = read("components/ModelViewport.tsx");
  assert.match(view, /const mayTurn = \(\) => !lessMotion\(\);/, "a 3D preview does not turn by itself");
  assert.match(view, /if \(motion === "less"\) setTurning\(false\);/, "and one that turns stops when it is chosen");
  assert.match(read("lib/motion.ts"), /classList\.contains\(LESS_MOTION\) \|\| window\.matchMedia\("\(prefers-reduced-motion: reduce\)"\)\.matches/);
  const settings = read("features/Settings.tsx");
  assert.match(settings, /<SettingsPage[^>]*>\s+<Look \/>/, "the first group of the page");
  assert.match(settings, /role="radiogroup" aria-labelledby="look-theme"/);
  assert.match(settings, /role="radio" data-theme=\{t\.theme\} aria-checked=\{theme === t\.theme\} tabIndex=\{theme === t\.theme \? 0 : -1\}/, "one stop, the arrow keys choose");
  assert.match(settings, /<Switch on=\{motion === "less"\} onChange=\{\(on\) => setMotion\(on \? "less" : "system"\)\}>/);
});

// docs/REDESIGN.md, B3: six sizes of type, all named. The world editor keeps what it was approved with.
test("type has six named sizes, and no component or stylesheet writes one of its own", () => {
  const px = (name: string): number => Number(new RegExp(`\\n  --${name}: ([\\d.]+)px;`).exec(css)?.[1]);
  assert.deepEqual(["text-2xs", "text-xs", "text-sm", "text-base", "text-md", "text-lg"].map(px), [12, 12.5, 13, 13.5, 15, 18]);
  // Direction D v31 adds four display sizes, for a page's own name only: a document's header, Home's name, Home's lit
  // card (measured 22, 26, 32 and 45.75 on its page). They are named too; the six above remain the sizes of the work.
  assert.deepEqual(["text-xl", "text-2xl", "text-3xl", "text-4xl"].map(px), [22, 26, 32, 46]);
  const frozen = /servermap|features[\\/]workspace/;
  const own = sources().flatMap((file) => (frozen.test(file) ? [] : [...readFileSync(file, "utf8").matchAll(/\btext-\[[\d.]+(px|rem)\]/g)].map((m) => `${file}: ${m[0]}`)));
  assert.deepEqual(own, [], "a component writes its own size of type");
  for (const sheet of ["styles/studio.css", "styles/home.css", "features/media.css"])
    for (const rule of readFileSync(new URL(`../../src/${sheet}`, import.meta.url), "utf8").matchAll(/\bfont(?:-size)?:\s*([^;]+);/g))
      assert.ok(!/\d(px|rem)\b(?!\/)/.test(rule[1]!.replace(/\/[\d.]+px/, "")) || rule[1] === "0", `${sheet} writes a size: ${rule[1]}`);
});

// docs/REDESIGN.md, B5: three named corners and a full round for a pill or a dot; no component writes one of its own.
// Their values are Direction D v31's, measured on its page: 4 a field and a chip, 5 a button and a row, 6 a panel and
// a tab (they were 3, 4, 6). What floats is rounder, in the stylesheet where it is drawn.
test("a corner is one of the three named ones, or fully round", () => {
  const px = (name: string): number => Number(new RegExp(`\\n  --${name}: (\\d+)px;`).exec(css)?.[1]);
  assert.deepEqual(["radius-xs", "radius-sm", "radius-md"].map(px), [4, 5, 6]);
  const studio = readFileSync(new URL("../../src/styles/studio.css", import.meta.url), "utf8");
  assert.match(studio, /\.studio-pop \{[^}]*border-radius: 9px;/, "a menu");
  assert.match(studio, /\.studio-modal \{\s+--modal-corner: 11px;/, "a window");
  assert.match(css, /:focus-visible \{\s+outline: 2px solid var\(--color-gold\);\s+outline-offset: -2px;/, "the keyboard's ring is inside the control");
  const frozen = /servermap|features[\\/]workspace/;
  const own = sources().flatMap((file) =>
    frozen.test(file) ? [] : [...readFileSync(file, "utf8").matchAll(/\brounded(?:-[trblse]{1,2})?-(\[[^\]]+\]|lg|xl|2xl|3xl)/g)].map((m) => `${file}: ${m[0]}`),
  );
  assert.deepEqual(own, [], "a component writes its own corner");
});

// docs/REDESIGN.md, B7: a button that shows only a picture says what it does, to a pointer and to a screen reader.
test("no button that holds only an icon is without a name", () => {
  const frozen = /servermap|features[\\/]workspace/;
  let seen = 0;
  const unnamed: string[] = [];
  for (const file of sources()) {
    if (frozen.test(file) || !file.endsWith(".tsx")) continue;
    const text = readFileSync(file, "utf8");
    for (const m of text.matchAll(/<button\b((?:[^>]|=>)*?)>\s*((?:<[A-Z][\w.]*\b[^<>]*\/>\s*)+)<\/button>/g)) {
      seen++;
      if (!/aria-label|title=|\{\.\.\./.test(m[1]!)) unnamed.push(`${file}:${text.slice(0, m.index).split("\n").length}`);
    }
  }
  assert.ok(seen >= 20, `the scan still finds the icon-only buttons (${seen})`);
  assert.deepEqual(unnamed, []);
  // The shared one cannot be made without its name.
  assert.match(readFileSync("src/components/ui/primitives.tsx", "utf8"), /icon: LucideIcon; label: string; active\?: boolean \}\) \{\s+return \(\s+<button\s+type="button"\s+aria-label=\{label\}\s+title=\{label\}/);
});
