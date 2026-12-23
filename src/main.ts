import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { layerColour, type Theme } from "./colours.ts";
import { Pane } from "./pane.ts";
import { at, blockAt } from "./pick.ts";
import { openProject, type Project } from "./project.ts";
import { search } from "./search.ts";
import type { View } from "./scene.ts";
import { themeButton } from "./theme.ts";
import type { Box, Doc, Item, Part, Selection } from "./types.ts";
import { offerUpdates } from "./updates.ts";

interface Folder {
  path: string;
  name: string;
  projects: { path: string; name: string; folder: string }[];
  project: string | null;
}
type Layout = "board" | "schematic" | "both";

const $ = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const log = (message: string) => void invoke("log", { message });
addEventListener("error", (e) => log(`error: ${e.message}`));
addEventListener("unhandledrejection", (e) => log(`error: ${e.reason}`));

/** Text is only ever set as text: it comes out of files. */
function el(tag: string, set: Record<string, string> = {}, ...inside: (Node | string)[]): HTMLElement {
  const e = document.createElement(tag);
  for (const [name, value] of Object.entries(set)) e.setAttribute(name, value);
  e.append(...inside);
  return e;
}

const panes = { board: new Pane($("#board canvas")), schematic: new Pane($("#schematic canvas")) };
let folder: Folder | null = null;
let path = "";
let project: Project | null = null;
let selection: Selection | null = null;
let flipped = false;
let layout = (localStorage.getItem("layout") as Layout | null) ?? "both";
/** Layers that were turned on or off by hand. */
const turned = new Map<string, boolean>();
/** Where each sheet was left. */
const views = new Map<string, View>();
let theme: Theme = "dark";

// ---------------------------------------------------------------- layers

const usually = (layer: string) => {
  if (/\.SilkS$/.test(layer)) return layer.startsWith(flipped ? "B." : "F.");
  return !/Mask|Paste|Fab|CrtYd|Adhes|User|Margin/.test(layer);
};
const isOn = (layer: string) => turned.get(layer) ?? usually(layer);
const LAST = ["Pads", "Vias", "Zones", "References"];
/** Copper from front to back, what is on the copper, and the rest. */
function layersOf(board: Doc): string[] {
  const has = new Set(board.layers), others = board.layers.filter((l) => !board.copper.includes(l) && !LAST.includes(l));
  return [...board.copper, ...LAST.filter((l) => has.has(l) || l === "Zones" || l === "References"), ...others.sort((a, b) => Number(usually(b)) - Number(usually(a)) || a.localeCompare(b))];
}

function showLayers(): void {
  const board = layout === "schematic" ? null : project?.board;
  $("#layers-head").hidden = !board;
  $("#layers").replaceChildren(
    ...(board ? layersOf(board) : []).map((layer) => {
      const box = el("input", { type: "checkbox" }) as HTMLInputElement, swatch = el("i");
      box.checked = isOn(layer);
      box.addEventListener("change", () => {
        turned.set(layer, box.checked);
        look();
      });
      if (layer === "Zones" || layer === "References") swatch.style.visibility = "hidden";
      else swatch.style.background = layerColour(layer, theme);
      return el("label", {}, box, swatch, el("span", { class: "name" }, board!.names?.[layer] ?? layer));
    }),
  );
}

/** Has both drawings follow the settings. */
function look(): void {
  const board = project?.board;
  const hidden = new Set(board ? layersOf(board).filter((l) => !isOn(l)) : []);
  panes.board.set({ hidden, selection, theme });
  panes.schematic.set({ hidden: new Set(), selection, theme });
}

// ------------------------------------------------------------- selection

const sheet = () => panes.schematic.doc;
const has = (doc: Doc, s: Selection) => (s.type === "net" ? doc.nets.includes(s.key) : s.type === "ref" ? doc.parts.some((p) => p.ref === s.key) : false);

