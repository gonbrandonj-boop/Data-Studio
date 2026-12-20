// What a picture's scene holds for the graphics card, worked out from the scene itself: its shapes' numbers and its
// textures' pixels. The browser does not say what the card uses, so these are the sizes of what was given to it, each
// counted once however many meshes share it. Pure: it reads objects by their fields, so a test needs no picture.

export interface Held {
  /** The different textures the scene's materials name, and the bytes of their pixels with their smaller copies. */
  textures: number;
  textureBytes: number;
  /** The different shapes, and the bytes of their vertices, indices and instance matrices. */
  shapes: number;
  meshBytes: number;
}

type Bag = Record<string, unknown>;
const isBag = (v: unknown): v is Bag => typeof v === "object" && v !== null;
const bytesOf = (v: unknown): number => (isBag(v) && typeof v.byteLength === "number" ? v.byteLength : 0);

/** A texture's pixels in bytes: its own data, or four a pixel; a third more when smaller copies are made of it. */
function textureBytes(t: Bag): number {
  const copies = Array.isArray(t.mipmaps) ? t.mipmaps : [], image = isBag(t.image) ? t.image : {};
  // Smaller copies given with it (a compressed texture's): they are all there is.
  const given = copies.reduce((n: number, m) => n + (isBag(m) ? bytesOf(m.data) : 0), 0);
  if (given > 0) return given;
  const width = Number(image.width) || 0, height = Number(image.height) || 0, depth = Number(image.depth) || 1;
  const own = bytesOf(image.data) || width * height * depth * 4;
  return t.generateMipmaps === true ? Math.round((own * 4) / 3) : own;
}

/** Everything under `root` that would be drawn, counted. `root`: what has three.js's `traverse`. */
export function heldBy(root: { traverse: (each: (o: unknown) => void) => void }): Held {
  const textures = new Set<unknown>(), shapes = new Set<unknown>(), buffers = new Set<unknown>();
  let textureSum = 0, meshSum = 0;
  const buffer = (attribute: unknown) => {
    // Attributes that share one array (interleaved ones, a batch's matrices on all its parts) are one upload.
    const array = isBag(attribute) ? (isBag(attribute.data) ? attribute.data.array : attribute.array) : null;
    if (!isBag(array) || buffers.has(array)) return;
    buffers.add(array);
    meshSum += bytesOf(array);
  };
  const texture = (v: unknown) => {
    if (Array.isArray(v)) return v.forEach(texture);
    if (!isBag(v) || v.isTexture !== true || textures.has(v)) return;
    textures.add(v);
    textureSum += textureBytes(v);
  };
  root.traverse((o) => {
    if (!isBag(o)) return;
    const g = o.geometry;
    if (isBag(g)) {
      if (!shapes.has(g)) {
        shapes.add(g);
        if (isBag(g.attributes)) Object.values(g.attributes).forEach(buffer);
        buffer(g.index);
      }
      buffer(o.instanceMatrix);
      buffer(o.instanceColor);
    }
    for (const m of Array.isArray(o.material) ? o.material : [o.material]) {
      if (!isBag(m)) continue;
      Object.values(m).forEach(texture);
      if (isBag(m.uniforms)) for (const u of Object.values(m.uniforms)) if (isBag(u)) texture(u.value);
    }
  });
  return { textures: textures.size, textureBytes: textureSum, shapes: shapes.size, meshBytes: meshSum };
}
