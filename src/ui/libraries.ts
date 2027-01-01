// The page with all libraries: where they come from, what is in them, and what is wrong with those that can't be read.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { grouped, type Library, nameOf, type What } from "../libraries.ts";
import { dialogOpen } from "./ask.ts";
import { $, el, log } from "./dom.ts";
import { change } from "./edit.ts";
import { offerOfKicads } from "./fetch.ts";
import { notice } from "./notice.ts";
import { page, shown } from "./shown.ts";

const WHAT: [What, string][] = [["symbols", "Symbols"], ["footprints", "Footprints"]];
/** Stays for the next time. */
let what: What = "symbols";
/** Those that are listed have to be listed again. */
let again = () => {};
void listen("libraries-read", () => again());

const button = (text: string, set: Record<string, string>, then: () => void): HTMLElement => {
  const b = el("button", { type: "button", ...set }, text);
  b.addEventListener("click", then);
  return b;
};
const named = (n: number) => `${n.toLocaleString("en-GB")} ${what === "symbols" ? "symbol" : "footprint"}${n === 1 ? "" : "s"}`;

export function openLibraries(): void {
  if (dialogOpen()) return;
  const tab = shown;
  if (!tab.project) return notice("Open a project first: each can have libraries of its own.");
  const box = el("dialog", { class: "dialog list-dialog libraries", "aria-labelledby": "libraries-title" }) as HTMLDialogElement;
  const search = el("input", { type: "search", placeholder: "Find a library", "aria-label": "Find a library", autocomplete: "off", spellcheck: "false", autofocus: "" }) as HTMLInputElement;
  const kinds = el("div", { class: "group", role: "group", "aria-label": "Libraries of" }), list = el("div", { class: "list" }), more = el("div", { class: "more" }), why = el("p", { class: "why", role: "alert" });
  let all: Library[] | null = null, offer: HTMLElement[] = [];

  const read = async () => {
    all = await invoke<Library[]>("libraries", { project: tab.path }).catch((e) => (why.textContent = String(e), []));
    offer = await offerOfKicads(() => void read());
    draw();
  };
  /** Changes a table, and says here if that can't be. */
  const does = async (command: string, args: Record<string, unknown>) => {
    why.textContent = await change(tab, command, args);
    if (why.textContent) return false;
    await read();
    return true;
  };

  const rowOf = (l: Library) => {
    const problem = l.problems.join("\n"), says = l.count !== null ? named(l.count) : problem ? "" : "reading…";
    return el("div", { class: `row${problem ? " wrong" : ""}`, title: l.path ?? l.uri },
      el("span", { class: "name" }, l.name),
      el("span", { class: "muted about" }, l.about),
      el("span", { class: "muted" }, says),
      ...(l.mine && page.canEdit ? [button("Remove", { class: "small", title: "Take it out of the list. Its files stay where they are." }, () => void does("remove_library", { table: l.table, name: l.name }))] : []),
      ...(problem ? [el("div", { class: "why" }, problem)] : []),
    );
  };
  function draw(): void {
    const top = list.scrollTop, groups = grouped(all ?? [], what, search.value.trim());
    kinds.replaceChildren(...WHAT.map(([id, name]) => button(name, { "aria-pressed": String(what === id) }, () => {
      what = id;
      draw();
    })));
    list.replaceChildren(
      ...groups.flatMap(([title, libraries]) => [el("h3", {}, title), ...libraries.map(rowOf)]),
      ...(groups.length || !all ? [] : [el("p", { class: "muted" }, search.value.trim() ? "There is no library like that." : "There are none. The project can have its own.")]),
      ...offer,
    );
    list.scrollTop = top;
  }

  /** Asks in the page itself, under the list. */
  const askName = (label: string, name: string, choice: string[], ok: string, then: (name: string, chosen: number) => Promise<boolean>) => {
    const input = Object.assign(el("input", { id: "library-name", autocomplete: "off", spellcheck: "false" }) as HTMLInputElement, { value: name }), form = el("form");
    const radios = choice.map((text, n) => {
      const radio = Object.assign(el("input", { type: "radio", name: "library-for" }) as HTMLInputElement, { checked: !n });
      return { radio, label: el("label", {}, radio, text) };
    });
    const close = () => (more.replaceChildren(), why.textContent = "");
    form.append(el("label", { for: "library-name" }, label), input, ...radios.map((r) => r.label), el("span", { class: "grow" }), button("Cancel", {}, close), el("button", { class: "primary" }, ok));
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      if (await then(input.value, Math.max(0, radios.findIndex((r) => r.radio.checked)))) close();
    });
    form.addEventListener("keydown", (e) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      close();
      search.focus();
    });
    why.textContent = "";
    more.replaceChildren(form);
    input.select();
  };
  const add = async () => {
    const mine = what, symbols = mine === "symbols";
    const path = await open({ directory: !symbols, title: symbols ? "Add a library of symbols (.kicad_sym)" : "Add a library of footprints (a folder that ends in .pretty)", defaultPath: tab.folder!.path, ...(symbols && { filters: [{ name: "Libraries of symbols", extensions: ["kicad_sym"] }] }) });
    if (path) askName("Call it", nameOf(path), ["For this project", "For all projects"], "Add", (name, n) => does("add_library", { what: mine, forAll: n === 1, name, path }));
  };
  const make = () => {
    const mine = what;
    askName(`A new library of ${mine} in this project, called`, "", [], "Make", (name) => does("new_library", { what: mine, name }));
  };

  search.addEventListener("input", () => {
    draw();
    list.scrollTop = 0;
  });
  search.addEventListener("keydown", (e) => {
    // WebKit keeps it for the field, also if that is empty.
    if (e.key !== "Escape" || search.value) return;
    e.stopPropagation();
    box.close();
  });
  box.addEventListener("close", () => {
    again = () => {};
    box.remove();
  });
  again = () => void read();
  box.append(
    el("h2", { id: "libraries-title" }, "Libraries"),
    el("div", { class: "bar" }, search, kinds),
    list,
    more,
    why,
    el("div", { class: "actions" }, ...(page.canEdit ? [button("New Library…", {}, make), button("Add…", { title: "Add one that is there already" }, () => void add())] : []), el("span", { class: "grow" }), button("Close", { class: "primary" }, () => box.close())),
  );
  draw();
  $("body").append(box);
  box.showModal();
  void read().then(() => log(`libraries: ${all!.length}, ${all!.filter((l) => l.problems.length).length} with a problem`));
}