function boxOf(doc: Doc, s: Selection): Box | null {
  const boxes: Box[] = s.type === "ref" ? doc.parts.filter((p) => p.ref === s.key) : [];
  if (s.type === "net")
    for (const i of doc.items as Item[]) {
      if (i.net !== s.key || i.zone) continue;
      for (const [x, y] of i.points ?? [[i.x, i.y]]) boxes.push({ x: x!, y: y!, w: 0, h: 0 });
    }
  if (!boxes.length) return null;
  const edge = (pick: (b: Box) => number, most: 1 | -1) => boxes.reduce((v, b) => (pick(b) * most > v * most ? pick(b) : v), -Infinity * most);
  const left = edge((b) => b.x - b.w / 2, -1), right = edge((b) => b.x + b.w / 2, 1), top = edge((b) => b.y - b.h / 2, -1), bottom = edge((b) => b.y + b.h / 2, 1);
  return { x: (left + right) / 2, y: (top + bottom) / 2, w: Math.max(right - left, 1), h: Math.max(bottom - top, 1) };
}

/** `from` is the drawing that was clicked. The others move to where it is. */
function select(next: Selection | null, from?: Pane): void {
  selection = next;
  if (next && next.type !== "sheet") {
    if (from !== panes.schematic && !(sheet() && has(sheet()!, next))) {
      const other = project?.sheets.find((s) => has(s, next));
      if (other) showSheet(other);
    }
    for (const pane of Object.values(panes)) {
      const box = pane !== from && pane.doc && boxOf(pane.doc, next);
      if (box) pane.reveal(box);
    }
  }
  look();
  showDetail();
}

for (const pane of Object.values(panes)) {
  let last: { x: number; y: number } | null = null;
  pane.onClick = (q, tolerance, double) => {
    const doc = pane.doc!;
    if (double) {
      const target = blockAt(doc, q)?.target, inside = project?.sheets.find((s) => s.path === target);
      if (inside) showSheet(inside);
      return;
    }
    const found = at(doc, q, new Set(pane === panes.board ? layersOf(doc).filter((l) => !isOn(l)) : []), tolerance, flipped);
    const again = last && Math.hypot(last.x - q[0], last.y - q[1]) < tolerance;
    const now = again ? found.findIndex((f) => f.type === selection?.type && f.key === selection.key) : -1;
    last = { x: q[0], y: q[1] };
    select(found[(now + 1) % found.length] ?? null, pane);
  };
  pane.onMove = (q) => {
    $("#point").textContent = q ? `${q[0].toFixed(2)}, ${q[1].toFixed(2)} mm` : "";
  };
}

