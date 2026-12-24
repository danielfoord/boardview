// Loading a project, also again when its files change.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { chosen, type Link } from "../link.ts";
import { openProject, type Project } from "../project.ts";
import { $, el, log } from "./dom.ts";
import { look, showLayers } from "./layers.ts";
import { showLayout } from "./layout.ts";
import { notice } from "./notice.ts";
import { all, drawDetail, select, showSheet, views } from "./selection.ts";
import { panes, sheet, shown } from "./shown.ts";

function showProject(next: Project, keep: boolean): void {
  if (keep) {
    // A file that can't be read, half saved for one, leaves the drawings as they were.
    if (next.problems.length > shown.project!.problems.length) {
      notice(next.problems.join("\n"));
      return log(`not shown: ${next.problems.join("; ")}`);
    }
  } else {
    views.clear();
    shown.selection = null;
  }
  const { path: open = "" } = (keep && sheet()) || {};
  shown.project = next;
  $("#board .none").hidden = Boolean(next.board);
  $("#schematic .none").hidden = next.sheets.length > 0;
  $("#sheets-head").hidden = next.sheets.length < 2;
  $("#sheets").replaceChildren(
    ...(next.sheets.length < 2 ? [] : next.sheets).map((s) => {
      const b = el("button", { "data-sheet": s.path, title: s.name }, el("span", { class: "name" }, s.title), el("span", { class: "muted" }, s.pageNumber));
      b.style.paddingLeft = `${12 + 12 * s.depth}px`;
      b.addEventListener("click", () => showSheet(s));
      return b;
    }),
  );
  panes.board.show(next.board, keep);
  const same = next.sheets.find((s) => s.path === open);
  showSheet(same ?? next.sheets[0] ?? null, Boolean(same));
  showLayers();
  look();
  drawDetail();
  const count = (n: number, one: string) => `${n.toLocaleString("en-GB")} ${one}${n === 1 ? "" : "s"}`;
  const parts = new Set([...next.sheets, ...(next.board ? [next.board] : [])].flatMap((d) => d.parts.map((p) => p.ref)));
  const nets = next.board?.nets ?? [...new Set(next.sheets.flatMap((s) => s.nets))];
  $("#about").textContent = [next.name, count(parts.size, "part"), count(nets.length, "net"), ...(next.board?.copper.length ? [count(next.board.copper.length, "copper layer")] : []), count(next.sheets.length, "sheet")].join(" · ");
  notice([...next.problems, ...(shown.refused ? [shown.refused] : [])].join("\n"));
  shown.refused = "";
  log(`showing ${$("#about").textContent}${next.problems.length ? ` · problems: ${next.problems.join("; ")}` : ""}`);
}

let turn = 0;

export async function load(next: string, keep = false, link: Link | null = null): Promise<void> {
  const mine = ++turn;
  shown.path = next;
  for (const b of document.querySelectorAll<HTMLElement>("#projects button")) b.toggleAttribute("aria-current", b.dataset.project === next);
  await invoke("open_project", { path: next });
  const read = (file: string) => invoke<ArrayBuffer>("read_file", { path: file });
  const loaded = await openProject(next, read);
  if (mine !== turn) return;
  showProject(loaded, keep && shown.project !== null);
  if (link) follow(link);
}

/** Shows what a link asks for in the project that was loaded for it. */
function follow(link: Link): void {
  const file = link.file.split(/[\\/]/).at(-1)!;
  if (file.endsWith(".kicad_pcb") && shown.layout === "schematic") showLayout("both");
  if (file.endsWith(".kicad_sch")) {
    if (shown.layout === "board") showLayout("both");
    const named = shown.project!.sheets.find((s) => s.name === file);
    if (named) showSheet(named);
  }
  const { selection: wanted, missing } = chosen(link, shown.project!);
  // The sizes of the drawings are known once the page is laid out.
  requestAnimationFrame(() => {
    select(wanted);
    if (missing) notice([...shown.project!.problems, missing].join("\n"));
    log(`opened a link: ${wanted ? all(wanted).map((s) => s.key).join(", ") : "nothing selected"}${missing && `. ${missing}`}`);
  });
}

// KiCad saves several files one after the other.
let saved = 0;

void listen<string>("file-changed", () => {
  clearTimeout(saved);
  saved = window.setTimeout(() => {
    log("a file was saved");
    void load(shown.path, true);
  }, 150);
});
