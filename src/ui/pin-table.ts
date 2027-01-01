// The pins of a symbol as a table, and a new symbol from the table of a datasheet.

import { invoke } from "@tauri-apps/api/core";
import { DOES, type Draft, filled, letterOf, type PinRow, rowsOf, SHAPES, type Side, sideOf, SIDES, type Thing, toSide, unitsOf } from "../symbol.ts";
import { parseLength } from "../units.ts";
import { el } from "./dom.ts";
import type { Editor } from "./editor.ts";
import { button, type Options } from "./props.ts";

type Pins = Editor<Draft, Thing>;
const neat = (v: number) => String(Math.round(v * 1e6) / 1e6);
const SIDE: Options = SIDES.map((s) => [s, s[0]!.toUpperCase() + s.slice(1)]);

/** A column: what a pin has there, and the pin with something else, or null if that can't be. */
interface Column {
  name: string;
  of: (p: Thing) => string;
  with: (p: Thing, text: string, all: readonly Thing[]) => Thing | null;
  /** To choose from. */
  from?: Options;
  /** Nothing in it is a fault. */
  missing?: (p: Thing) => boolean;
  wide: string;
}
const number = (apply: (p: Thing, v: number) => Thing) => (p: Thing, text: string) => {
  const v = parseLength(text, "mm");
  return v === null ? null : apply(p, Math.round(v * 1e6) / 1e6);
};
const chosen = (from: Options, apply: (p: Thing, v: string, all: readonly Thing[]) => Thing) => (p: Thing, text: string, all: readonly Thing[]) => {
  const wanted = text.trim().toLowerCase(), found = from.find(([v, name]) => v === wanted || name.toLowerCase() === wanted);
  return found ? apply(p, found[0], all) : null;
};
const COLUMNS: readonly Column[] = [
  { name: "Number", of: (p) => p.number, with: (p, number) => ({ ...p, number: number.trim() }), missing: (p) => !p.number, wide: "70px" },
  { name: "Name", of: (p) => p.name, with: (p, name) => ({ ...p, name: name.trim() }), wide: "minmax(110px, 1fr)" },
  { name: "Type", of: (p) => p.does, with: chosen(DOES, (p, does) => ({ ...p, does })), from: DOES, missing: (p) => p.does === "unspecified", wide: "132px" },
  { name: "Shape", of: (p) => p.shape, with: chosen(SHAPES, (p, shape) => ({ ...p, shape })), from: SHAPES, wide: "116px" },
  { name: "Side", of: (p) => sideOf(p.angle), with: chosen(SIDE, (p, side, all) => toSide(p, side as Side, all)), from: SIDE, wide: "76px" },
  { name: "X", of: (p) => neat(p.points[0]![0]), with: number((p, v) => ({ ...p, points: [[v, p.points[0]![1]]] })), wide: "64px" },
  { name: "Y", of: (p) => neat(p.points[0]![1]), with: number((p, v) => ({ ...p, points: [[p.points[0]![0], v]] })), wide: "64px" },
  { name: "Length", of: (p) => neat(p.length), with: number((p, length) => ({ ...p, length: Math.max(0, length) })), wide: "60px" },
];
const unitColumn = (most: number): Column => {
  const from: Options = [["0", "All"], ...Array.from({ length: most }, (_, n) => [String(n + 1), letterOf(n + 1)] as const)];
  return { name: "Unit", of: (p) => String(p.unit), with: chosen(from, (p, unit) => ({ ...p, unit: Number(unit) })), from, wide: "60px" };
};

const order = new Intl.Collator("en", { numeric: true }).compare;
let by = "Number", down = false;
/** What is being pasted, while that is open. */
let pasted: { text: string; rows: PinRow[]; notes: string[] } | null = null;
export const fromTable = () => void (pasted ??= { text: "", rows: [], notes: [] });
export const noTable = () => void (pasted = null);
/** The rows that are there, by the pins that they were made of. */
let rows: { key: string; pin: Thing; row: HTMLElement }[] = [], of: HTMLElement | null = null, columnsNow = "";

