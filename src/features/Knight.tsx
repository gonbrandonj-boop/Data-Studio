// Welcome's knight, on the record editor's stage. Its meshes and textures are in the pose they were drawn in for the design.
import { useEffect, useState } from "react";
import knight from "../assets/hero/knight.json";
import { ModelViewport, type ViewMesh, type ViewOptions } from "../components/ModelViewport";

const OPTIONS: ViewOptions = { wireframe: false, grid: false, textured: true, doubleSided: true };
const bytes = (base64: string) => Uint8Array.from(atob(base64), (c) => c.charCodeAt(0)).buffer;

async function meshOf(part: (typeof knight.parts)[number], i: number): Promise<ViewMesh> {
  const image = new Image();
  image.src = `data:image/webp;base64,${part.texture}`;
  await image.decode();
  const { width, height } = image;
  const canvas = Object.assign(document.createElement("canvas"), { width, height });
  const paint = canvas.getContext("2d")!;
  paint.drawImage(image, 0, 0);
  return {
    name: `knight ${i}`,
    positions: new Float32Array(bytes(part.p)),
    normals: Float32Array.from(new Int8Array(bytes(part.n)), (x) => x / 127),
    uvs: new Float32Array(bytes(part.u)),
    indices: Uint32Array.from(new Uint16Array(bytes(part.i))),
    texture: { width, height, rgba: paint.getImageData(0, 0, width, height).data, alpha: false },
  };
}

export default function Knight() {
  const [meshes, setMeshes] = useState<ViewMesh[] | null>(null);
  useEffect(() => {
    let live = true;
    Promise.all(knight.parts.map(meshOf)).then((m) => live && setMeshes(m), (e: unknown) => console.warn("the knight did not load", e));
    return () => void (live = false);
  }, []);
  return meshes && <ModelViewport stage zoom={false} turned={-0.5} meshes={meshes} options={OPTIONS} />;
}
