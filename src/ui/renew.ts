// The window that says which parts differ from their library, shows how, and brings them up to date.

import { invoke } from "@tauri-apps/api/core";
import { Pane } from "../pane.ts";
import { readPart } from "../project.ts";
import { begins, called, chosen, type One, over, partsOf, places, referencesOf, type Row, short, type Side, takable } from "../renew.ts";
import { dialogOpen } from "./ask.ts";
import { onRenew } from "./differs.ts";
import { $, el, log } from "./dom.ts";
import { change } from "./edit.ts";
import { canChange } from "./fields.ts";
import { notice } from "./notice.ts";
import { page, shown, type Tab } from "./shown.ts";

/** A part over the one in its library, as three texts to draw. */
interface Overlay {
  same: string;
  here: string;
  there: string;
  unit: number;
  units: number;
  others: number[];
}

const canvas = el("canvas", { "aria-label": "The part in the design, over the one in its library", role: "img" }) as HTMLCanvasElement;
/** It stays, and goes into each dialog in turn. */
let pane: Pane | null = null;
export const colourDifference = (): void => pane?.set({ hidden: new Set(), selection: [], dim: false, theme: page.theme, grid: null });

const button = (text: string, set: Record<string, string>, then: () => void): HTMLButtonElement => {
  const b = el("button", { type: "button", ...set }, text) as HTMLButtonElement;
  b.addEventListener("click", then);
  return b;
};
const tick = (on: boolean, name: string, then: (on: boolean) => void): HTMLInputElement => {
  const box = Object.assign(el("input", { type: "checkbox", "aria-label": name }) as HTMLInputElement, { checked: on });
  box.addEventListener("change", () => then(box.checked));
  return box;
};
const library = (name: string) => name.slice(0, Math.max(0, name.indexOf(":")));

/** `about` are the ids of the parts that it is about. Without them it is about all that differ. */
export function openRenew(about: string[] | null = null): void {
  if (dialogOpen()) return;
  const tab = shown;
  if (!tab.project) return notice("Open a project first.");
  if (!canChange()) return notice(tab.mine ? "This is the version on the disk. Go back to yours to change something." : "Allow editing first.");
  renew(tab, about);
}

