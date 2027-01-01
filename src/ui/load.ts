// Loading a project, also again when its files change, and putting it on the page.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { readyToSnap } from "../grid.ts";
import { chosen } from "../link.ts";
import { readyToPick } from "../pick.ts";
import { Files, openProject, type Project } from "../project.ts";
import { $, el, log } from "./dom.ts";
import { look, showLayers } from "./layers.ts";
import { showLayout } from "./layout.ts";
import { notice } from "./notice.ts";
import { drawDetail, put, select, showSheet } from "./selection.ts";
import { inTurn, type Offer, page, panes, shown, type Status, type Tab, tabs } from "./shown.ts";
import { showStatus } from "./status.ts";

function about({ name, board, sheets }: Project): string {
  const count = (n: number, one: string) => `${n.toLocaleString("en-GB")} ${one}${n === 1 ? "" : "s"}`;
  const parts = new Set([...sheets, ...(board ? [board] : [])].flatMap((d) => d.parts.map((p) => p.ref)));
  const nets = board?.nets ?? [...new Set(sheets.flatMap((s) => s.nets))];
  return [name, count(parts.size, "part"), count(nets.length, "net"), ...(board?.copper.length ? [count(board.copper.length, "copper layer")] : []), count(sheets.length, "sheet")].join(" · ");
}

/** Shows the project of the tab in front as it was left. It is empty while it loads. */
export function showProject(): void {
  const { project } = shown, board = project?.board ?? null, sheets = project?.sheets ?? [];
  $("#board .none").hidden = !project || board !== null;
  $("#schematic .none").hidden = !project || sheets.length > 0;
  $("#sheets-head").hidden = sheets.length < 2;
  $("#sheets").replaceChildren(
    ...(sheets.length < 2 ? [] : sheets).map((s) => {
      const b = el("button", { "data-sheet": s.path, title: s.name }, el("span", { class: "name" }, s.title), el("span", { class: "muted" }, s.pageNumber));
      b.style.paddingLeft = `${12 + 12 * s.depth}px`;
      b.addEventListener("click", () => {
        if (shown.layout === "parts") showLayout("schematic");
        showSheet(s);
      });
      return b;
    }),
  );
  put(panes.board, board);
  put(panes.schematic, sheets.find((s) => s.path === shown.sheet) ?? sheets[0] ?? null);
  showLayers();
  look();
  drawDetail();
  $("#about").textContent = project ? about(project) : "";
  if (project && shown.link) follow();
  getReady();
}

let idle = 0;
/** Those whose libraries were looked for. */
const searched = new WeakSet<Tab>();
/** Before somebody takes hold of something, when there is nothing else to do. */
function getReady(): void {
  clearTimeout(idle);
  const docs = Object.values(panes).flatMap(({ doc }) => doc ?? []), tasks = docs.flatMap((d) => [() => readyToPick(d), () => readyToSnap(d)]), tab = shown;
  // The first time, reading all of KiCad's libraries takes a few seconds.
  if (docs.length && page.canEdit && !searched.has(tab)) tasks.push(() => void (searched.add(tab), invoke("libraries", { project: tab.path }).catch((e) => log(`error: ${e}`))));
  const next = () => {
    tasks.shift()?.();
    if (tasks.length) idle = window.setTimeout(next, 50);
  };
  idle = window.setTimeout(next, 400);
}

/** A tab that isn't in front is loaded too, and shows it when it is its turn. Changes that aren't saved stay. */
export function load(tab: Tab): Promise<void> {
  const mine = ++tab.turn;
  tab.el.setAttribute("aria-busy", "true");
  return inTurn(tab, () => read(tab, mine));
}

async function read(tab: Tab, mine: number): Promise<void> {
  if (mine !== tab.turn) return;
  const before = tab.mine ?? tab.project;
  await invoke("open_project", { path: tab.path });
  const files = new Files((path) => invoke<ArrayBuffer>("read_file", { project: tab.path, path }));
  const next = await openProject(tab.path, files);
  if (mine !== tab.turn) return;
  tab.el.removeAttribute("aria-busy");
  const problems = next.problems.join("; ");
  if (before && next.problems.length > before.problems.length) {
    // A file that can't be read, half saved for one, leaves the drawings as they were. They no longer go with the files.
    tab.files = null;
    tab.project = before;
    notice(next.problems.join("\n"), tab);
    log(`not shown: ${problems}`);
  } else {
    // What was said while it loaded, such as why a link can't be opened, is still said.
    notice([...next.problems, ...(!before && tab.notice ? [tab.notice] : [])].join("\n"), tab);
    tab.project = next;
    tab.files = files;
    log(`${tab === shown ? "showing" : "loaded behind another tab:"} ${about(next)}${problems && ` · problems: ${problems}`}`);
  }
  tab.mine = null;
  tab.status = await invoke<Status>("edit_status", { project: tab.path });
  if (tab.offer !== false && tab.files) tab.offer = await invoke<Offer | null>("unsaved_before", { project: tab.path });
  showStatus(tab);
  if (tab === shown) showProject();
}

/** Shows what a link asks for in the project that was loaded for it. */
function follow(): void {
  const link = shown.link!, tab = shown, project = shown.project!, file = link.file.split(/[\\/]/).at(-1)!;
  shown.link = null;
  if (shown.layout === "parts" || (file.endsWith(".kicad_pcb") && shown.layout === "schematic")) showLayout("both");
  if (file.endsWith(".kicad_sch")) {
    if (shown.layout === "board") showLayout("both");
    const named = project.sheets.find((s) => s.name === file);
    if (named) showSheet(named);
  }
  const { selection: wanted, missing } = chosen(link, project);
  // The sizes of the drawings are known once the page is laid out.
  requestAnimationFrame(() => {
    if (tab !== shown) return;
    select(wanted);
    if (missing) notice([...project.problems, missing].join("\n"));
    log(`opened a link: ${wanted.map((s) => s.key).join(", ") || "nothing selected"}${missing && `. ${missing}`}`);
  });
}

// KiCad saves several files one after the other.
const saved = new Map<string, number>();

void listen<string>("project-changed", ({ payload: path }) => {
  clearTimeout(saved.get(path));
  saved.set(path, window.setTimeout(() => {
    saved.delete(path);
    const tab = tabs.find((t) => t.path === path);
    if (!tab) return;
    log("a file was saved");
    void load(tab);
  }, 150));
});
