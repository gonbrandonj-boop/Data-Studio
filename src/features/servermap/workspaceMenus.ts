// The world editor's menus over a server map's 3D page: every item is one of the page's own actions, with the reason
// beside it when it cannot be run now. The page gives the actions; this only orders them.

import type { Command, Menu } from "../workspace/MenuBar";

/** An action of the page: `why` says why it cannot be run now, `on` that it is a switch and how it stands. */
export interface Act { name: string; run: () => void; keys?: string; on?: boolean; why?: string | null }
/** A group of actions, or none when the map has no such thing. */
type Group = readonly (Act | null | false | undefined)[];

export interface MapActs {
  file: Group;
  edit: Group;
  view: Group;
  /** How the edited view is seen and moved in. */
  camera: Group;
  /** What is shown in the map: one switch a kind. */
  layers: Group;
  tools: Group;
  /** The tools that open a window. */
  windows: Group;
  world: Group;
  build: Group;
  /** The Window menu, the workspace's own. */
  window: readonly (Command | null)[];
  help: Group;
}

const items = (menu: string, ...groups: Group[]): (Command | null)[] => {
  const out: (Command | null)[] = [];
  groups.forEach((g, n) => {
    const acts = g.filter((a): a is Act => !!a);
    if (acts.length && out.length) out.push(null);
    acts.forEach((a, i) => out.push({ ...a, id: `${menu}:${n}:${i}:${a.name}` }));
  });
  return out;
};

export const mapMenus = (a: MapActs): Menu[] => [
  { name: "File", items: items("file", a.file) },
  { name: "Edit", items: items("edit", a.edit) },
  { name: "View", items: items("view", a.view, a.camera, a.layers) },
  { name: "Tools", items: items("tools", a.tools, a.windows) },
  { name: "World", items: items("world", a.world) },
  { name: "Build", items: items("build", a.build) },
  { name: "Window", items: [...a.window] },
  { name: "Help", items: items("help", a.help) },
];
