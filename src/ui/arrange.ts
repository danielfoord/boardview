// Asks how several of the same are to be arranged.

import { type Arrangement, count, MOST } from "../array.ts";
import { amount, parseLength } from "../units.ts";
import { $, el } from "./dom.ts";
import { measure } from "./grid.ts";

/** What was used last, for the next time. Lengths are for each drawing anew: they depend on what it is about. */
const last = { kind: "rows" as "rows" | "circle", columns: "3", rows: "1", around: "6", turned: true };

/** `right` and `down` are what is suggested from one to the next. On a sheet nothing can be turned by any angle. */
export function askArrangement(right: number, down: number, schematic: boolean): Promise<Arrangement | null> {
  return new Promise((resolve) => {
    const box = el("dialog", { class: "dialog", "aria-labelledby": "array-title" }) as HTMLDialogElement, { unit } = measure;
    let done: Arrangement | null = null;
    const input = (value: string) => Object.assign(el("input", { autocomplete: "off", spellcheck: "false" }) as HTMLInputElement, { value });
    const columns = input(last.columns), rows = input(last.rows), across = input(amount(right, unit)), along = input(amount(down, unit)), around = input(last.around), radius = input(amount(Math.max(right, down) * 2, unit));
    const turned = Object.assign(el("input", { type: "checkbox" }) as HTMLInputElement, { checked: last.turned && !schematic });
    const why = el("p", { class: "why", role: "alert" }), grid = el("div", { class: "rows" }), circle = el("div", { class: "rows" });
    const row = (label: string, field: HTMLInputElement) => {
      field.id = `array-${label.toLowerCase().replace(/\W+/g, "-")}`;
      return [el("label", { for: field.id }, label), field];
    };
    grid.append(...row("Columns", columns), ...row("Rows", rows), ...row(`Column to column (${unit})`, across), ...row(`Row to row (${unit})`, along));
    circle.append(...row("How many", around), ...row(`Radius (${unit})`, radius), ...(schematic ? [] : [el("span"), el("label", { class: "check" }, turned, "Turn each one with the circle")]));
    const kinds = (["rows", "circle"] as const).map((kind) => {
      const radio = Object.assign(el("input", { type: "radio", name: "array-kind" }) as HTMLInputElement, { checked: last.kind === kind });
      radio.addEventListener("change", () => show(kind));
      return el("label", {}, radio, kind === "rows" ? "Rows and columns" : "Around a circle");
    });
    const show = (kind: typeof last.kind) => {
      last.kind = kind;
      grid.hidden = kind !== "rows";
      circle.hidden = kind !== "circle";
      why.textContent = "";
    };
    show(last.kind);
    const read = (): Arrangement | string => {
      const whole = (f: HTMLInputElement) => (/^\s*\d+\s*$/.test(f.value) ? Number(f.value) : 0), far = (f: HTMLInputElement) => parseLength(f.value, unit);
      const all = last.kind === "rows" ? { columns: whole(columns), rows: whole(rows), right: far(across), down: far(along) } : { around: whole(around), radius: far(radius), turned: turned.checked && !schematic };
      if (Object.values(all).includes(null)) return "Type a length, such as 12.7, 500 mil or 0.5 in";
      const n = count(all as Arrangement);
      return !n ? "Type how many there are to be, such as 3" : n > MOST ? `That is ${n.toLocaleString("en-GB")}. At most ${MOST.toLocaleString("en-GB")} can be made at once` : n < 2 ? "That is only one" : (all as Arrangement);
    };
    const ok = el("button", { class: "primary" }, "Arrange"), cancel = el("button", { type: "button" }, "Cancel"), form = el("form", { method: "dialog" });
    form.addEventListener("submit", (e) => {
      const said = read();
      if (typeof said === "string") return e.preventDefault(), void (why.textContent = said);
      Object.assign(last, { columns: columns.value, rows: rows.value, around: around.value, ...(schematic ? {} : { turned: turned.checked }) });
      done = said;
    });
    cancel.addEventListener("click", () => box.close());
    form.append(el("h2", { id: "array-title" }, "Arrange several of them"), el("div", { class: "choice" }, ...kinds), grid, circle, why, el("div", { class: "actions" }, cancel, ok));
    box.append(form);
    box.addEventListener("close", () => {
      box.remove();
      resolve(done);
    });
    $("body").append(box);
    box.showModal();
    (last.kind === "rows" ? columns : around).select();
  });
}
