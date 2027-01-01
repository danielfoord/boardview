// The fields of what is being edited, beside its drawing. Each says what it has, or nothing if several have different ones.

import { amount, parseLength } from "../units.ts";
import { el } from "./dom.ts";

export type Options = readonly (readonly [value: string, name: string])[];
const DIFFERENT = "Different";

const row = (label: string, input: HTMLElement, set: Record<string, string> = {}): HTMLElement => {
  input.setAttribute("name", label);
  return el("label", { class: "prop", ...set }, el("span", {}, label), input);
};

export function text(label: string, value: string | null, apply: (value: string) => void, set: Record<string, string> = {}): HTMLElement {
  const input = Object.assign(el("input", { autocomplete: "off", spellcheck: "false", ...(value === null && { placeholder: DIFFERENT }), ...set }) as HTMLInputElement, { value: value ?? "" });
  input.addEventListener("change", () => apply(input.value));
  return row(label, input);
}

/** Text of more than one line. */
export function long(label: string, value: string | null, apply: (value: string) => void): HTMLElement {
  const input = Object.assign(el("textarea", { rows: "3", spellcheck: "false", ...(value === null && { placeholder: DIFFERENT }) }) as HTMLTextAreaElement, { value: value ?? "" });
  input.addEventListener("change", () => apply(input.value));
  return row(label, input);
}

/** A length in millimetres, or typed in another unit. */
export function size(label: string, value: number | null, apply: (value: number) => void, { least = -Infinity, unit = "mm", title = "" } = {}): HTMLElement {
  const said = value === null ? "" : unit === "mm" ? amount(value, "mm").replace(/\.?0+$/, "") || "0" : String(value);
  const input = Object.assign(el("input", { inputmode: "decimal", autocomplete: "off", spellcheck: "false", title: title || (unit === "mm" ? "In millimetres, or with a unit: 50 mil, 0.1 in" : ""), ...(value === null && { placeholder: DIFFERENT }) }) as HTMLInputElement, { value: said });
  input.addEventListener("change", () => {
    const now = parseLength(input.value, "mm");
    if (now === null || now < least) return void (input.value = said);
    apply(Math.round(now * 1e6) / 1e6);
  });
  return row(label, el("span", { class: "sized" }, input, el("span", { class: "muted" }, unit)));
}

export function pick(label: string, value: string | null, options: Options, apply: (value: string) => void): HTMLElement {
  const known = value !== null && options.some(([v]) => v === value);
  const select = el("select", {}, ...(known ? [] : [el("option", { value: value ?? "", disabled: "" }, value || DIFFERENT)]), ...options.map(([v, name]) => el("option", { value: v }, name))) as HTMLSelectElement;
  select.value = value ?? "";
  select.addEventListener("change", () => apply(select.value));
  return row(label, select);
}

export function tick(label: string, value: boolean | null, apply: (value: boolean) => void): HTMLElement {
  const input = Object.assign(el("input", { type: "checkbox", name: label }) as HTMLInputElement, { checked: value === true, indeterminate: value === null });
  input.addEventListener("change", () => apply(input.checked));
  return el("label", { class: "prop check" }, input, el("span", {}, label));
}

export const button = (label: string, set: Record<string, string>, then: () => void): HTMLButtonElement => {
  const b = el("button", { type: "button", ...set }, label) as HTMLButtonElement;
  b.addEventListener("click", then);
  return b;
};

/** What all of them have, or null. */
export const common = <T, V>(all: readonly T[], of: (t: T) => V): V | null => (all.length && all.every((t) => of(t) === of(all[0]!)) ? of(all[0]!) : null);

/** Puts other fields in the place of those that are there, and goes on in the one that was used. */
export function refill(host: HTMLElement, inside: (Node | string)[]): void {
  const on = document.activeElement as HTMLInputElement | null, name = on && host.contains(on) ? (on.closest("[name]")?.getAttribute("name") ?? null) : null, top = host.scrollTop;
  host.replaceChildren(...inside);
  host.scrollTop = top;
  if (name === null) return;
  const next = [...host.querySelectorAll<HTMLElement>("[name]")].find((e) => e.getAttribute("name") === name);
  const field = next?.matches("input, select, textarea") ? next : next?.querySelector<HTMLElement>("input");
  field?.focus();
  if (field instanceof HTMLInputElement && field.type !== "checkbox") field.select();
}
