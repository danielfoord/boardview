// Changing the fields of parts in the details.

import { invoke } from "@tauri-apps/api/core";
import type { Project } from "../project.ts";
import { ALWAYS, columnsOf, common, fixed, nameOf, refsOf, type Row, rowsOf, valueOf, type Written, wrong } from "../table.ts";
import { el } from "./dom.ts";
import { page, shown, type Tab } from "./shown.ts";

/** `name` is what the change is called. `id` is the footprint that is meant, if there are several with that reference. */
export type FieldChange = { name: string; sets: { ids: string[]; field: string; value: string }[] } | { name: string; was: string; now: string; id?: string | undefined };

let change: (tab: Tab, what: FieldChange) => Promise<void> = async () => {};
/** Who makes the changes. */
export const onFieldChange = (then: typeof change) => void (change = then);

/** As they are in the files, of some symbols and footprints or of all. */
export const written = async (tab: Tab, ids?: string[]): Promise<Written> => new Map(await invoke<[id: string, fields: [string, string][]][]>("fields", { project: tab.path, ids }));
/** The version on the disk is only there to look at. */
export const canChange = () => page.canEdit && shown.project !== null && !shown.mine;

const referencesOf = ({ sheets, board }: Project) => new Set([...sheets, ...(board ? [board] : [])].flatMap((d) => d.parts.map((p) => p.ref)));

/** Gives a field of these a value, or says what is wrong with it. `id` is the one that was clicked. */
export function setField(tab: Tab, rows: readonly Row[], field: string, text: string, id?: string): string | undefined {
  const value = field === "Reference" || field === "Footprint" ? text.trim() : text;
  const why = wrong(field, value, rows, tab.project ? referencesOf(tab.project) : new Set());
  if (why) return why;
  if (rows.every((r) => valueOf(r, field) === value)) return;
  if (field === "Reference") void change(tab, { name: `${rows[0]!.ref} to ${value}`, was: rows[0]!.ref, now: value, id });
  else void change(tab, { name: nameOf(field, refsOf(rows)), sets: [{ ids: [...new Set(rows.flatMap((r) => r.ids))], field, value }] });
  return;
}

/** What to know about a change before it is made. */
export function noteOn(field: string, rows: readonly Row[]): string {
  if (field === "Reference") return "";
  const meant = new Set(rows.map((r) => r.ref)), others = refsOf(rows).filter((r) => !meant.has(r));
  return [
    ...(others.length ? [`Also for ${others.length > 3 ? `${others.length} more parts` : others.join(", ")}, on the same sheet used again`] : []),
    ...(field === "Footprint" && rows.some((r) => r.placed) ? ["Only in the schematic. The board gets it once it is updated from there, for now in KiCad"] : []),
  ].join(". ");
}

/** What shows when several have different values. */
const DIFFERENT = "Different";

/**
 * Has a value change with a click. `text` is what to type on, or null if it differs, and `apply` says what is wrong with
 * what was typed, or does it. `note` is said below while it is open.
 */
