// Asking the user, with everything else waiting for the answer.

import { $, el } from "./dom.ts";

/** Such as this one, or the one for updates: what is behind it can't be used. */
export const dialogOpen = () => document.querySelector("dialog[open]") !== null;

/** The answer that was chosen, or null for Cancel and Escape. The last one is what most will want. `cancel` is null if there is nothing to cancel. */
export function ask<T extends string>(title: string, text: string, answers: Record<T, string>, cancel: string | null = "Cancel"): Promise<T | null> {
  return new Promise((resolve) => {
    const box = el("dialog", { class: "dialog", "aria-labelledby": "ask-title" }) as HTMLDialogElement;
    let chosen: T | null = null;
    const button = (label: string, answer: T | null, set = {}) => {
      const b = el("button", set, label);
      b.addEventListener("click", () => {
        chosen = answer;
        box.close();
      });
      return b;
    };
    const list = Object.entries(answers) as [T, string][];
    const buttons = list.map(([answer, label], n) => button(label, answer, n === list.length - 1 && n > 0 ? { class: "primary", autofocus: "" } : {}));
    box.append(el("h2", { id: "ask-title" }, title), el("p", {}, text), el("div", { class: "actions" }, ...(cancel === null ? [] : [button(cancel, null)]), ...buttons));
    box.addEventListener("close", () => {
      box.remove();
      resolve(chosen);
    });
    $("body").append(box);
    box.showModal();
  });
}
