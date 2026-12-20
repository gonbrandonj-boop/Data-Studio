// A field's ground drawn as the game blends it (FORMAT_SPEC.md, "A field's coverage and light textures", read in an
// Episode 6 Game.exe): in each patch of 16 cells the slots the map's slot grid names there are drawn in rising order,
// the tile's first one whole and each later one over it by the alpha of its coverage texture (left out under 8 of
// 255); a slot's colour is its detail texture, repeated every tile size from the tile's own corner, plus its
// coverage's colour less a half; the whole is multiplied by the tile's light texture (sub_5D8180). The coverage
// pictures are the texture's own bytes, so the coverage brush changes them in place and only the pictures it touched
// are sent to the graphics card again.

import * as THREE from "three";
import { SLOTS, TILE, type Coverage, type Lights } from "../../lib/legacy/coverApi.ts";
import type { GroundSlot, GroundTextures } from "../../lib/legacy/mapsApi";
import { slotColor } from "../world/mapModel.ts";
import { SIDE, stretched } from "./clientModels.ts";
import { DRAWN_FROM, drawnOf, PATCH_CELLS, type BakeParts, type CoverField, type Drawn } from "./terrain/cover.ts";
import { CELL } from "./place.ts";

/** The side every light texture is drawn at. */
const LIGHT_SIDE = 512;
/** The most tiles a side this drawing takes (a field of 4096 units). */
const MOST_TILES = 4;
/** Where the game draws nothing: no slot of the patch is the tile's first, and none covers the texel. */
const NOTHING = "vec3(.03, .03, .04)";

type Own = <T extends { dispose: () => void }>(x: T) => T;

export interface CoverGround {
  material: THREE.ShaderMaterial;
  /** The coverage as painted: each picture's bytes are the texture's own. */
  field: CoverField;
  /** The slots the game draws in each patch, as the slot grid is now (`regrid` works them out again). */
  drawn: Drawn;
  /** Whether each slot has a detail texture. */
  textured: boolean[];
  /** Sends the pictures `indices` (tile * 8 + slot) to the graphics card again; null: all. */
  sent(indices: readonly number[] | null): void;
  /** Takes the coverage read again (the client's files with the tab's strokes). */
  take(c: Coverage): void;
  /** The slot grid changed: which slots each patch draws is worked out again. */
  regrid(): void;
  /** Slot `slot` draws `picture`, repeated every `tile` units; null: it has no texture. `later`: the caller gives
   *  several slots and calls `regrid` once after them. */
  slot(slot: number, picture: GroundSlot["picture"], tile: number, later?: boolean): void;
  /** What is shown: the slots hidden, the slot whose coverage is drawn in place of the ground (null: the ground), and
   *  whether the ground is also shaded by its shape. */
  look(hidden: readonly boolean[], cover: number | null, shade: boolean): void;
  /** What a bake of the ground reads (terrain/cover.ts `baked`), with the light textures or without. */
  bakeParts(lit: boolean): BakeParts;
}

/** `rgba` (`w` x `h`) at `side` x `side`, the nearest texel each. */
function fitted(rgba: Uint8Array, w: number, h: number, side: number): Uint8Array {
  if (w === side && h === side) return rgba;
  const out = new Uint8Array(side * side * 4);
  for (let y = 0; y < side; y++)
    for (let x = 0; x < side; x++) {
      const from = (Math.floor((y * h) / side) * w + Math.floor((x * w) / side)) * 4;
      out.set(rgba.subarray(from, from + 4), (y * side + x) * 4);
    }
  return out;
}

function arrayTexture(data: Uint8Array, side: number, layers: number, repeat: boolean, own: Own): THREE.DataArrayTexture {
  const t = own(new THREE.DataArrayTexture(data, side, side, layers));
  t.wrapS = t.wrapT = repeat ? THREE.RepeatWrapping : THREE.ClampToEdgeWrapping;
  t.minFilter = repeat ? THREE.LinearMipmapLinearFilter : THREE.LinearFilter;
  t.magFilter = THREE.LinearFilter;
  t.generateMipmaps = repeat;
  if (repeat) t.anisotropy = 8;
  t.needsUpdate = true;
  return t;
}

/** The detail textures of the slots, one layer each, and each slot's tile size (0: no texture). */
function detailsOf(textures: GroundTextures, own: Own) {
  const data = new Uint8Array(SIDE * SIDE * 4 * SLOTS), tiles = new Array<number>(SLOTS).fill(0);
  textures.slots.slice(0, SLOTS).forEach((s, i) => {
    if (!s.picture) return;
    data.set(stretched(s.picture.rgba, s.picture.width, s.picture.height), i * SIDE * SIDE * 4);
    tiles[i] = s.tile;
  });
  return { texture: arrayTexture(data, SIDE, SLOTS, true, own), data, tiles };
}

