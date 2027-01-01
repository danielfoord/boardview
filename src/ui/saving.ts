// Where a part that was edited is saved: in a library of the user's, or only in this design. It always says which.

import { invoke } from "@tauri-apps/api/core";
import type { Library, What } from "../libraries.ts";
import { change } from "./edit.ts";
import { el } from "./dom.ts";
import { refill } from "./props.ts";
import { called as together } from "../renew.ts";
import type { Tab } from "./shown.ts";

export interface Goal {
  /** None for only in this design. */
  library: string | null;
  /** What it is called there now, if it takes the place of that one. */
  was: string | null;
  copy: string | null;
  /** Those on the board that become like it, by what they are called now. */
  board: string | null;
}
const HERE = "here", NEW = "new";

/** `opened` is where it is from. `copy` is what the design has of it, if it was opened there, and `used` how often. `board` are the parts on the
 * board that have it, and `follow` whether they are to become like it. */
export function saving(tab: Tab, what: What, opened: { library: string; name: string; copy: string | null; used: number; board?: string[]; follow?: boolean }, name: () => string) {
  const symbols = what === "symbols", part = symbols ? "symbol" : "footprint", design = symbols ? "schematic" : "board";
  let own: Library[] | null = null, all: Library[] = [], goal = opened.copy !== null ? HERE : "", called = "", keep = false, follow = !!opened.follow;
  const host = el("div", { class: "saving" });

  const note = (): string => {
    const from = all.find((l) => l.name === opened.library), those = opened.used === 1 ? "That one is" : `All ${opened.used} are`;
    if (goal === HERE) return `${opened.used === 1 ? `Only this ${part} changes.` : `All ${opened.used} ${part}s in this ${design} that are drawn like this change.`} ${opened.library ? `The library ${opened.library} stays as it is.` : "It is from no library."}`;
    const first = from && !from.own && opened.library !== goal ? `${opened.library} came with KiCad and stays as it is. ` : "";
    if (opened.copy !== null) return `${first}The library gets it, and so does the ${design}: ${those} from there from now on.`;
    if (opened.board?.length) return first.trim();
    return `${first}${opened.library === goal && opened.name ? `What is ${symbols ? "in" : "on"} a ${design} already stays as it is until it is updated from the library.` : ""}`;
  };
  const draw = () => {
    const select = el("select", { name: "goal", "aria-label": "Save it in" }) as HTMLSelectElement;
    const libraries = own ?? [], option = (value: string, text: string) => el("option", { value }, text);
    select.append(...(opened.copy !== null ? [option(HERE, `Only in this ${design}`)] : []), ...(libraries.length ? [el("optgroup", { label: "Libraries" }, ...libraries.map((l) => option(`=${l.name}`, l.name + (l.group === "user" ? ", for all projects" : ""))))] : []), option(NEW, "A new library in this project…"));
    select.value = goal === HERE || goal === NEW ? goal : `=${goal}`;
    select.addEventListener("change", () => ((goal = select.value.replace(/^=/, "")), draw()));
    const input = Object.assign(el("input", { name: "called", "aria-label": "The name of the new library", placeholder: "Its name", autocomplete: "off", spellcheck: "false" }) as HTMLInputElement, { value: called });
    input.addEventListener("input", () => void (called = input.value));
    // Under another name it is another one, or the same one.
    const both = Object.assign(el("input", { type: "checkbox", name: "keep" }) as HTMLInputElement, { checked: keep });
    both.addEventListener("change", () => void (keep = both.checked));
    const those = Object.assign(el("input", { type: "checkbox", name: "follow" }) as HTMLInputElement, { checked: follow });
    those.addEventListener("change", () => void (follow = those.checked));
    const renamed = goal === opened.library && opened.name !== "" && name() !== opened.name;
    refill(host, [el("label", {}, "Save in"), select, ...(goal === NEW ? [input] : []), ...(renamed ? [el("label", { class: "check" }, both, `Keep ${opened.name} too`)] : []), ...(opened.board?.length ? [el("label", { class: "check" }, those, `Change ${together(opened.board)} on the board too`)] : []), el("span", { class: "muted note" }, note())]);
  };
  void invoke<Library[]>("libraries", { project: tab.path }).then((found) => {
    all = found.filter((l) => l.what === what);
    own = all.filter((l) => l.own && l.path);
    if (!goal) goal = own.some((l) => l.name === opened.library) ? opened.library : (own[0]?.name ?? NEW);
    draw();
  });

  return {
    /** It can't have another name: the schematic's copy has that of its library. */
    only: () => goal === HERE,
    /** The library of the user's that it is in, to take it out of there. */
    within: () => (opened.name && own?.some((l) => l.name === opened.library) ? opened.library : null),
    foot: () => (draw(), [host]),
    /** Makes the library if it has to. Gives back what is wrong, if that can't be. */
    async goal(): Promise<Goal | string> {
      if (goal === HERE) return { library: null, was: null, copy: opened.copy, board: null };
      if (goal === NEW) {
        const why = await change(tab, "new_library", { what, name: called.trim() });
        if (why) return why;
        goal = called.trim();
        own = [...(own ?? []), { name: goal, what, about: "", uri: "", path: "", table: "", group: "project", mine: true, own: true, count: 0, problems: [] }];
      }
      return { library: goal, was: goal === opened.library && opened.name && !keep ? opened.name : null, copy: opened.copy, board: follow && opened.board?.length ? `${opened.library}:${opened.name}` : null };
    },
  };
}