function showDetail(): void {
  const side = $("#detail");
  side.hidden = !selection;
  if (!selection || !project) return;
  const { type, key } = selection;
  const close = el("button", { class: "icon", title: "Close (Esc)", "aria-label": "Close" });
  close.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  close.addEventListener("click", () => select(null));
  const head = (title: string, about: string) => el("header", {}, el("div", { class: "grow" }, el("h2", {}, title), el("div", { class: "muted" }, about)), close);
  const facts = (list: [string, string | undefined][]) => el("dl", { class: "facts" }, ...list.filter(([, v]) => v).flatMap(([k, v]) => [el("dt", {}, k), el("dd", {}, v!)]));
  const link = (to: Selection, text = to.key) => {
    const b = el("button", { class: "link" }, text);
    b.addEventListener("click", () => select(to));
    return b;
  };
  const byNumber = new Intl.Collator("en", { numeric: true }).compare;

  if (type === "sheet") {
    const block = sheet()?.blocks?.find((b) => b.uuid === key), inside = project.sheets.find((s) => s.path === block?.target);
    const go = el("button", {}, "Open Sheet");
    go.addEventListener("click", () => inside && showSheet(inside));
    side.replaceChildren(head(block?.title ?? "", "Sheet"), facts([["File", block?.file], ["Page", inside?.pageNumber]]), el("div", { class: "pins" }, ...(inside ? [go] : [])));
    return;
  }
  const docs = [...project.sheets, ...(project.board ? [project.board] : [])];
  if (type === "net") {
    const ends = new Map<string, Selection>();
    for (const d of docs) for (const p of d.parts) for (const pad of p.pads) if (pad.net === key && pad.num) ends.set(`${p.ref} ${pad.num}`, { type: "ref", key: p.ref });
    const list = [...ends].sort((a, b) => byNumber(a[0], b[0])).map(([end, to]) => el("li", {}, el("span", {}, end.slice(to.key.length + 1)), link(to)));
    side.replaceChildren(head(key, "Net"), el("h3", { class: "head" }, `${list.length} ${list.length === 1 ? "pin" : "pins"}`), el("ul", { class: "pins" }, ...list));
    return;
  }
  const mine = (d: Doc) => d.parts.filter((p) => p.ref === key);
  const drawn = project.sheets.flatMap(mine), placed = project.board ? mine(project.board) : [];
  const part: Part = drawn[0] ?? placed[0]!;
  if (!part) return side.replaceChildren(head(key, "No longer there"));
  const fields = new Map<string, string>();
  for (const p of [...drawn, ...placed]) for (const [k, v] of p.properties) if (!["Reference", "Value", "Footprint"].includes(k) && !fields.has(k)) fields.set(k, v);
  const pins = new Map<string, string>();
  for (const p of [...drawn, ...placed]) for (const pad of p.pads) if (pad.num && !pins.get(pad.num)) pins.set(pad.num, pad.net ?? "");
  const on = [...new Set(project.sheets.filter((s) => mine(s).length).map((s) => s.title))].join(", ");
  side.replaceChildren(
    head(key, part.value ?? ""),
    facts([
      ["Footprint", placed[0]?.footprint ?? part.footprint],
      ["Board", placed.length ? (placed[0]!.side === "B.Cu" ? "Back" : "Front") : project.board ? "Not on the board" : undefined],
      ["Sheet", drawn.length ? on : project.sheets.length ? "Not in the schematic" : undefined],
      ...fields,
    ]),
    el("h3", { class: "head" }, "Pins"),
    el("ul", { class: "pins" }, ...[...pins].sort((a, b) => byNumber(a[0], b[0])).map(([n, net]) => el("li", {}, el("span", {}, n), net ? link({ type: "net", key: net }) : el("span", { class: "muted" }, "–")))),
  );
}

// -------------------------------------------------------- what is shown

function showSheet(next: Doc | null, keep = false): void {
  const pane = panes.schematic, before = pane.doc;
  if (before && !keep) {
    if (pane.isFitted) views.delete(before.path);
    else views.set(before.path, pane.view);
  }
  if (!keep && selection?.type === "sheet") select(null);
  pane.show(next, keep);
  const view = next && !keep && views.get(next.path);
  if (view) pane.restore(view);
  for (const b of document.querySelectorAll<HTMLElement>("#sheets button")) b.toggleAttribute("aria-current", b.dataset.sheet === next?.path);
}

function showLayout(next: Layout): void {
  layout = next;
  localStorage.setItem("layout", layout);
  for (const b of document.querySelectorAll<HTMLElement>("[data-layout]")) b.setAttribute("aria-pressed", String(b.dataset.layout === layout));
  $("#board").hidden = layout === "schematic";
  $("#schematic").hidden = layout === "board";
  $("#split").hidden = layout !== "both";
  $("#sides").hidden = layout === "schematic";
  showLayers();
}

function flip(back: boolean): void {
  flipped = back;
  for (const b of document.querySelectorAll<HTMLElement>("[data-side]")) b.setAttribute("aria-pressed", String((b.dataset.side === "back") === back));
  panes.board.flip(back);
  showLayers();
  look();
}

function showProject(next: Project, keep: boolean): void {
  if (keep) {
    // A file that can't be read, half saved for one, leaves the drawings as they were.
    if (next.problems.length > project!.problems.length) {
      notice(next.problems.join("\n"));
      return log(`not shown: ${next.problems.join("; ")}`);
    }
  } else {
    views.clear();
    selection = null;
  }
  const { path: open = "" } = (keep && sheet()) || {};
  project = next;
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
  showDetail();
  const count = (n: number, one: string) => `${n.toLocaleString("en-GB")} ${one}${n === 1 ? "" : "s"}`;
  const parts = new Set([...next.sheets, ...(next.board ? [next.board] : [])].flatMap((d) => d.parts.map((p) => p.ref)));
  const nets = next.board?.nets ?? [...new Set(next.sheets.flatMap((s) => s.nets))];
  $("#about").textContent = [next.name, count(parts.size, "part"), count(nets.length, "net"), ...(next.board?.copper.length ? [count(next.board.copper.length, "copper layer")] : []), count(next.sheets.length, "sheet")].join(" · ");
  notice(next.problems.join("\n"));
  log(`showing ${$("#about").textContent}${next.problems.length ? ` · problems: ${next.problems.join("; ")}` : ""}`);
}

