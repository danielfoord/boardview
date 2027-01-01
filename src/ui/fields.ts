// Changing a field in the details.

import { invoke } from "@tauri-apps/api/core";
import { listed, together } from "../parts.ts";
import { el } from "./dom.ts";
import { page, shown, type Tab } from "./shown.ts";

export interface FieldChange {
  /** What the change is called. */
  name: string;
  ids: string[];
  field: string;
  value: string;
}

let change: (tab: Tab, what: FieldChange) => void = () => {};
/** Who makes the changes. */
export const onFieldChange = (then: typeof change) => void (change = then);

/** Those have to go with other changes: a new footprint for one. */
const FIXED = ["Reference", "Footprint"];

/** Has the values in a list of facts about a part change with a click. */
export function editable(facts: HTMLElement, ref: string): void {
  // The version on the disk is only there to look at.
  if (!page.canEdit || !shown.project || shown.mine) return;
  // Another tab can be in front by the time the typing ends.
  const tab = shown, { sheets, board } = shown.project, { refs, ids } = together([...sheets, ...(board ? [board] : [])], ref);
  invoke<[name: string, value: string][]>("part_fields", { project: tab.path, ids }).then(
    (fields) => {
      const written = new Map(fields);
      for (const dt of facts.querySelectorAll("dt")) {
        const field = dt.textContent, value = written.get(field), dd = dt.nextElementSibling as HTMLElement;
        if (value === undefined || FIXED.includes(field)) continue;
        const b = el("button", { class: "value", title: `Change ${field}` }, dd.textContent);
        b.addEventListener("click", () => type(dd, field, value));
        dd.replaceChildren(b);
      }
    },
    (why) => facts.after(el("p", { class: "pins muted" }, String(why))),
  );

  /** `value` is as written in the file: what shows has variables filled in. */
  function type(dd: HTMLElement, field: string, value: string): void {
    const before = [...dd.childNodes], others = refs.filter((r) => r !== ref);
    const input = el("input", { "aria-label": field, spellcheck: "false", autocomplete: "off" }) as HTMLInputElement;
    input.value = value;
    let open = true;
    const end = (apply: boolean) => {
      if (!open) return;
      open = false;
      dd.replaceChildren(...before);
      if (apply && input.value !== value) change(tab, { name: `${field} of ${listed(refs)}`, ids, field, value: input.value });
    };
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") end(true);
      else if (e.key === "Escape") end(false);
      else return;
      // Escape would also close the details.
      e.stopPropagation();
    });
    input.addEventListener("blur", () => end(true));
    dd.replaceChildren(input, ...(others.length ? [el("div", { class: "muted" }, `Also for ${listed(others)}, on the same sheet used again`)] : []));
    input.select();
  }
}