function renew(tab: Tab, about: string[] | null): void {
  const project = tab.project!, names = referencesOf(project), box = el("dialog", { class: "dialog list-dialog chooser renew", "aria-labelledby": "renew-title" }) as HTMLDialogElement;
  const list = el("div", { class: "list", role: "listbox", "aria-label": "Parts", tabindex: "0" }), view = el("div", { class: "picture" }, canvas), facts = el("div", { class: "facts-of" }), sides = el("div", { class: "group sides", role: "group", "aria-label": "Show" });
  const more = el("div", { class: "more" }), why = el("p", { class: "why", role: "alert" }), says = el("span", { class: "muted grow" });
  const ok = button("Update", { class: "primary" }, () => void update());
  const all = tick(false, "Show those that are the same too", () => draw());
  let rows: Row[] | null = null, on = new Set<string>(), at: Row | null = null, one: One | null = null, side: Side = "both", drawing: Overlay | null = null, turn = 0;
  const take = { fields: new Set<string>(), looks: false };

  pane ??= new Pane(canvas);
  colourDifference();

  const listedRows = () => (rows ?? []).filter((r) => r.changes.length || r.problem || all.checked || (about && r.ids.some((id) => about.includes(id))));
  const set = (ids: string[], to: boolean) => {
    for (const id of ids) if (to) on.add(id);
    else on.delete(id);
    draw();
    if (at) describe(partsOf(at, names));
  };
  const rowOf = (r: Row) => {
    const parts = partsOf(r, names), some = r.ids.filter((id) => on.has(id)).length, mark = tick(some > 0, `Update ${short(r.name)}`, (to) => set(r.ids, to));
    [mark.disabled, mark.indeterminate] = [!!r.problem, some > 0 && some < r.ids.length];
    mark.tabIndex = -1;
    const it = el("div", { class: `row${r.problem ? " wrong" : ""}`, role: "option", "aria-selected": String(r === at) }, mark,
      el("span", { class: "name" }, short(r.name)),
      el("span", { class: "muted lib" }, library(r.name)),
      el("span", { class: "muted about" }, places(parts)),
    );
    it.addEventListener("click", (e) => e.target !== mark && show(r));
    return it;
  };
  const draw = () => {
    const top = list.scrollTop, seen = listedRows(), group = (title: string, of: Row[]) => (of.length ? [el("h3", {}, title), ...of.map(rowOf)] : []);
    const can = seen.filter((r) => !r.problem), same = (rows ?? []).length - (rows ?? []).filter((r) => r.changes.length || r.problem).length;
    list.replaceChildren(
      ...group("Symbols in the schematic", can.filter((r) => r.symbol)),
      ...group("Footprints on the board", can.filter((r) => !r.symbol)),
      ...group("Can't be updated", seen.filter((r) => r.problem)),
      ...(rows ? [] : [el("p", { class: "muted" }, "Comparing…")]),
      ...(rows && !seen.length ? [el("p", { class: "muted" }, rows.length ? "Every part is as it is in its library." : "There are no parts.")] : []),
    );
    list.scrollTop = top;
    const parts = chosen(rows ?? [], on, names);
    ok.textContent = parts.length ? `Update ${called(parts, 1).replace("parts", "Parts")}` : "Update";
    ok.disabled = !parts.length;
    says.textContent = same && !all.checked ? `${same} other ${same === 1 ? "kind of part is" : "kinds of parts are"} as in the library` : "";
    offers();
  };
  /** What the design has changed stays, unless it is ticked here. */
  const offers = () => {
    const can = takable(rows ?? [], on), ticks: [string, boolean, (v: boolean) => void][] = [
      ...can.fields.map((f): [string, boolean, (v: boolean) => void] => [f, take.fields.has(f), (v) => void (v ? take.fields.add(f) : take.fields.delete(f))]),
      ...(can.looks ? [["Where texts are, and how they look", take.looks, (v) => void (take.looks = v)] as [string, boolean, (v: boolean) => void]] : []),
    ];
    more.replaceChildren(...(ticks.length ? [el("span", { class: "muted" }, "What was changed here stays. Take from the library too:"), ...ticks.map(([name, now, then]) => el("label", {}, tick(now, name, then), name))] : []));
  };

  const show = (r: Row | null, which?: One) => {
    at = r;
    const parts = r ? partsOf(r, names) : [];
    one = which ?? parts.find((p) => p.ids.some((id) => about?.includes(id))) ?? parts[0] ?? null;
    for (const [n, it] of [...list.querySelectorAll(".row")].entries()) it.setAttribute("aria-selected", String(ordered()[n] === r));
    list.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
    describe(parts);
    void compare();
  };
  /** In the order that they are listed in. */
  const ordered = () => {
    const seen = listedRows(), can = seen.filter((r) => !r.problem);
    return [...can.filter((r) => r.symbol), ...can.filter((r) => !r.symbol), ...seen.filter((r) => r.problem)];
  };
  const describe = (parts: One[]) => {
    if (!at) return facts.replaceChildren();
    const r = at, each = parts.length > 1 && !r.problem && parts.every((p) => p.name !== "?");
    facts.replaceChildren(
      el("h3", {}, short(r.name)),
      ...(r.problem ? [el("p", { class: "why" }, r.problem)] : []),
      r.changes.length ? el("ul", { class: "changes" }, ...r.changes.map((c) => el("li", {}, c))) : el("p", { class: "muted" }, r.problem ? "" : "It is as in the library."),
      ...(r.fields.length || r.looks ? [el("p", { class: "muted" }, `Of its own it has ${called([...r.fields, ...(r.looks ? ["its texts in other places or another look"] : [])], 99)}.`)] : []),
      ...(each ? [el("div", { class: "each" }, ...parts.map((p) => {
        const label = el("label", {}, tick(p.ids.every((id) => on.has(id)), p.name, (v) => set(p.ids, v)), p.name);
        label.addEventListener("pointerenter", () => p !== one && ((one = p), void compare()));
        return label;
      }))] : []),
    );
  };
  const compare = async (unit?: number) => {
    const mine = ++turn, id = one?.ids.find((i) => i) ?? null;
    drawing = null;
    const it = id && !(at?.problem && !at.changes.length) ? await invoke<Overlay>("draw_difference", { project: tab.path, id, unit }).catch((e) => void log(`error: ${e}`)) : null;
    if (mine !== turn || !box.open) return;
    drawing = it ?? null;
    paint(true);
  };
  const paint = (fit: boolean) => {
    view.classList.toggle("none-yet", !drawing);
    const units = drawing && drawing.units > 1 ? Array.from({ length: drawing.units }, (_, n) => n + 1) : [];
    sides.replaceChildren(
      ...([["here", "Here"], ["both", "Both"], ["there", "Library"]] as const).map(([id, name]) => button(name, { class: id, "aria-pressed": String(side === id) }, () => ((side = id), paint(false)))),
      ...units.map((u) => button(String.fromCharCode(64 + u), { class: `unit${drawing!.others.includes(u) ? " other" : ""}`, "aria-pressed": String(drawing!.unit === u), title: `Unit ${String.fromCharCode(64 + u)}${drawing!.others.includes(u) ? ", which is another" : ""}` }, () => void compare(u))),
    );
    sides.hidden = !drawing;
    if (!drawing) return void pane!.show(null);
    const [same, here, there] = [drawing.same, drawing.here, drawing.there].map((t) => readPart(t, project)) as [ReturnType<typeof readPart>, ReturnType<typeof readPart>, ReturnType<typeof readPart>];
    pane!.show(over(same, here, there, side));
    if (fit) pane!.fit();
  };

  const update = async () => {
    const ids = [...on], parts = chosen(rows ?? [], on, names), can = takable(rows ?? [], on);
    if (!ids.length) return;
    ok.disabled = true;
    why.textContent = await change(tab, "update_parts", { name: `Update ${called(parts, 1)}`, ids, take: { fields: can.fields.filter((f) => take.fields.has(f)), looks: can.looks && take.looks } });
    ok.disabled = false;
    if (!why.textContent) box.close();
  };
  box.addEventListener("keydown", (e) => {
    const step = ({ ArrowDown: 1, ArrowUp: -1 } as Record<string, number>)[e.key], rows = ordered();
    if (step && rows.length) show(rows[Math.max(0, Math.min(rows.length - 1, (at ? rows.indexOf(at) : -1) + step))]!);
    else if (e.key === " " && document.activeElement === list && at && !at.problem) set(at.ids, !at.ids.some((id) => on.has(id)));
    else if (e.key === "Enter" && !(e.target as HTMLElement).matches("button")) void update();
    else return;
    e.preventDefault();
    e.stopPropagation();
  });
  box.addEventListener("close", () => {
    turn++;
    box.remove();
  });
  box.append(
    el("h2", { id: "renew-title" }, "Update from Libraries"),
    el("div", { class: "halves" }, list, el("div", { class: "preview" }, el("div", { class: "views" }, view, sides), facts)),
    more,
    why,
    el("div", { class: "actions" }, el("label", { class: "fitting" }, all, "Show those that are the same too"), says, button("Cancel", {}, () => box.close()), ok),
  );
  draw();
  paint(false);
  $("body").append(box);
  box.showModal();
  list.focus();
  void invoke<Row[]>("compare_parts", { project: tab.path, ids: null }).then((found) => {
    if (!box.open) return;
    rows = found;
    on = begins(rows, about);
    draw();
    show(ordered().find((r) => about && r.ids.some((id) => about.includes(id))) ?? ordered()[0] ?? null);
    draw();
    log(`compared: ${rows.length} kinds of parts, ${rows.filter((r) => r.changes.length).length} differ, ${rows.filter((r) => r.problem).length} can't be`);
  }, (e) => {
    rows = [];
    draw();
    why.textContent = String(e);
  });
}

onRenew(openRenew);
