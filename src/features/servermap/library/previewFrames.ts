// A moving model's frames in the Content Browser's preview. A .vani stores every frame's points where they are in
// the world, so a bird that flies a round leaves the picture after a few frames. Kept in view, each frame is shown
// moved back so that its middle is where the first frame's was: the shape still moves (wings, a turn), the travel does
// not. Only the picture is moved: the file and the map are not.

/** The middle of the box around every point of `meshes`; null when they have no point. */
export function middleOf(meshes: readonly { positions: Float32Array }[]): [number, number, number] | null {
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (const m of meshes)
    for (let i = 0; i + 2 < m.positions.length; i += 3)
      for (let k = 0; k < 3; k++) {
        const v = m.positions[i + k]!;
        if (!Number.isFinite(v)) continue;
        if (v < lo[k]!) lo[k] = v;
        if (v > hi[k]!) hi[k] = v;
      }
  return lo.every(Number.isFinite) && hi.every(Number.isFinite) ? [(lo[0]! + hi[0]!) / 2, (lo[1]! + hi[1]!) / 2, (lo[2]! + hi[2]!) / 2] : null;
}

/** `meshes` moved so that their middle is at `home`: new points, the ones given are left as they are. The same
 *  meshes when they have no point or are there already. */
export function keptAt<M extends { positions: Float32Array }>(meshes: readonly M[], home: readonly [number, number, number]): readonly M[] {
  const at = middleOf(meshes);
  if (!at) return meshes;
  const by = [home[0] - at[0], home[1] - at[1], home[2] - at[2]];
  if (by.every((d) => d === 0)) return meshes;
  return meshes.map((m) => {
    const positions = new Float32Array(m.positions.length);
    for (let i = 0; i < positions.length; i++) positions[i] = m.positions[i]! + by[i % 3]!;
    return { ...m, positions };
  });
}
