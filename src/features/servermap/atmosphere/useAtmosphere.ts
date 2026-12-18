// The map tab's Atmosphere and sound state: whether its panel is open, whether "Hear the map" is on (off at first, and
// each time the tab opens), the names the client had no playable file for, and where the camera's place goes after
// each picture. Light: the panel and the audio load when first used (MapPage).

import { useCallback, useRef, useState } from "react";
import type { V3 } from "../../world/mapModel";

export function useAtmosphere() {
  const [open, setOpen] = useState(false);
  const [hear, setHear] = useState(false);
  const [missing, setMissing] = useState<string[]>([]);
  /** Set by HearTheMap while it plays. */
  const heard = useRef<((camera: V3) => void) | null>(null);
  const miss = useCallback((name: string) => setMissing((m) => (m.includes(name) ? m : [...m, name])), []);
  return {
    open,
    toggle: () => setOpen((o) => !o),
    close: () => setOpen(false),
    hear,
    turnHear: () => setHear((h) => !h),
    missing,
    miss,
    heard,
  };
}
