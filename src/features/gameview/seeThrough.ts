// The old-client map page's 3D view in Game: the canvas
// clears to nothing so the game's picture under the page shows, and the studio draws only its overlays over it.

import type * as THREE from "three";

/** For one picture: cleared to nothing, `ground` drawn first and into depth only (the overlays then hide behind its hills),
 *  `hidden` not drawn. Undone by the function it returns, so the studio view is as it was. */
export function seeThrough(renderer: Pick<THREE.WebGLRenderer, "getClearAlpha" | "setClearAlpha">, ground: THREE.Mesh | null, hidden: (THREE.Object3D | null)[]): () => void {
  const alpha = renderer.getClearAlpha(), shown = hidden.map((o) => o?.visible ?? false);
  const materials = ground ? ([ground.material].flat() as THREE.Material[]) : [], writes = materials.map((m) => m.colorWrite), order = ground?.renderOrder ?? 0;
  renderer.setClearAlpha(0);
  if (ground) ground.renderOrder = -1;
  for (const m of materials) m.colorWrite = false;
  for (const o of hidden) if (o) o.visible = false;
  return () => {
    renderer.setClearAlpha(alpha);
    if (ground) ground.renderOrder = order;
    materials.forEach((m, i) => (m.colorWrite = writes[i]!));
    hidden.forEach((o, i) => o && (o.visible = shown[i]!));
  };
}