function notice(text: string): void {
  $("#notice").hidden = !text;
  $("#notice span").textContent = text;
}
$("#notice button").addEventListener("click", () => notice(""));

let turn = 0;
async function load(next: string, keep = false): Promise<void> {
  const mine = ++turn;
  path = next;
  for (const b of document.querySelectorAll<HTMLElement>("#projects button")) b.toggleAttribute("aria-current", b.dataset.project === next);
  await invoke("open_project", { path: next });
  const read = (file: string) => invoke<ArrayBuffer>("read_file", { path: file });
  const loaded = await openProject(next, read);
  if (mine === turn) showProject(loaded, keep && project !== null);
}

function showFolder(next: Folder | null, keep = false): void {
  folder = next;
  const some = Boolean(next?.projects.length);
  $("#nav").hidden = !some;
  $("#empty").hidden = some;
  $("#empty p").textContent = next ? `There are no KiCad projects in ${next.name}.` : "Open a folder with KiCad projects to see their boards and schematics.";
  void getCurrentWindow().setTitle(next ? `${next.name} — BoardView` : "BoardView");
  $("#projects").replaceChildren(
    ...(next?.projects ?? []).map((p) => {
      const b = el("button", { "data-project": p.path, title: p.folder ? `${p.folder}/${p.name}` : p.name }, el("span", { class: "name" }, p.name));
      b.addEventListener("click", () => p.path !== path && void load(p.path));
      return b;
    }),
  );
  if (!next?.project) {
    project = null;
    path = "";
    select(null);
    notice("");
    $("#about").textContent = "";
    for (const pane of Object.values(panes)) pane.show(null);
    if (next) log(`showing no projects in ${next.name}`);
    return;
  }
  void load(next.project, keep && next.project === path);
}

async function openFolder(from: string): Promise<void> {
  try {
    showFolder(await invoke<Folder>("open_folder", { path: from }), from === folder?.path);
  } catch (e) {
    notice(String(e));
  }
}
async function choose(): Promise<void> {
  const chosen = await open({ directory: true, title: "Open a folder with KiCad projects", ...(folder && { defaultPath: folder.path }) });
  if (chosen) await openFolder(chosen);
}

// ---------------------------------------------------------------- search

const field = $<HTMLInputElement>("#search"), results = $("#results");
let found: ReturnType<typeof search> = [], marked = 0;
function mark(n: number): void {
  marked = Math.max(0, Math.min(found.length - 1, n));
  [...results.children].forEach((li, i) => li.setAttribute("aria-selected", String(i === marked)));
  const now = results.children[marked];
  if (now?.id) field.setAttribute("aria-activedescendant", now.id);
  now?.scrollIntoView({ block: "nearest" });
}
function find(): void {
  found = project ? search(field.value, project.board, project.sheets) : [];
  results.hidden = !field.value.trim();
  field.setAttribute("aria-expanded", String(!results.hidden));
  results.replaceChildren(
    ...(found.length ? found.map((f, i) => {
      const li = el("li", { role: "option", id: `found-${i}` }, el("span", { class: "name" }, f.name), el("span", { class: "muted name" }, f.about));
      // Before the field loses the focus, which closes the list.
      li.addEventListener("pointerdown", (e) => {
        e.preventDefault();
        take(i);
      });
      return li;
    }) : [el("li", { class: "muted" }, "Nothing found")]),
  );
  mark(0);
}
function closeResults(): void {
  results.hidden = true;
  field.setAttribute("aria-expanded", "false");
}
function take(n: number): void {
  const f = found[n];
  if (!f) return;
  closeResults();
  field.blur();
  select(f.of);
}
field.addEventListener("input", find);
field.addEventListener("focus", () => {
  field.select();
  if (field.value.trim()) find();
});
field.addEventListener("blur", closeResults);
field.addEventListener("keydown", (e) => {
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    mark(marked + (e.key === "ArrowDown" ? 1 : -1));
  } else if (e.key === "Enter") take(marked);
  else if (e.key === "Escape") {
    e.stopPropagation();
    field.value = "";
    field.blur();
  }
});

