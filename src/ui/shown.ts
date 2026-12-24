// What the window shows. Everything else in src/ui/ goes by it.

import type { Theme } from "../colours.ts";
import { Pane } from "../pane.ts";
import type { Project } from "../project.ts";
import type { Selection } from "../types.ts";
import { $ } from "./dom.ts";

export interface Folder {
  path: string;
  name: string;
  projects: { path: string; name: string; folder: string }[];
  project: string | null;
}
export type Layout = "board" | "schematic" | "both";

export const shown = {
  folder: null as Folder | null,
  /** The file of the project. */
  path: "",
  project: null as Project | null,
  selection: null as Selection | null,
  /** The board from the back. */
  flipped: false,
  layout: (localStorage.getItem("layout") as Layout | null) ?? "both",
  /** Layers that were turned on or off by hand. */
  turned: new Map<string, boolean>(),
  theme: "dark" as Theme,
  /** Why the link that started the app can't be opened. It is still said once the last folder shows. */
  refused: "",
};

export const panes = { board: new Pane($("#board canvas")), schematic: new Pane($("#schematic canvas")) };

export const sheet = () => panes.schematic.doc;
