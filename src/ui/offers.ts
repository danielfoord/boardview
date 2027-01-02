// A list of names under a field, for what is typed there. The arrow keys go through it, and a click takes one.

import type { Offer } from "../labels.ts";
import { el } from "./dom.ts";

let count = 0;
/** `of` says which there are for what was typed. Call `fill` when that has changed for another reason. */
export function offered(input: HTMLInputElement, of: (typed: string) => Offer[], label: string): { list: HTMLElement; fill: () => void } {
  const id = `offers-${++count}`, list = el("ul", { class: "offers", role: "listbox", id, "aria-label": label });
  let all: Offer[] = [], typed = input.value, at = -1;
  const mark = () => {
    [...list.children].forEach((row, n) => row.setAttribute("aria-selected", String(n === at)));
    const row = list.children[at];
    if (row) input.setAttribute("aria-activedescendant", row.id);
    else input.removeAttribute("aria-activedescendant");
    row?.scrollIntoView({ block: "nearest" });
  };
  const take = (n: number) => {
    at = n;
    input.value = all[n]?.text ?? typed;
    mark();
    input.dispatchEvent(new Event("taken"));
  };
  const fill = () => {
    [all, at] = [of(typed), -1];
    list.replaceChildren(...all.map(({ text, about }, n) => {
      const row = el("li", { role: "option", id: `${id}-${n}` }, el("span", { class: "name" }, text), el("span", { class: "muted" }, about));
      // The field keeps the keys.
      row.addEventListener("pointerdown", (e) => e.preventDefault());
      row.addEventListener("click", () => take(n));
      return row;
    }));
    list.hidden = !all.length;
    mark();
  };
  for (const [name, value] of Object.entries({ role: "combobox", "aria-controls": id, "aria-expanded": "true", "aria-autocomplete": "list" })) input.setAttribute(name, value);
  input.addEventListener("input", () => ((typed = input.value), fill()));
  input.addEventListener("keydown", (e) => {
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!by || !all.length) return;
    e.preventDefault();
    // Before the first one is what was typed.
    take(((at + by + 1 + all.length + 1) % (all.length + 1)) - 1);
  });
  return { list, fill };
}
