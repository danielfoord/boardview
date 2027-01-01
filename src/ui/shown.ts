// What the window shows, and the tabs. Everything else in src/ui/ goes by it.

import type { Theme } from "../colours.ts";
import { type Group, groupOf } from "../kinds.ts";
import type { Link } from "../link.ts";
import { Pane } from "../pane.ts";
import type { Files, Project } from "../project.ts";
import type { View } from "../scene.ts";
import type { Piece, Selection } from "../types.ts";
import { $, el } from "./dom.ts";

export interface Folder {
  path: string;
  name: string;
  projects: { path: string; name: string; folder: string }[];
  project: string | null;
}
/** The drawings, or the table of all parts. */
export type Layout = "board" | "schematic" | "both" | "parts";

/** As Rust says it: the names of the changes to undo and redo, and the files that aren't saved. */
export interface Status {
  undo: string | null;
  redo: string | null;
  unsaved: string[];
  /** Those of them that another program has changed meanwhile. */
  changed: string[];
  /** The boards with zones whose copper no longer fits what is around it. */
  unfilled: string[];
}

/** Changes that BoardView couldn't save before it ended. */
export interface Offer {
  /** Where they are kept. */
  record: string;
  /** In milliseconds since 1970. */
  when: number;
  names: string[];
  /** The files that have changed since. */
  changed: string[];
}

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
  /** The project with the user's changes, while `project` is the one on the disk to compare it with. */
  mine: Project | null;
  /** What it was drawn from. None while a file can't be read. */
  files: Files | null;
  status: Status;
  /** Until the user has said what to do with them. False if that is "not now". */
  offer: Offer | null | false;
  /** Loading and edits, one after the other. */
  work: Promise<void>;
  /** To follow once it is loaded. */
  link: Link | null;
  selection: Selection;
  /** The drawing it was selected in. None for what was searched for. */
  selectedIn: Pane | null;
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
  project: null, mine: null, files: null, status: { undo: null, redo: null, unsaved: [], changed: [], unfilled: [] }, offer: null, work: Promise.resolve(), link: null, selection: [], selectedIn: null, views: new Map(), sheet: "", notice: "", turn: 0, el: el("div", { class: "tab", role: "tab" }),
});

/** In the order of the row. */
export const tabs: Tab[] = [];

/** The tab in front. Without any it is an empty one that isn't among them. */
export let shown = newTab(null, "", { flipped: false, layout: (localStorage.getItem("layout") as Layout | null) ?? "both", turned: new Map() });
export const bringToFront = (tab: Tab): void => void (shown = tab);

export const page = {
  theme: "dark" as Theme,
  canEdit: true,
  /** What is passed over when something is selected. */
  passed: new Set<Group>(),
};
export const canSelect = (p: Piece) => !page.canEdit || !(page.passed.has(groupOf(p)) || (p.locked && page.passed.has("locked")));

export const nameOf = ({ folder, path }: Tab) => folder?.projects.find((p) => p.path === path)?.name ?? "";

/** Does it once everything before has ended, well or not. */
export function inTurn(tab: Tab, work: () => Promise<void>): Promise<void> {
  const done = tab.work.then(work);
  tab.work = done.catch(() => {});
  return done;
}

export const panes = { board: new Pane($("#board canvas")), schematic: new Pane($("#schematic canvas")) };

export const sheet = () => panes.schematic.doc;
