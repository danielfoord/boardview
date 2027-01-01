// A small menu beside what it is about.

import { el } from "./dom.ts";

/** A line between two groups of them is null. */
export type Entry = { label: string; hint?: string; off?: boolean; then: () => void } | null;

let close = () => {};

/** Opens under `at`. It closes once something is chosen, or with a click anywhere else. */
export function popup(at: HTMLElement, entries: Entry[]): void {
  close();
  const before = document.activeElement as HTMLElement | null, buttons: HTMLButtonElement[] = [];
  const box = el("div", { class: "popup", role: "menu" }, ...entries.map((e) => {
    if (!e) return el("hr");
    const b = el("button", { type: "button", role: "menuitem", tabindex: "-1" }, el("span", { class: "grow" }, e.label), ...(e.hint ? [el("span", { class: "muted" }, e.hint)] : [])) as HTMLButtonElement;
    b.disabled = e.off ?? false;
    b.addEventListener("click", () => {
      close();
      e.then();
    });
    b.addEventListener("pointermove", () => b.focus());
    buttons.push(b);
    return b;
  }));
  const outside = (e: Event) => void (box.contains(e.target as Node) || close());
  close = () => {
    close = () => {};
    removeEventListener("pointerdown", outside, true);
    removeEventListener("blur", outside);
    box.remove();
    at.removeAttribute("aria-expanded");
    before?.focus();
  };
  box.addEventListener("keydown", (e) => {
    const can = buttons.filter((b) => !b.disabled), on = can.indexOf(document.activeElement as HTMLButtonElement), by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (by) can.at((on + by + (on < 0 && by < 0 ? 1 : 0)) % can.length)?.focus();
    else if (e.key === "Escape" || e.key === "Tab") close();
    else if (e.key !== "Enter" && e.key !== " ") return;
    else return e.stopPropagation();
    e.preventDefault();
    e.stopPropagation();
  });
  document.body.append(box);
  const { left, bottom, top } = at.getBoundingClientRect(), { offsetWidth: w, offsetHeight: h } = box;
  box.style.left = `${Math.max(4, Math.min(left, innerWidth - w - 4))}px`;
  box.style.top = `${bottom + h + 4 > innerHeight ? Math.max(4, top - h - 2) : bottom + 2}px`;
  at.setAttribute("aria-expanded", "true");
  box.tabIndex = -1;
  box.focus();
  addEventListener("pointerdown", outside, true);
  addEventListener("blur", outside);
}
