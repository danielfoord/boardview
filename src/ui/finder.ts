// The search box.

import { search } from "../search.ts";
import { $, el } from "./dom.ts";
import { showLayout } from "./layout.ts";
import { select } from "./selection.ts";
import { shown } from "./shown.ts";

export const field = $<HTMLInputElement>("#search"), results = $("#results");
let found: ReturnType<typeof search> = [], marked = 0;

function mark(n: number): void {
  marked = Math.max(0, Math.min(found.length - 1, n));
  [...results.children].forEach((li, i) => li.setAttribute("aria-selected", String(i === marked)));
  const now = results.children[marked];
  if (now?.id) field.setAttribute("aria-activedescendant", now.id);
  now?.scrollIntoView({ block: "nearest" });
}

function find(): void {
  found = shown.project ? search(field.value, shown.project.board, shown.project.sheets) : [];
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
  // A net isn't in the table of parts.
  if (shown.layout === "parts" && f.of.type === "net") showLayout("both");
  select([f.of]);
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
