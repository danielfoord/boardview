// Finds a symbol or a footprint in the libraries, shows it, and has it hang on the pointer to be placed.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { outlines, reach } from "../outline.ts";
import { Pane } from "../pane.ts";
import { type Project, readPart } from "../project.ts";
import type { Doc } from "../types.ts";
import type { What } from "../libraries.ts";
import { dialogOpen } from "./ask.ts";
import { paste } from "./clipboard.ts";
import { shown as written } from "../commands.ts";
import { $, el, log, mac } from "./dom.ts";
import { offerOfKicads } from "./fetch.ts";
import { current } from "./layout.ts";
import { notice } from "./notice.ts";
import { page, panes, shown, type Tab } from "./shown.ts";
import { editFootprint, newFootprint } from "./footprint-editor.ts";
import { editSymbol, newSymbol } from "./symbol-editor.ts";

/** A part in the list, as find.rs has it. */
interface Found {
  library: string;
  name: string;
  about: string;
  /** Or pads. */
  pins: number;
  kind: string;
  /** The one that it got the last time. */
  footprint?: string;
}
interface Answer {
  parts: Found[];
  total: number;
  recent: Found[];
  /** There can be more in a moment. */
  reading: boolean;
}
/** A part that was taken out of its library. */
interface Part {
  /** To paste. */
  text: string;
  about: string;
  keywords: string;
  datasheet: string;
  footprint: string;
  filters: string[];
  pins: number;
  units: number;
  fields: [string, string][];
}

const canvas = (label: string) => el("canvas", { "aria-label": label, role: "img" }) as HTMLCanvasElement;
const pictures = { symbols: canvas("The symbol"), footprints: canvas("The footprint") };
/** They stay, and go into each dialog in turn. */
let drawn: Record<What, Pane> | null = null;
let again = () => {};
void listen("libraries-read", () => again());

/** With a little room around it, and nothing of a sheet or a board. */
function picture(text: string, project: Project): Doc {
  const doc = readPart(text, project);
  // The name of a footprint is often longer than all the rest, and is said beside it.
  const said = new Set(doc.schematic ? [] : ["REF**", ...doc.parts.flatMap((p) => p.value ?? [])]), items = doc.items.filter((i) => i.str === undefined || !said.has(i.str));
  const [left, top, right, bottom] = reach(items.flatMap(outlines)), alone = { ...doc, items, page: null, alone: true };
  return right > left || bottom > top ? { ...alone, box: { x: (left + right) / 2, y: (top + bottom) / 2, w: Math.max(right - left, 1), h: Math.max(bottom - top, 1) } } : alone;
}
/** In the colours of the page, which can change. */
export function colourPictures(): void {
  for (const pane of Object.values(drawn ?? {})) pane.set({ hidden: new Set(), selection: [], dim: false, theme: page.theme, grid: null });
}

const button = (text: string, set: Record<string, string>, then: () => void): HTMLElement => {
  const b = el("button", { type: "button", ...set }, text);
  b.addEventListener("click", then);
  return b;
};
const id = (p: { library: string; name: string }) => `${p.library}:${p.name}`;
const count = (n: number, what: string) => `${n.toLocaleString("en-GB")} ${what}${n === 1 ? "" : "s"}`;
const ENTER = written("Mod+Enter", mac);

export function openChooser(): void {
  if (dialogOpen() || !page.canEdit || shown.layout === "parts") return;
  const pane = current(), tab = shown;
  if (!pane.doc || !tab.project) return;
  if (tab.mine) return notice("This is the version on the disk. Go back to yours to change something.");
  choose(tab, pane, pane === panes.schematic ? "symbols" : "footprints");
}

