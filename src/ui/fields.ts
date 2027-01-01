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

/**
 * Has a value change with a click. `written` is what to type on, and `apply` says what is wrong with what was typed, or
 * does it. `note` is said below while it is open.
 */
export function typed(dd: HTMLElement, name: string, written: string, apply: (value: string) => string | void, note = ""): void {
  const b = el("button", { class: "value", title: `Change ${name}` }, dd.textContent);
  b.addEventListener("click", () => {
    const input = el("input", { "aria-label": name, spellcheck: "false", autocomplete: "off" }) as HTMLInputElement, below = el("div", { class: "muted" }, note);
    input.value = written;
    below.hidden = !note;
    let open = true;
    const end = (does: boolean) => {
      if (!open) return;
      const wrong = does && input.value !== written ? apply(input.value) : undefined;
      if (wrong) {
        input.setAttribute("aria-invalid", "true");
        below.textContent = wrong;
        below.hidden = false;
        return;
      }
      open = false;
      dd.replaceChildren(b);
    };
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") end(true);
      else if (e.key === "Escape") end(false);
      else return;
      // Escape would also close the details.
      e.stopPropagation();
    });
    input.addEventListener("blur", () => {
      end(true);
      // What can't be right is let go of once the user is elsewhere.
      end(false);
    });
    dd.replaceChildren(input, below);
    input.select();
  });
  dd.replaceChildren(b);
}

/** Has the values in a list of facts about a part change with a click. */
export function editable(facts: HTMLElement, ref: string): void {
  // The version on the disk is only there to look at.
  if (!page.canEdit || !shown.project || shown.mine) return;
  // Another tab can be in front by the time the typing ends.
  const tab = shown, { sheets, board } = shown.project, { refs, ids } = together([...sheets, ...(board ? [board] : [])], ref), others = refs.filter((r) => r !== ref);
  invoke<[name: string, value: string][]>("part_fields", { project: tab.path, ids }).then(
    (fields) => {
      const written = new Map(fields);
      for (const dt of facts.querySelectorAll("dt")) {
        const field = dt.textContent, value = written.get(field), dd = dt.nextElementSibling as HTMLElement;
        if (value === undefined || FIXED.includes(field)) continue;
        // `value` is as written in the file: what shows has variables filled in.
        typed(dd, field, value, (next) => change(tab, { name: `${field} of ${listed(refs)}`, ids, field, value: next }), others.length ? `Also for ${listed(others)}, on the same sheet used again` : "");
      }
    },
    (why) => facts.after(el("p", { class: "pins muted" }, String(why))),
  );
}
