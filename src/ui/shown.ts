// What the window shows, and the tabs. Everything else in src/ui/ goes by it.

import type { Theme } from "../colours.ts";
import type { Link } from "../link.ts";
import { Pane } from "../pane.ts";
import type { Project } from "../project.ts";
import type { View } from "../scene.ts";
import type { Selection } from "../types.ts";
import { $, el } from "./dom.ts";

export interface Folder {
  path: string;
  name: string;
  projects: { path: string; name: string; folder: string }[];
  project: string | null;
}
export type Layout = "board" | "schematic" | "both";

/** A new tab starts with those in use. */
interface Settings {
  /** The board from the back. */
  flipped: boolean;
  layout: Layout;
  /** Layers that were turned on or off by hand. */
  turned: Map<string, boolean>;
}

/** An open project. All of this stays with it while another tab is in front. */
export interface Tab extends Settings {
  folder: Folder | null;
  /** The file of the project. */
  path: string;
  /** Once it is loaded. */
  project: Project | null;
  /** To follow once it is loaded. */
  link: Link | null;
  selection: Selection | null;
  /** Where the board and each sheet were left, by their paths. */
  views: Map<string, View>;
  /** The path of the sheet that shows. */
  sheet: string;
  /** What went wrong, until the user closes it. */
  notice: string;
  /** Counts how often it was loaded: only the last one counts. */
  turn: number;
  /** What is in the row of tabs. */
  el: HTMLElement;
}

export const newTab = (folder: Folder | null, path: string, { flipped, layout, turned }: Settings): Tab => ({
  folder, path, flipped, layout, turned: new Map(turned),
  project: null, link: null, selection: null, views: new Map(), sheet: "", notice: "", turn: 0, el: el("div", { class: "tab", role: "tab" }),
});

/** In the order of the row. */
export const tabs: Tab[] = [];

/** The tab in front. Without any it is an empty one that isn't among them. */
export let shown = newTab(null, "", { flipped: false, layout: (localStorage.getItem("layout") as Layout | null) ?? "both", turned: new Map() });
export const bringToFront = (tab: Tab): void => void (shown = tab);

export const page = { theme: "dark" as Theme };

export const panes = { board: new Pane($("#board canvas")), schematic: new Pane($("#schematic canvas")) };

export const sheet = () => panes.schematic.doc;