export function typed(dd: HTMLElement, name: string, text: string | null, apply: (value: string) => string | void, note = ""): void {
  const b = el("button", { class: `value${text === null || !dd.textContent ? " muted" : ""}`, title: `Change ${name}` }, text === null ? DIFFERENT : dd.textContent || "–");
  b.addEventListener("click", () => {
    const input = el("input", { "aria-label": name, spellcheck: "false", autocomplete: "off", ...(text === null ? { placeholder: DIFFERENT } : {}) }) as HTMLInputElement, below = el("div", { class: "muted" }, note);
    input.value = text ?? "";
    below.hidden = !note;
    let open = true;
    const end = (does: boolean) => {
      if (!open) return;
      const why = does && input.value !== (text ?? "") ? apply(input.value) : undefined;
      if (why) {
        input.setAttribute("aria-invalid", "true");
        below.textContent = why;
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

/** As if the value of this field had been clicked in the details. */
export const openField = (name: string): void => document.querySelector<HTMLElement>(`#detail dt[data-field="${name}"] + dd button.value`)?.click();

const fact = (name: string, value: string | null) => [el("dt", { "data-field": name }, name), el("dd", value === null ? { class: "muted" } : {}, value ?? DIFFERENT)];

/** A button that becomes the name and the value of a field that isn't there yet. */
function adding(names: string[], has: string[], apply: (name: string, value: string) => void): HTMLElement {
  const host = el("div", { class: "pins adding" }), b = el("button", { class: "link" }, "Add a Field…");
  b.addEventListener("click", () => {
    const input = (label: string, set = {}) => el("input", { "aria-label": label, placeholder: label, spellcheck: "false", autocomplete: "off", ...set }) as HTMLInputElement;
    const list = el("datalist", { id: "field-names" }, ...names.filter((n) => !has.includes(n)).map((n) => el("option", { value: n })));
    const name = input("Name", { list: "field-names" }), value = input("Value"), why = el("div", { class: "why", role: "alert" });
    const end = () => {
      const called = name.value.trim(), there = has.find((h) => h.toLowerCase() === called.toLowerCase());
      why.textContent = !called ? "Type the name of the field first" : there ? `There is a ${there} already` : "";
      if (why.textContent) return name.focus();
      if (!value.value) return value.focus();
      host.replaceChildren(b);
      apply(called, value.value);
    };
    for (const field of [name, value])
      field.addEventListener("keydown", (e) => {
        if (e.key === "Enter") end();
        else if (e.key === "Escape") host.replaceChildren(b), b.focus();
        else return;
        e.stopPropagation();
      });
    host.replaceChildren(name, value, why, list);
    name.focus();
  });
  host.append(b);
  return host;
}

/**
 * The fields of the parts that are selected, with `between` after those that matter most. They can be changed as soon as the app
 * has said how they are in the files. `id` is the symbol or footprint that was clicked.
 */
export function fieldsOf(refs: string[], between: [string, string | HTMLElement | undefined][], id?: string): HTMLElement[] {
  const tab = shown, project = tab.project!, wanted = new Set(refs), host = el("dl", { class: "facts" }), after = el("div");
  const draw = (rows: Row[], can: boolean) => {
    const value = (field: string) => common(rows.map((r) => valueOf(r, field))), names = columnsOf(rows), top = ["Value", "Footprint"];
    const row = (field: string) => {
      const said = value(field);
      // What is empty only shows where it can be filled in.
      if (said === "" && !can) return [];
      const [dt, dd] = fact(field, said) as [HTMLElement, HTMLElement];
      if (can && !fixed(field, rows)) typed(dd, field, said, (text) => setField(tab, rows, field, text, id), noteOn(field, rows));
      return [dt, dd];
    };
    host.replaceChildren(
      ...(can && rows.length === 1 ? row("Reference") : []),
      ...(can || rows.length > 1 || page.canEdit ? row("Value") : []),
      ...row("Footprint"),
      ...between.filter(([, v]) => v).flatMap(([k, v]) => [el("dt", {}, k), el("dd", {}, v!)]),
      ...names.filter((n) => n !== "Reference" && !top.includes(n)).flatMap(row),
    );
    return names;
  };
  const rows = rowsOf(project, new Map(), wanted);
  draw(rows, false);
  if (!canChange() || !rows.length) return [host, after];
  written(tab, [...new Set(rows.flatMap((r) => r.ids))]).then(
    (known) => {
      if (tab.project !== project) return;
      const rows = rowsOf(project, known, wanted), has = draw(rows, true);
      const all = columnsOf(rowsOf(project, new Map())).filter((n) => !ALWAYS.includes(n));
      after.replaceChildren(adding(all, has, (name, value) => void setField(tab, rows, name, value)));
    },
    (why) => after.replaceChildren(el("p", { class: "pins muted" }, String(why))),
  );
  return [host, after];
}