/** The coverage pictures, one layer a tile and slot. A slot with no file on a tile is drawn whole there with no colour
 *  of its own: the game sets no texture for it (sub_5D8180), which the fixed pipeline reads as opaque black; that
 *  much is inferred, as no client has a textured slot without its file. */
function coverOf(c: Coverage, own: Own) {
  const size = c.side * c.side * 4, data = new Uint8Array(size * c.planes.length);
  const planes = c.planes.map((plane, i) => {
    const mine = data.subarray(i * size, (i + 1) * size);
    if (plane) mine.set(plane);
    else for (let k = 3; k < size; k += 4) mine[k] = 255;
    return plane ? mine : null;
  });
  return { texture: arrayTexture(data, c.side, c.planes.length, false, own), planes };
}

/** The light textures, one layer a tile; white where a tile has none. */
function lightOf(lights: Lights, tiles: number, own: Own) {
  const size = LIGHT_SIDE * LIGHT_SIDE * 4, data = new Uint8Array(size * tiles).fill(255);
  lights.tiles.slice(0, tiles).forEach((t, i) => t && data.set(fitted(t.rgba, t.width, t.height, LIGHT_SIDE), i * size));
  return { texture: arrayTexture(data, LIGHT_SIDE, tiles, false, own), data };
}

const VERTEX = (flip: boolean) => `
  varying vec2 ground;
  varying vec3 facing;
  #include <fog_pars_vertex>
  void main() {
    ground = vec2(position.x, ${flip ? "-position.z" : "position.z"});
    facing = normal;
    vec4 mvPosition = modelViewMatrix * vec4(position, 1.);
    gl_Position = projectionMatrix * mvPosition;
    #include <fog_vertex>
  }`;

const FRAGMENT = (flip: boolean) => `
  precision highp sampler2DArray;
  uniform sampler2DArray details;
  uniform sampler2DArray cover;
  uniform sampler2DArray light;
  uniform sampler2D drawn;
  uniform float tiles[${SLOTS}];
  uniform float shown[${SLOTS}];
  uniform vec3 colours[${SLOTS}];
  uniform int first[${MOST_TILES * MOST_TILES}];
  uniform int across;
  uniform int n;
  uniform int look;
  uniform float shade;
  varying vec2 ground;
  varying vec3 facing;
  #include <fog_pars_fragment>
  void main() {
    vec2 g = clamp(ground, vec2(0.), vec2(float(n) * ${TILE.toFixed(1)} - .01));
    ivec2 tile = ivec2(floor(g / ${TILE.toFixed(1)}));
    int t = tile.y * n + tile.x;
    // From the tile's own corner: where its coverage and light are read, and where its detail textures begin.
    vec2 local = g - vec2(tile) * ${TILE.toFixed(1)};
    vec2 uv = local / ${TILE.toFixed(1)};
    vec2 dx = dFdx(ground), dy = dFdy(ground);
    ivec2 piece = min(ivec2(floor(g / ${(PATCH_CELLS * CELL).toFixed(1)})), ivec2(across - 1));
    int bits = int(texelFetch(drawn, piece, 0).r * 255. + .5);
    vec3 c = ${NOTHING};
    for (int s = 0; s < ${SLOTS}; s++) {
      if (((bits >> s) & 1) == 0 || shown[s] < .5) continue;
      vec4 k = texture(cover, vec3(uv, float(t * ${SLOTS} + s)));
      vec3 d = tiles[s] > 0. ? textureGrad(details, vec3(local / tiles[s], float(s)), dx / tiles[s], dy / tiles[s]).rgb : colours[s];
      vec3 own = clamp(d + k.rgb - .5, 0., 1.);
      if (s == first[t]) c = own;
      else if (k.a >= ${(DRAWN_FROM / 255).toFixed(5)}) c = mix(c, own, k.a);
    }
    c *= texture(light, vec3(uv, float(t))).rgb;
    if (shade > .5) c *= .45 + .75 * max(dot(normalize(facing), normalize(vec3(.3, 1., ${flip ? "-.2" : ".2"}))), 0.);
    if (look >= 0) {
      // One slot's coverage in place of the ground: none is dark blue, whole is yellow; red where the game does not
      // draw the slot at all, as the patch's slot grid does not name it.
      float a = texture(cover, vec3(uv, float(t * ${SLOTS} + look))).a;
      vec3 heat = mix(vec3(.05, .07, .28), vec3(1., .86, .2), a);
      c = mix(c * .35, ((bits >> look) & 1) == 1 ? heat : mix(heat, vec3(.6, .08, .08), .65), .85);
    }
    gl_FragColor = vec4(c, 1.);
    #include <fog_fragment>
  }`;

