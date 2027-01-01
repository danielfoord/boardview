// Asking the user, with everything else waiting for the answer.

import { $, el } from "./dom.ts";

/** Such as this one, or the one for updates: what is behind it can't be used. */
export const dialogOpen = () => document.querySelector("dialog[open]") !== null;

/** Dialogs that have something of their own for the commands of the menu, such as Undo. */
const own: { box: HTMLDialogElement; does: (command: string) => void }[] = [];
/** Until what comes back is called. */
export function whileOpen(box: HTMLDialogElement, does: (command: string) => void): () => void {
  own.push({ box, does });
  return () => void own.splice(own.findIndex((o) => o.box === box), 1);
}
/** Has the dialog in front do a command, if it has that. Whether it is its turn at all. */
export function inDialog(command: string): boolean {
  const last = own.at(-1), front = [...document.querySelectorAll("dialog[open]")].at(-1);
  if (!last || last.box !== front) return false;
  last.does(command);
  return true;
}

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
