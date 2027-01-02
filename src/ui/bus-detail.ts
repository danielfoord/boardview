// What is in a bus that is selected, in the details: each net with the pins that it goes to.

import { invoke } from "@tauri-apps/api/core";
import { type Inside, partsOf } from "../buses.ts";
import { plain } from "../labels.ts";
import { el } from "./dom.ts";
import { button } from "./props.ts";
import { page, type Tab } from "./shown.ts";

let takeOut = (): void => {};
export const onTakeOut = (then: typeof takeOut): void => void (takeOut = then);

/** It comes a moment later. `link` makes one to a part, with a text of its own, and `more` are other things to do. */
export function busFields(tab: Tab, where: { sheet: string; id: string }, link: (ref: string, text: string) => HTMLElement, more: HTMLElement[]): HTMLElement {
  const host = el("div", { class: "bus" });
  void invoke<Inside>("bus_at", { project: tab.path, ...where }).then(({ members }) => {
    const rows = members.map((m) => {
      const parts = partsOf(m).flatMap(([ref, pins], n) => [...(n ? [", "] : []), link(ref, `${ref} ${pins}`)]);
      return el("li", {}, el("span", { title: plain(m.name) }, plain(m.name)), el("span", {}, ...(parts.length ? parts : [el("span", { class: "muted" }, "Goes to no pin")])));
    });
    const out = page.canEdit && !tab.mine ? [button("Take Nets out…", { title: "With an entry, a wire and a label for each" }, () => takeOut()), ...more] : [];
    host.replaceChildren(el("div", { class: "pins" }, ...out), el("h3", { class: "head" }, `${members.length} ${members.length === 1 ? "net" : "nets"}`), el("ul", { class: "pins" }, ...rows));
  }, (e) => host.replaceChildren(el("p", { class: "pins muted" }, String(e))));
  return host;
}