/** The ground of a field whose client has coverage for it. `materials`: the slot grid (side x side), read again by
 *  `regrid`. `flip`: the mesh's z is the game's negated (the server map). */
export function coverGround(textures: GroundTextures, coverage: Coverage, lights: Lights, materials: Uint8Array, side: number, flip: boolean, own: Own): CoverGround {
  const details = detailsOf(textures, own), cover = coverOf(coverage, own), tiles = coverage.n * coverage.n, light = lightOf(lights, tiles, own);
  const textured = details.tiles.map((t) => t > 0);
  let drawn = drawnOf(materials, side, textured);
  const bits = own(new THREE.DataTexture(drawn.all, drawn.across, drawn.across, THREE.RedFormat, THREE.UnsignedByteType));
  bits.unpackAlignment = 1;
  bits.needsUpdate = true;
  const colours = Array.from({ length: SLOTS }, (_, i) => new THREE.Vector3(...slotColor(i).map((c) => c / 255)));
  const firstOf = () => Array.from({ length: MOST_TILES * MOST_TILES }, (_, i) => drawn.first[i] ?? -1);
  const material = new THREE.ShaderMaterial({
    uniforms: {
      ...THREE.UniformsUtils.clone(THREE.UniformsLib.fog),
      details: { value: details.texture }, cover: { value: cover.texture }, light: { value: light.texture }, drawn: { value: bits },
      tiles: { value: details.tiles }, shown: { value: new Array<number>(SLOTS).fill(1) }, colours: { value: colours }, first: { value: firstOf() },
      across: { value: drawn.across }, n: { value: coverage.n }, look: { value: -1 }, shade: { value: 0 },
    },
    fog: true,
    side: THREE.DoubleSide,
    vertexShader: VERTEX(flip),
    fragmentShader: FRAGMENT(flip),
  });
  const u = material.uniforms;
  const ground: CoverGround = {
    material,
    field: { n: coverage.n, side: coverage.side, planes: cover.planes },
    drawn,
    textured,
    sent(indices) {
      if (indices) for (const i of indices) cover.texture.addLayerUpdate(i);
      if (!indices || indices.length) cover.texture.needsUpdate = true;
    },
    take(c) {
      if (c.n !== coverage.n || c.side !== coverage.side) return;
      c.planes.forEach((plane, i) => plane && plane.length === cover.planes[i]?.length && cover.planes[i]!.set(plane));
      cover.texture.clearLayerUpdates(); // every layer is sent, not only the ones a stroke had waiting
      cover.texture.needsUpdate = true;
    },
    regrid() {
      drawn = ground.drawn = drawnOf(materials, side, textured);
      (bits.image.data as Uint8Array).set(drawn.all);
      bits.needsUpdate = true;
      u.first!.value = firstOf();
    },
    slot(slot, picture, tile, later) {
      if (slot < 0 || slot >= SLOTS) return;
      const at = slot * SIDE * SIDE * 4;
      if (picture) details.data.set(stretched(picture.rgba, picture.width, picture.height), at);
      details.tiles[slot] = picture ? tile : 0;
      textured[slot] = picture !== null;
      details.texture.addLayerUpdate(slot);
      details.texture.needsUpdate = true;
      if (!later) ground.regrid();
    },
    look(hidden, shownCover, shade) {
      u.shown!.value = Array.from({ length: SLOTS }, (_, i) => (hidden[i] ? 0 : 1));
      u.look!.value = shownCover ?? -1;
      u.shade!.value = shade ? 1 : 0;
    },
    bakeParts: (lit) => ({ field: ground.field, drawn, details: details.data, detailSide: SIDE, tiles: details.tiles, light: lit ? { side: LIGHT_SIDE, data: light.data } : null }),
  };
  return ground;
}

/** Whether `coverage` and `lights` are those of a field `extent` units a side that this drawing takes. */
export const covers = (coverage: Coverage, extent: number) => coverage.n > 0 && coverage.n <= MOST_TILES && coverage.n * TILE === extent && coverage.side > 0 && coverage.planes.every((p) => !p || p.length === coverage.side * coverage.side * 4) && coverage.planes.some(Boolean);