// -------------------------------------------------------------- commands

let used: Pane = panes.board;
for (const pane of Object.values(panes)) $(pane === panes.board ? "#board" : "#schematic").addEventListener("pointerdown", () => (used = pane));
/** The drawing that was used last, if it shows. */
const current = () => (layout === "both" ? used : panes[layout]);

const setTheme = themeButton($("#theme"), () => {
  theme = document.documentElement.dataset.theme === "light" ? "light" : "dark";
  showLayers();
  look();
});
const checkForUpdates = offerUpdates("BoardView", $(".finder"));
const commands: Record<string, () => void> = {
  updates: () => void checkForUpdates(),
  open: () => void choose(),
  reload: () => folder && void openFolder(folder.path),
  find: () => field.focus(),
  "show-board": () => showLayout("board"),
  "show-schematic": () => showLayout("schematic"),
  "show-both": () => showLayout("both"),
  "zoom-in": () => current().zoom(1.4),
  "zoom-out": () => current().zoom(1 / 1.4),
  fit: () => Object.values(panes).forEach((p) => p.fit()),
  flip: () => flip(!flipped),
  "theme-system": () => setTheme("system"),
  "theme-light": () => setTheme("light"),
  "theme-dark": () => setTheme("dark"),
};
void listen<string>("menu", ({ payload }) => commands[payload]?.());
$("#open").addEventListener("click", () => commands.open!());
$("#empty button").addEventListener("click", () => commands.open!());
$("#fit").addEventListener("click", () => commands.fit!());
for (const b of document.querySelectorAll<HTMLElement>("[data-layout]")) b.addEventListener("click", () => showLayout(b.dataset.layout as Layout));
for (const b of document.querySelectorAll<HTMLElement>("[data-side]")) b.addEventListener("click", () => flip(b.dataset.side === "back"));
// On macOS the menu has these.
const KEYS: Record<string, string> = { o: "open", r: "reload", f: "find", 1: "show-board", 2: "show-schematic", 3: "show-both", "=": "zoom-in", "+": "zoom-in", "-": "zoom-out", 0: "fit" };
const mac = navigator.platform.startsWith("Mac");
$("#updates").hidden = mac;
$("#updates").addEventListener("click", () => commands.updates!());
addEventListener("keydown", (e) => {
  if (e.key === "Escape") select(null);
  if (mac || !e.ctrlKey || e.altKey) return;
  const command = e.shiftKey && e.key.toLowerCase() === "f" ? "flip" : KEYS[e.key.toLowerCase()];
  if (!command) return;
  e.preventDefault();
  commands[command]!();
});
if (!mac) for (const e of document.querySelectorAll<HTMLElement>("[title*='⌘']")) e.title = e.title.replace("⇧⌘", "Ctrl+Shift+").replace("⌘", "Ctrl+");

$("#split").addEventListener("pointerdown", (e) => {
  const split = e.currentTarget as HTMLElement, main = $("#main").getBoundingClientRect();
  split.setPointerCapture(e.pointerId);
  const drag = (e: PointerEvent) => {
    const part = Math.max(0.15, Math.min(0.85, (e.clientX - main.left) / main.width));
    $("#board").style.flexGrow = String(part);
    $("#schematic").style.flexGrow = String(1 - part);
  };
  split.addEventListener("pointermove", drag);
  split.addEventListener("lostpointercapture", () => split.removeEventListener("pointermove", drag), { once: true });
});

// KiCad saves several files one after the other.
let saved = 0;
void listen<string>("file-changed", () => {
  clearTimeout(saved);
  saved = window.setTimeout(() => {
    log("a file was saved");
    void load(path, true);
  }, 150);
});

showLayout(layout);
flip(false);
void invoke<Folder | null>("first_folder").then(showFolder, (e) => {
  showFolder(null);
  notice(String(e));
});
