// The graphics renderer the page reads from WEBGL_debug_renderer_info, in plain words. The window pins ANGLE to Direct3D 11
// (`additionalBrowserArgs` in tauri.conf.json); anything else means that pin did not take.

interface RendererNote {
  kind: "fine" | "problem" | "slow" | "unknown";
  words: string;
}

/** `info`: the unmasked renderer string, or null when the page was not given one (masked, or a lost context): said so, not silent. */
export function rendererNote(info: string | null | undefined): RendererNote {
  if (!info) return { kind: "unknown", words: "The renderer was not reported, so the page cannot say which Direct3D draws the map." };
  // `Direct3D11on12` runs on Direct3D 12, so it is read before the plain Direct3D 11.
  if (/d(?:irect)?3d\s*11\s*on\s*12/i.test(info)) return { kind: "problem", words: "The map is drawn on Direct3D 11 on 12 (Direct3D 12), not Direct3D 11." };
  if (/basic render driver/i.test(info)) {
    return { kind: "slow", words: "The map is drawn by Windows' basic software driver, which is slow (this can happen over Remote Desktop)." };
  }
  if (/d(?:irect)?3d\s*12/i.test(info)) return { kind: "problem", words: "The map is drawn on Direct3D 12, not Direct3D 11." };
  if (/d(?:irect)?3d\s*9/i.test(info)) return { kind: "problem", words: "The map is drawn on Direct3D 9, not Direct3D 11." };
  if (/d(?:irect)?3d\s*11/i.test(info)) return { kind: "fine", words: "Drawn on Direct3D 11." };
  return { kind: "problem", words: `The map is not drawn on Direct3D 11 (${info.slice(0, 80)}).` };
}
