// The paper, the title block and the drawing sheet of what shows.

import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { pageChanges, type Paper, PAPERS, TITLE } from "../sheets.ts";
import { amount, parseLength } from "../units.ts";
import { dialogOpen } from "./ask.ts";
import { $, el } from "./dom.ts";
import { change } from "./edit.ts";
import { current } from "./layout.ts";
import { notice } from "./notice.ts";
import { button } from "./props.ts";
import { page, shown } from "./shown.ts";

/** As sheets.rs has it. */
interface About {
  paper: Paper;
  title: [field: string, text: string][];
  drawing: string;
  drawings: string[];
}
const OWN = "User", FILE = "\u0000file";

const choose = (label: string, options: [value: string, name: string][], value: string): HTMLSelectElement =>
  Object.assign(el("select", { "aria-label": label }, ...options.map(([v, name]) => el("option", { value: v }, name))) as HTMLSelectElement, { value });
const field = (label: string, value: string): HTMLInputElement => Object.assign(el("input", { "aria-label": label, autocomplete: "off", spellcheck: "false" }) as HTMLInputElement, { value });
/** As it is written on most drawings, and sorted by. */
const today = () => {
  const now = new Date();
  return [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
};

export async function openPage(): Promise<void> {
  const tab = shown, doc = current().doc;
  if (dialogOpen() || !page.canEdit || !doc || shown.layout === "parts") return;
  let about: About;
  try {
    about = await invoke<About>("page_settings", { project: tab.path, file: doc.file });
  } catch (e) {
    return notice(String(e), tab);
  }
  if (tab !== shown || dialogOpen()) return;
  const others = doc.schematic ? [...new Set(tab.project!.sheets.map((s) => s.file))].filter((f) => f !== doc.file) : [];
  const { paper } = about, before = { paper, title: Object.fromEntries(about.title) };
  const box = el("dialog", { class: "dialog page", "aria-labelledby": "page-title" }) as HTMLDialogElement, form = el("form"), rows = el("div", { class: "rows" }), why = el("p", { class: "why", role: "alert" });
  const everywhere = new Map<string, HTMLInputElement>();
  const row = (id: string, label: string, ...inside: HTMLElement[]) => {
    const all = el("input", { type: "checkbox", "aria-label": `${label} on all sheets`, title: "The same on all sheets" }) as HTMLInputElement;
    if (others.length && id) everywhere.set(id, all);
    return [el("span", {}, label), el("span", { class: "cell" }, ...inside), ...(others.length ? [id ? all : el("span")] : [])];
  };
  rows.classList.toggle("everywhere", others.length > 0);

  const names = choose("Paper", [...PAPERS.map(([name, size]) => [name, `${name}, ${size}`] as [string, string]), [OWN, "Its own size"]], paper.size ? OWN : paper.name);
  const way = choose("Direction", [["", "Landscape"], ["portrait", "Portrait"]], paper.portrait ? "portrait" : "");
  const size = [0, 1].map((n) => field(n ? "Height" : "Width", paper.size ? amount(paper.size[n]!, "mm").replace(/\.?0+$/, "") : ["297", "210"][n]!));
  const own = el("span", { class: "cell own" }, size[0]!, "×", size[1]!, el("span", { class: "muted" }, "mm"));
  const show = () => void ((own.hidden = names.value !== OWN), (way.hidden = names.value === OWN));
  names.addEventListener("change", show);

  const title = new Map(TITLE.map(([id, name]) => [id, field(name, before.title[id] ?? "")]));
  // Those that are in use, and one to go on with.
  const last = Math.max(1, ...Object.keys(before.title).map(Number).filter(Boolean)) + 1;
  const comments = TITLE.slice(4), more = button("More Comments", { class: "link" }, () => {
    more.remove();
    for (const r of hidden) r.hidden = false;
  });
  const hidden: HTMLElement[] = [];
  const now = button("Today", { class: "small" }, () => void (title.get("date")!.value = today()));
  rows.append(
    ...(others.length ? [el("span"), el("span"), el("span", { class: "muted", title: "What is ticked gets the same on all sheets" }, "All sheets")] : []),
    ...row("paper", "Paper", names, way, own),
    ...TITLE.slice(0, 4).flatMap(([id, name]) => row(id, name, title.get(id)!, ...(id === "date" ? [now] : []))),
    ...comments.flatMap(([id, name]) => {
      const cells = row(id, name, title.get(id)!);
      if (Number(id) > last) for (const c of cells) hidden.push(c), (c.hidden = true);
      return cells;
    }),
  );
  if (hidden.length) rows.append(el("span"), el("span", { class: "cell" }, more), ...(others.length ? [el("span")] : []));

  const listed = [...new Set([...about.drawings, ...(about.drawing ? [about.drawing] : [])])];
  let chosen = about.drawing;
  const drawing = choose("Drawing sheet", [["", "KiCad's own"], ...listed.map((d) => [d, d] as [string, string]), [FILE, "A file…"]], about.drawing);
  drawing.addEventListener("change", async () => {
    if (drawing.value !== FILE) return void (chosen = drawing.value);
    const file = await open({ title: "A drawing sheet (.kicad_wks)", defaultPath: tab.path.replace(/[\\/][^\\/]*$/, ""), filters: [{ name: "Drawing sheets", extensions: ["kicad_wks"] }] });
    if (file) {
      const name = file.replace(/^.*[\\/]/, "");
      chosen = file;
      drawing.querySelector("option[data-new]")?.remove();
      drawing.lastElementChild!.before(el("option", { value: file, "data-new": "" }, name));
    }
    drawing.value = chosen;
  });
  rows.append(...row("", "Drawing sheet", drawing));
  drawing.title = "The border and the title block, for the whole project. A file from elsewhere is copied into the project.";

  form.append(rows, why, el("div", { class: "actions" }, button("Cancel", {}, () => box.close()), el("button", { class: "primary" }, "Change")));
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const length = size.map((s) => parseLength(s.value, "mm"));
    if (names.value === OWN && length.some((l) => l === null)) return void (why.textContent = "The paper needs a width and a height.");
    const wanted: Paper = names.value === OWN ? { name: OWN, portrait: false, size: length as [number, number] } : { name: names.value, portrait: way.value !== "", size: null };
    const texts = Object.fromEntries([...title].map(([id, input]) => [id, input.value.trim()]));
    const pages = pageChanges(doc.file, others, before, { paper: wanted, title: texts }, new Set([...everywhere].filter(([, box]) => box.checked).map(([id]) => id)));
    why.textContent = pages.length || chosen !== about.drawing ? await change(tab, "set_pages", { pages, drawing: chosen === about.drawing ? null : chosen }) : "";
    if (!why.textContent) box.close();
  });
  box.addEventListener("close", () => box.remove());
  box.append(el("h2", { id: "page-title" }, doc.schematic ? `Page of ${doc.title}` : "Page of the board"), form);
  show();
  $("body").append(box);
  box.showModal();
  title.get("title")!.focus();
}