export function showPins(e: Pins, host: HTMLElement, drawn: () => void): void {
  if (pasted) return pasting(e, host, drawn);
  const { items, like } = e.draft, pins = items.map((pin, n) => ({ key: `i${n}`, pin })).filter(({ pin }) => pin.kind === "pin" && pin.style < 2), most = unitsOf(e.draft);
  const columns = most > 1 ? [...COLUMNS.slice(0, 5), unitColumn(most), ...COLUMNS.slice(5)] : COLUMNS, sort = columns.find((c) => c.name === by) ?? columns[0]!;
  const all = pins.sort((a, b) => order(sort.of(a.pin), sort.of(b.pin)) * (down ? -1 : 1) || order(a.pin.number, b.pin.number));
  const put = (key: string, pin: Thing) => e.change({ ...e.draft, items: e.draft.items.map((i, n) => (`i${n}` === key ? pin : i)) });

  const cell = (key: string, pin: Thing, column: Column) => {
    const name = `${key} ${column.name}`, label = `${column.name} of pin ${pin.number}`;
    const input = column.from
      ? Object.assign(el("select", { name, "aria-label": label }, ...column.from.map(([v, text]) => el("option", { value: v }, text))) as HTMLSelectElement, { value: column.of(pin) })
      : Object.assign(el("input", { name, "aria-label": label, autocomplete: "off", spellcheck: "false" }) as HTMLInputElement, { value: column.of(pin) });
    if (column.missing?.(pin)) input.setAttribute("aria-invalid", "true");
    input.addEventListener("change", () => {
      const next = column.with(pin, input.value, e.draft.items);
      if (next) put(key, next);
      else input.value = column.of(pin);
    });
    // Several cells at once go into those below and beside it.
    input.addEventListener("paste", (event) => {
      const lines = (event as ClipboardEvent).clipboardData?.getData("text/plain").replace(/\r?\n$/, "").split(/\r?\n/).map((l) => l.split("\t")) ?? [];
      if (lines.length < 2 && (lines[0]?.length ?? 0) < 2) return;
      event.preventDefault();
      const from = all.findIndex((p) => p.key === key), first = columns.indexOf(column), now = [...e.draft.items];
      lines.forEach((cells, n) => {
        const at = all[from + n] && Number(all[from + n]!.key.slice(1));
        if (at === undefined) return;
        cells.forEach((text, k) => (now[at] = columns[first + k]?.with(now[at]!, text, now) ?? now[at]!));
      });
      e.change({ ...e.draft, items: now });
    });
    return input;
  };
  const make = (key: string, pin: Thing) => {
    const hidden = Object.assign(el("input", { type: "checkbox", "aria-label": `Pin ${pin.number} is hidden`, name: `${key} hidden` }) as HTMLInputElement, { checked: pin.hidden });
    hidden.addEventListener("change", () => put(key, { ...pin, hidden: hidden.checked }));
    return el("div", { class: "row", role: "row" }, ...columns.map((c) => cell(key, pin, c)), hidden);
  };

  const same = of === host && columnsNow === columns.map((c) => c.name).join() && rows.length === all.length && rows.every((r, n) => r.key === all[n]!.key) && host.querySelector(".pin-table");
  if (same) {
    const on = document.activeElement?.getAttribute("name");
    for (const r of rows) {
      const { pin } = all.find((p) => p.key === r.key)!;
      if (pin === r.pin) continue;
      const row = make(r.key, pin);
      r.row.replaceWith(row);
      Object.assign(r, { pin, row });
    }
    if (on && !document.activeElement?.hasAttribute("name")) host.querySelector<HTMLInputElement>(`[name="${on}"]`)?.focus();
    return;
  }
  [of, columnsNow] = [host, columns.map((c) => c.name).join()];
  rows = all.map(({ key, pin }) => ({ key, pin, row: make(key, pin) }));
  const head = el("div", { class: "row head", role: "row" }, ...columns.map((c) => button(c.name + (c.name === sort.name ? (down ? " ↓" : " ↑") : ""), { class: "link" }, () => {
    [by, down] = [c.name, by === c.name && !down];
    of = null;
    showPins(e, host, drawn);
  })), el("span", {}, "Hidden"));
  const table = el("div", { class: "pin-table", role: "table", "aria-label": "Pins" }, head, ...rows.map((r) => r.row));
  table.style.setProperty("--columns", [...columns.map((c) => c.wide), "52px"].join(" "));
  const arrange = button("Arrange around a Box", { title: "Draws the body anew, with the pins sorted on the sides that they have here" }, () => void box(e, rowsOf(e.draft), drawn));
  arrange.disabled = !all.length || like !== null;
  const paste = button("From a Table…", { title: "Pins from a datasheet, a spreadsheet or a CSV file" }, () => (fromTable(), showPins(e, host, drawn)));
  paste.disabled = like !== null;
  host.replaceChildren(
    el("div", { class: "bar" }, el("span", { class: "muted grow" }, all.length ? `${all.length} pin${all.length === 1 ? "" : "s"}` : like ? `It has the pins of ${like}.` : "It has no pins yet. Copy the table from its datasheet, and put it in here."), arrange, paste),
    ...(all.length ? [table] : []),
  );
}

