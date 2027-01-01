// What can be selected, in a list under the layers.

import { type Group, GROUPS } from "../kinds.ts";
import { $, el } from "./dom.ts";
import { page, shown } from "./shown.ts";

const all = Object.keys(GROUPS) as Group[];

export function showKinds(): void {
  $("#kinds-head").hidden = $("#kinds").hidden = !page.canEdit || shown.layout === "parts";
  $("#kinds").replaceChildren(
    ...all.map((group) => {
      const box = el("input", { type: "checkbox" }) as HTMLInputElement, only = all.every((g) => page.passed.has(g) === (g !== group && g !== "locked"));
      box.checked = !page.passed.has(group);
      box.addEventListener("change", () => {
        if (box.checked) page.passed.delete(group);
        else page.passed.add(group);
        showKinds();
      });
      const b = el("button", { class: "link" }, only ? "All" : "Only");
      b.addEventListener("click", (e) => {
        e.preventDefault();
        page.passed = new Set(only ? [] : all.filter((g) => g !== group && g !== "locked"));
        showKinds();
      });
      return el("label", {}, box, el("span", { class: "name" }, GROUPS[group]), ...(group === "locked" ? [] : [b]));
    }),
  );
}