function choose(tab: Tab, pane: Pane, first: What): void {
  const project = tab.project!, box = el("dialog", { class: "dialog list-dialog chooser", "aria-labelledby": "chooser-title" }) as HTMLDialogElement;
  const title = el("h2", { id: "chooser-title" }), search = el("input", { type: "search", autocomplete: "off", spellcheck: "false", autofocus: "", role: "combobox", "aria-expanded": "true", "aria-controls": "chooser-list", "aria-autocomplete": "list" }) as HTMLInputElement;
  const fitting = Object.assign(el("input", { type: "checkbox" }) as HTMLInputElement, { checked: true }), onlyFitting = el("label", { class: "fitting" }, fitting, "Only those that fit");
  const list = el("div", { class: "list", id: "chooser-list", role: "listbox", "aria-label": "Parts" }), about = el("div", { class: "facts-of" }), both = el("div", { class: "views" }), why = el("p", { class: "why", role: "alert" }), hint = el("span", { class: "muted grow" });
  const ok = button("Place", { class: "primary" }, () => void take());
  /** Goes on with one that was saved. */
  const edited = (name: string | null, library: string | null) => {
    if (!box.open) return;
    search.focus();
    if (name === null || library === null) return;
    search.value = name;
    void find({ library, name, about: "", pins: 0, kind: "" });
  };
  const change = button("Edit…", { title: "Change it, or make another one from it" }, () => {
    if (!chosen) return;
    const { library, name } = chosen.found;
    void (what === "symbols" ? editSymbol(tab, { from: "library", library, name }, edited) : editFootprint(tab, library, name, edited));
  });
  const create = button("", {}, () => void (what === "symbols" ? newSymbol : newFootprint)(tab, edited));
  /** Which ones are listed, and for which symbol a footprint is looked for. */
  let what = first, symbol: { found: Found; part: Part } | null = null;
  let known = false, typed = "", offer: HTMLElement[] = [];
  let all: Found[] = [], at = 0, chosen: { found: Found; part: Part } | null = null, turn = 0, shows = 0;
  /** Those that were chosen here, by symbol. */
  const prints = new Map<string, string>();

  const views = (drawn ??= { symbols: new Pane(pictures.symbols), footprints: new Pane(pictures.footprints) });
  colourPictures();
  const look = (on: What, doc: Doc | null) => {
    views[on].show(doc);
    pictures[on].parentElement!.classList.toggle("none-yet", !doc);
  };

  /** With one that is to stay chosen, if it is still there. */
  const find = async (stay?: Found) => {
    const mine = ++turn, words = search.value, wanted = symbol && fitting.checked ? { filters: symbol.part.filters, pins: symbol.part.pins } : null;
    if (what === "symbols") typed = words;
    const answer = await invoke<Answer>("find_parts", { project: tab.path, what, words, wanted }).catch((e) => void (why.textContent = String(e)));
    if (!answer || mine !== turn || !box.open) return;
    const reading = answer.reading || !known;
    all = [...answer.recent, ...answer.parts];
    at = stay ? Math.max(0, all.findIndex((p) => id(p) === id(stay))) : 0;
    const group = (name: string, parts: Found[], before: number) => (parts.length ? [el("h3", {}, name), ...parts.map((p, n) => row(p, before + n))] : []);
    const name = what === "symbols" ? "symbol" : "footprint", found = count(answer.total, name) + (answer.total > answer.parts.length ? `, the best ${answer.parts.length} here` : "");
    list.replaceChildren(
      ...group("Used last", answer.recent, 0),
      ...group(words.trim() || wanted ? found : `All ${found}`, answer.parts, answer.recent.length),
      ...(reading ? [el("p", { class: "muted reading" }, "Reading the libraries. That takes a few seconds, and only the first time…")] : []),
      ...(all.length || reading ? [] : [nothing(!!words.trim(), !!wanted)]),
      ...offer,
    );
    list.scrollTop = 0;
    mark();
  };
  const nothing = (words: boolean, wanted: boolean) =>
    el("p", { class: "muted" }, wanted ? "No footprint like that fits. Untick “Only those that fit” to see all." : words ? "There is nothing like that." : "There are no libraries. The project can have its own: see File ▸ Libraries.");
  const row = (p: Found, n: number) => {
    const r = el("div", { class: "row", role: "option", id: `chooser-${n}`, "aria-selected": "false" }, el("span", { class: "name" }, p.name), el("span", { class: "muted lib" }, p.library), el("span", { class: "muted about" }, p.about));
    r.addEventListener("click", () => {
      at = n;
      mark();
      search.focus();
    });
    r.addEventListener("dblclick", () => void take());
    return r;
  };
  /** Shows the one that Enter takes. */
  const mark = () => {
    list.querySelector("[aria-selected=true]")?.setAttribute("aria-selected", "false");
    const now = list.querySelector(`#chooser-${at}`);
    now?.setAttribute("aria-selected", "true");
    now?.scrollIntoView({ block: "nearest" });
    search.setAttribute("aria-activedescendant", now ? now.id : "");
    void show(all[at] ?? null);
  };
  const partOf = (of: What, name: string, footprint?: string) => {
    const [library, ...rest] = name.split(":");
    return invoke<Part>("part", { project: tab.path, what: of, library, name: rest.join(":"), footprint });
  };
  const show = async (found: Found | null) => {
    const mine = ++shows;
    chosen = null;
    (ok as HTMLButtonElement).disabled = (change as HTMLButtonElement).disabled = !found;
    if (!found) return about.replaceChildren(), look(what, null), what === "symbols" && look("footprints", null);
    const footprint = prints.get(id(found)) ?? (found.footprint || undefined);
    const part = await partOf(what, id(found), footprint).catch((e) => void (mine === shows && (why.textContent = String(e), (ok as HTMLButtonElement).disabled = true)));
    if (!part || mine !== shows) return;
    why.textContent = "";
    chosen = { found, part };
    look(what, picture(part.text, project));
    facts(found, part);
    if (what === "footprints") return;
    const print = part.footprint ? await partOf("footprints", part.footprint).catch(() => null) : null;
    if (mine === shows) look("footprints", print && picture(print.text, project));
  };
  const facts = (found: Found, { about: said, datasheet, footprint, pins, units, keywords, fields }: Part) => {
    const fact = (name: string, value: Node | string) => [el("dt", {}, name), el("dd", {}, value)];
    const page = /^https?:/.test(datasheet) && button(datasheet.replace(/^https?:\/\/(www\.)?/, ""), { class: "link", title: datasheet }, () => void invoke("open_link", { link: datasheet }).catch((e) => (why.textContent = String(e))));
    about.replaceChildren(
      el("h3", {}, found.name),
      el("p", {}, said),
      el("dl", { class: "facts" },
        ...(what === "symbols" ? [el("dt", {}, "Footprint"), el("dd", {}, button(footprint || "None yet", { class: "link print", title: `Choose another (${ENTER})` }, () => void toFootprints()))] : []),
        ...fact(what === "symbols" ? "Pins" : "Pads", `${pins}${units > 1 ? `, in ${units} units` : ""}`),
        ...(page ? fact("Datasheet", page) : []),
        ...fact("Library", found.library),
        ...(keywords ? fact("Keywords", keywords) : []),
        ...fields.flatMap(([name, value]) => fact(name, value)),
      ),
    );
  };

  /** Turns to the symbols, or to the footprints for one of them. */
  const turnTo = (next: What, of: typeof symbol, stay?: Found) => {
    [what, symbol, all, at] = [next, of, [], 0];
    title.textContent = of ? `A Footprint for ${of.found.name}` : what === "symbols" ? "Place a Symbol" : "Place a Footprint";
    search.placeholder = what === "symbols" ? "Name, description, a field, or 8 pins" : "Name, description, or 8 pads";
    search.setAttribute("aria-label", title.textContent);
    search.value = next === "symbols" ? typed : "";
    onlyFitting.hidden = !of;
    create.textContent = what === "symbols" ? "New Symbol…" : "New Footprint…";
    ok.textContent = of ? "Use It" : "Place";
    hint.textContent = of ? "Esc goes back to the symbol" : what === "symbols" ? `${ENTER} chooses the footprint` : "";
    both.replaceChildren(...(what === "symbols" ? (["symbols", "footprints"] as const) : (["footprints"] as const)).map((w) => el("div", { class: "picture" }, pictures[w])));
    search.select();
    void find(stay);
  };
  const toFootprints = () => {
    if (what !== "symbols" || !chosen) return;
    fitting.checked = true;
    turnTo("footprints", chosen);
  };
  const back = () => {
    turnTo("symbols", null, symbol!.found);
  };

  const take = async () => {
    if (!chosen) return;
    const { found, part } = chosen;
    if (symbol) {
      prints.set(id(symbol.found), id(found));
      return back();
    }
    box.close();
    void invoke("part_used", { what, library: found.library, name: found.name, footprint: what === "symbols" ? part.footprint : "" }).catch((e) => log(`error: ${e}`));
    log(`places ${id(found)}`);
    if (tab === shown) await paste(part.text, pane, "Place");
  };

  search.addEventListener("input", () => void find());
  fitting.addEventListener("change", () => (search.focus(), void find()));
  box.addEventListener("keydown", (e) => {
    const step = ({ ArrowDown: 1, ArrowUp: -1, PageDown: 10, PageUp: -10 } as Record<string, number>)[e.key];
    if (step) at = Math.max(0, Math.min(all.length - 1, at + step)), mark();
    // A button that has the focus is pressed with it.
    else if (e.key === "Enter" && !(e.target as HTMLElement).matches("button")) void ready().then(e.metaKey || e.ctrlKey ? toFootprints : take);
    else if (e.key === "Escape" && symbol) back();
    // WebKit keeps it for the field, also if that is empty.
    else if (e.key === "Escape") box.close();
    else return;
    e.preventDefault();
    e.stopPropagation();
  });
  /** Somebody who knows what they want is quicker than the picture. */
  const ready = async () => {
    for (let n = 0; n < 40 && !chosen && all.length; n++) await new Promise((r) => setTimeout(r, 25));
  };
  box.addEventListener("close", () => {
    again = () => {};
    turn++;
    shows++;
    box.remove();
  });
  again = () => void find(all[at]);
  box.append(title, el("div", { class: "bar" }, search, onlyFitting), el("div", { class: "halves" }, list, el("div", { class: "preview" }, both, about)), why, el("div", { class: "actions" }, create, change, hint, button("Cancel", {}, () => box.close()), ok));
  $("body").append(box);
  box.showModal();
  turnTo(first, null);
  // What has changed since is read, and then listed again.
  const read = async () => {
    await invoke("libraries", { project: tab.path }).catch((e) => (why.textContent = String(e)));
    offer = await offerOfKicads(() => (search.focus(), void read()));
    known = true;
    if (box.open && (offer.length || list.querySelector(".reading, .offer"))) void find(all[at]);
  };
  void read();
}