async function box(e: Pins, rows: PinRow[], drawn: () => void): Promise<void> {
  try {
    const draft = await invoke<Draft>("box_symbol", { draft: e.draft, rows });
    noTable();
    e.change(draft, []);
    drawn();
  } catch (why) {
    e.say(String(why));
  }
}

function pasting(e: Pins, host: HTMLElement, drawn: () => void): void {
  of = null;
  const close = () => (noTable(), showPins(e, host, drawn)), there = e.draft.items.some((i) => i.kind === "pin");
  const input = Object.assign(el("textarea", { class: "paste", spellcheck: "false", "aria-label": "The table", placeholder: "Paste the table of its pins here, from a datasheet, a spreadsheet or a CSV file:\n\nPin   Name   Type\n1     VDD    Power\n2     PA0    I/O" }) as HTMLTextAreaElement, { value: pasted!.text });
  const found = el("div", { class: "found" }), make = button("", { class: "primary" }, () => void box(e, pasted!.rows, drawn));
  const names = button("Only Names and Types", { title: "For the pins that are there already, by their numbers" }, () => {
    const { draft, done, left } = filled(e.draft, pasted!.rows);
    noTable();
    e.change(draft);
    if (left.length) e.say(`${done} of the pins got what the table says. There is no pin ${left.slice(0, 8).join(", ")}${left.length > 8 ? " …" : ""}.`);
  });
  names.hidden = !there;
  const units = (r: PinRow[]) => new Set(r.map((p) => p.unit)).size;
  const say = () => {
    const { rows: all, notes, text } = pasted!;
    make.disabled = names.disabled = !all.length;
    make.textContent = all.length ? `Make ${there ? "It Anew" : "the Symbol"} with ${all.length} Pin${all.length === 1 ? "" : "s"}` : "Make the Symbol";
    const more = units(all) > 1, title = (v: string, from: Options) => from.find(([k]) => k === v)?.[1] ?? "";
    found.replaceChildren(
      ...(text.trim() && !all.length ? [el("p", { class: "why" }, "There are no pins in that.")] : []),
      ...notes.map((n) => el("p", { class: "why" }, n)),
      ...(all.length ? [el("div", { class: "pin-table read" }, el("div", { class: "row head" }, ...["Number", "Name", "Type", ...(more ? ["Unit"] : []), "Side"].map((t) => el("span", {}, t))), ...all.slice(0, 400).map((r) => el("div", { class: "row" }, el("span", {}, r.number), el("span", {}, r.name), el("span", r.does === "unspecified" ? { class: "why" } : {}, title(r.does, DOES)), ...(more ? [el("span", {}, r.unit ? letterOf(r.unit) : "All")] : []), el("span", { class: "muted" }, title(r.side, SIDE) || "Where it goes best"))))] : []),
    );
    (found.querySelector(".pin-table") as HTMLElement | null)?.style.setProperty("--columns", `80px 1fr 130px ${more ? "50px " : ""}130px`);
  };
  let turn = 0;
  input.addEventListener("input", async () => {
    const mine = ++turn, text = input.value, table = await invoke<{ rows: PinRow[]; notes: string[] }>("pins_in", { text });
    if (mine !== turn || !pasted) return;
    pasted = { text, ...table };
    say();
  });
  input.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    close();
  });
  host.replaceChildren(input, found, el("div", { class: "bar" }, el("span", { class: "muted grow" }, "Supplies go to the top, grounds to the bottom, inputs to the left and outputs to the right. A column “Side” or “Unit” counts too."), button("Back", {}, close), names, make));
  say();
  input.focus();
}
