// The page with all commands: what they are called, where they are in the menu, and their shortcuts, which can be changed.

import { changedTo, clashing, type Command, FIXED, given, keysOf, matching, pressed, refusal, reset, type SetName, shown, shownAt } from "../commands.ts";
import { ask, dialogOpen } from "./ask.ts";
import { $, el, log, mac } from "./dom.ts";
import { choice, choose } from "./keys.ts";

const SETS: [SetName, string][] = [["own", "BoardView"], ["kicad", "KiCad"]];

const button = (text: string, set: Record<string, string>, then: () => void): HTMLElement => {
  const b = el("button", set, text);
  b.addEventListener("click", then);
  return b;
};

/** `run` does what was clicked. */
export function openShortcuts(run: (id: string) => void): void {
  if (dialogOpen()) return;
  const box = el("dialog", { class: "dialog list-dialog shortcuts", "aria-labelledby": "shortcuts-title" }) as HTMLDialogElement;
  const search = el("input", { type: "search", placeholder: "Find a command or a shortcut", "aria-label": "Find a command or a shortcut", autocomplete: "off", spellcheck: "false", autofocus: "" }) as HTMLInputElement;
  const sets = el("div", { class: "group", role: "group", "aria-label": "Shortcuts like those of" }), list = el("div", { class: "list" }), all = el("span");
  /** The shortcut that is pressed next is for this command, in the place of `before` or as one more. */
  let waits: { c: Command; before: string | null; keys?: string; why?: string } | null = null;

  /** The command that was changed last. */
  let last: Command | null = null;

  const wait = (next: typeof waits) => {
    last = next?.c ?? last;
    waits = next;
    draw();
  };
  const set = (next: typeof choice) => {
    waits = null;
    void choose(next).catch((e) => log(`error: ${e}`));
    draw();
  };

  const keyOf = (c: Command, keys: string) => {
    const name = shownAt(keys, c, mac), clash = clashing(keys, c, choice, mac).length > 0;
    return el("span", { class: `key${clash ? " clash" : ""}` },
      button(name, { title: "Change it", "aria-label": `Change ${name} of ${c.name}` }, () => wait({ c, before: keys })),
      button("×", { title: "Take it away", "aria-label": `Take ${name} away from ${c.name}` }, () => set(changedTo(choice, c, keysOf(c, choice).filter((k) => k !== keys)))),
    );
  };
  const waiting = () => {
    const { c, before, keys, why } = waits!;
    if (!keys) return [el("span", { class: "press", role: "status" }, why ?? "Press the keys, or Esc to leave it")];
    const names = clashing(keys, c, choice, mac).map((o) => o.name.replace("…", ""));
    return [el("span", { class: "press", role: "alert" }, `${shown(keys, mac)} is for ${names.join(" and ")}.`), button("Use It Here", { class: "small" }, () => set(given(choice, c, keys, before, mac))), button("Leave It", { class: "small" }, () => wait(null))];
  };
  const rowOf = (c: Command, first: boolean) => {
    const now = keysOf(c, choice), others = [...new Set(now.flatMap((k) => clashing(k, c, choice, mac)))], mine = waits?.c === c;
    const row = el("div", { class: `row${first ? " first" : ""}`, "data-command": c.id },
      button(c.name, { class: "link name", title: "Do it now" }, () => {
        box.close();
        run(c.id);
      }),
      el("span", { class: "keys" }, ...(mine ? waiting() : [
        ...now.map((k) => keyOf(c, k)),
        button("+", { class: "add", title: "Add a shortcut", "aria-label": `Add a shortcut for ${c.name}` }, () => wait({ c, before: null })),
        ...(choice.changed[c.id] ? [button("Reset", { class: "link", title: "The shortcuts that the set has for it" }, () => set(reset(choice, c)))] : []),
      ])),
    );
    if (others.length && !mine) row.append(el("div", { class: "why" }, `Also for ${others.map((o) => o.name.replace("…", "")).join(" and ")}`));
    return row;
  };
  function draw(): void {
    const words = search.value.trim(), found = matching(words, choice, mac), top = list.scrollTop;
    const fixed = FIXED.filter((f) => words.toLowerCase().split(/\s+/).every((w) => `${f.name} ${f.keys.map((k) => shown(k, mac)).join(" ")}`.toLowerCase().includes(w)));
    sets.replaceChildren(...SETS.map(([id, name]) => button(name, { "aria-pressed": String(choice.set === id) }, () => set({ ...choice, set: id }))));
    all.replaceChildren(...(Object.keys(choice.changed).length ? [button("Reset All", {}, () => set({ ...choice, changed: {} }))] : []));
    list.replaceChildren(
      ...[...new Set(found.map((c) => c.menu))].flatMap((menu) => [el("h3", {}, menu), ...found.filter((c) => c.menu === menu).map((c) => rowOf(c, !!words && c === found[0]))]),
      ...(fixed.length ? [el("h3", {}, "Always the same"), ...fixed.map((f) => el("div", { class: "row" }, el("span", { class: "name" }, f.name), el("span", { class: "keys" }, ...f.keys.map((k) => el("kbd", {}, shown(k, mac))))))] : []),
      ...(found.length || fixed.length ? [] : [el("p", { class: "muted" }, "There is nothing like that.")]),
    );
    list.scrollTop = top;
    // What had the focus can be gone.
    if (box.open && !box.contains(document.activeElement)) (list.querySelector<HTMLElement>(`[data-command="${last?.id}"] .keys button`) ?? search).focus();
  }
  search.addEventListener("input", () => {
    draw();
    list.scrollTop = 0;
  });
  search.addEventListener("keydown", (e) => {
    // WebKit keeps it for the field, also if that is empty.
    if (e.key === "Escape" && !search.value) {
      // The drawing would go back a step too.
      e.stopPropagation();
      return box.close();
    }
    const [first] = e.key === "Enter" && search.value.trim() && !waits ? matching(search.value, choice, mac) : [];
    if (!first) return;
    e.preventDefault();
    box.close();
    run(first.id);
  });
  box.addEventListener("keydown", (e) => {
    if (!waits || waits.keys) return;
    const keys = pressed(e, mac);
    e.preventDefault();
    e.stopPropagation();
    if (!keys) return;
    if (keys === "Escape") return wait(null);
    const { c, before } = waits, why = refusal(keys, mac);
    if (why) return wait({ c, before, why });
    if (clashing(keys, c, choice, mac).length) return wait({ c, before, keys });
    set(given(choice, c, keys, before, mac));
  }, true);
  // Escape leaves what was begun first.
  box.addEventListener("cancel", (e) => {
    if (!waits) return;
    e.preventDefault();
    wait(null);
  });
  box.addEventListener("close", () => box.remove());
  box.append(
    el("h2", { id: "shortcuts-title" }, "Commands and Shortcuts"),
    el("div", { class: "bar" }, search, el("span", { class: "muted" }, "Shortcuts like"), sets),
    list,
    el("div", { class: "actions" }, all, el("span", { class: "grow" }), button("Close", { class: "primary" }, () => box.close())),
  );
  draw();
  $("body").append(box);
  box.showModal();
}

/** Asked once, before the first thing is edited. */
export async function askForSet(): Promise<void> {
  const text = `M moves, R turns, F flips and Delete deletes in both. KiCad's has some more that you may know: ${["F1", "F2", "Home"].map((k) => shown(k, mac)).join(", ")} to zoom, and on a board U for what is connected and D to drag.\n\nYou can change each of them later, in Commands and Shortcuts (${shown("Shift+Mod+P", mac)}).`;
  const set = await ask("Which shortcuts do you want?", text, { own: "BoardView's", kicad: "KiCad's" }, null);
  await choose({ ...choice, set: set ?? "own" });
  log(`shortcuts: ${set ?? "not chosen"}`);
}
