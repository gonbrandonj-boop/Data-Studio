// What the 3D picture counts of itself as it draws (MapStage), read by the status bar and the Performance window.

/** How far from the camera the client's grass is drawn, in the game's steps: the key it is kept by for the page and the
 *  Performance window alike, and what it is at first (0: however far, so nothing is left out until it is asked for). */
export const GRASS_FAR_KEPT = "server-maps:grass-far";
export const GRASS_FAR_FIRST = 0;

export interface StageInfo {
  /** The pictures drawn so far. */
  frame: number;
  /** The last picture's draw calls and triangles, summed over its views (three.js's own count). */
  calls: number;
  triangles: number;
  /** How long the page worked on the last picture, in milliseconds: the stage's own work, three.js's, and what follows
   *  each picture (the handles, the minimap). The graphics card's work is not in it. */
  cpu: number;
  /** How long the graphics card took for a picture, in milliseconds: the latest one timed (not every picture is).
   *  Null before the first answer, and where it is not measured (`gpuMeasured`). */
  gpu: number | null;
  gpuMeasured: boolean;
  /** The placed models' instances the main view drew in the last picture, and how many the map draws when all are in
   *  view; null with no client map. */
  shown: number | null;
  instances: number | null;
  /** The textures and the shapes the graphics card holds for this picture (three.js's own count). */
  textures: number;
  geometries: number;
}
