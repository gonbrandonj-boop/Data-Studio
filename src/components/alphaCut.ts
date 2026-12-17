// The alpha test a textured part gets. Pure: no imports, no React.

/** three.js's `alphaTest` for a textured part. `mode` is the item record's alpha byte, and the client's shader clips
 *  only below 0.01 when the byte is 0, else draw solid. Without a record (the Models page) the texture decides: any
 *  transparent texel cuts at 0.5. */
export function alphaCut(mode: number | undefined, textureHasAlpha: boolean): number {
  if (mode === undefined) return textureHasAlpha ? 0.5 : 0;
  return mode === 0 ? 0.01 : 0;
}
