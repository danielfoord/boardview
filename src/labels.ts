// What labels can be, which names are offered for a new one, and the next one after it.
import type { Some } from "./placing.ts";

/** As the library in Rust has them. */
export type Reach = "sheet" | "all" | "above" | "class";
export interface Label {
  reach: Reach;
  /** The name of the net, or of the net class. */
  text: string;
  shape: string;
}
export const REACHES: readonly (readonly [reach: Reach, name: string, about: string])[] = [
  ["sheet", "This sheet", "The name counts on this sheet"],
  ["all", "Whole project", "The name counts on every sheet"],
  ["above", "Sheet above", "On the sheet above it becomes a pin of this one"],
  ["class", "Net class", "Puts the net into a net class. It gives it no name"],
];
const WAYS = [["input", "Input"], ["output", "Output"], ["bidirectional", "Both ways"], ["tri_state", "Tri-state"], ["passive", "Passive"]] as const;
/** The first is the usual one. */
export const SHAPES: Readonly<Record<Reach, readonly (readonly [shape: string, name: string])[]>> = {
  sheet: [], all: WAYS, above: WAYS, class: [["round", "Circle"], ["dot", "Dot"], ["diamond", "Diamond"], ["rectangle", "Rectangle"]],
};
/** The shape that it has as another kind: the same one, if there is such a one. */
export const shapeFor = (reach: Reach, shape: string): string => (SHAPES[reach].some(([s]) => s === shape) ? shape : (SHAPES[reach][0]?.[0] ?? ""));

/** A place where a net is named, as the library says it. */
export interface Named {
  kind: "sheet-pin" | "above" | "label" | "supply" | "power" | "global";
  text: string;
  net: string;
  file: string;
  /** The ids down to the sheet, and its names, such as "/Left/". */
  place: string;
  sheet: string;
  id: string;
  at: [number, number];
  part: string | null;
}
export interface Names {
  said: Named[];
  classes: string[];
  /** What buses call their nets, each with the ids down to the sheet. */
  members: [place: string, name: string][];
}
/** "{slash}" is how a slash in a name is written, so that it isn't one between sheets. */
export const plain = (name: string): string => name.replaceAll("{slash}", "/");

/** The next name: with the last number in it one higher, and as many digits. Null if it has none. Of a group that is before its nets. */
export function raised(name: string): string | null {
  const group = /(?<![~_^$])\{(?!slash\})/.exec(name);
  if (group) {
    const before = raised(name.slice(0, group.index));
    return before && before + name.slice(group.index);
  }
  if (/\[\d+\.\.\d+\]/.test(name)) return null;
  const found = /^(.*?)(\d+)(\D*)$/s.exec(name);
  if (!found) return null;
  const [, before, number, after] = found;
  // That of D9 is D10, and that of D09 is too.
  return before + (BigInt(number!) + 1n).toString().padStart(number!.length, "0") + after;
}

export interface Offer {
  text: string;
  about: string;
}
export const order = new Intl.Collator("en", { numeric: true }).compare;
const MOST = 200;
/** Where a name comes from, those that are more likely first. */
function sources({ said, classes, members }: Names, reach: Reach, place: string): [about: string, texts: string[]][] {
  const of = (is: (n: Named) => boolean) => said.filter(is).map((n) => plain(n.text));
  const all = (n: Named) => n.kind === "power" || n.kind === "global", here = (n: Named) => n.place === place && n.kind !== "sheet-pin";
  if (reach === "class") return [["Net class", classes]];
  const global: [string, string[]][] = [["Supply of the project", of((n) => n.kind === "power")], ["On the whole project", of((n) => n.kind === "global")]];
  if (reach === "all") return [...global, ["On this sheet", of(here)]];
  const inBus: [string, string[]] = ["In a bus on this sheet", members.filter(([on]) => on === place).map(([, name]) => plain(name))];
  if (reach === "sheet") return [["On this sheet", of((n) => here(n) && !all(n))], ["On this sheet, and on the whole project", of((n) => here(n) && all(n))], inBus];
  // A sheet is drawn on the one whose ids are all but the last of its own.
  const cut = place.lastIndexOf("/"), pins = said.filter((n) => n.kind === "sheet-pin" && n.place === place.slice(0, cut) && n.id === place.slice(cut + 1)).map((n) => plain(n.text));
  const inside = new Set(of((n) => here(n) && n.kind === "above"));
  return [["Pin of this sheet, without a label here", pins.filter((p) => !inside.has(p))], ["On this sheet", of(here)]];
}
/** The names that there are for a label on a sheet, for what was typed so far. */
export function offers(names: Names, reach: Reach, place: string, typed: string): Offer[] {
  const found = new Map<string, Offer>(), want = typed.trim().toLowerCase();
  for (const [about, texts] of sources(names, reach, place)) for (const text of [...new Set(texts)].sort(order)) if (!found.has(text)) found.set(text, { text, about });
  const all = [...found.values()].filter((o) => o.text.toLowerCase().includes(want));
  // Those that begin with it come first.
  return [...all.filter((o) => o.text.toLowerCase().startsWith(want)), ...all.filter((o) => !o.text.toLowerCase().startsWith(want))].slice(0, MOST);
}

/** What the user may not expect of a name. */
export function doubt({ said }: Names, { reach, text }: Pick<Label, "reach" | "text">, place: string): string {
  const same = said.filter((n) => plain(n.text) === text.trim()), all = same.find((n) => n.kind === "power" || n.kind === "global");
  if (reach === "sheet" && all && !same.some((n) => n.place === place && n.kind !== "sheet-pin")) return `There is a ${all.kind === "power" ? "supply" : "label for the whole project"} with this name, but not on this sheet. This label isn't connected to it.`;
  if (reach === "above") {
    const cut = place.lastIndexOf("/");
    if (cut <= 0) return "No sheet is above this one.";
    if (text.trim() && !same.some((n) => n.kind === "sheet-pin" && n.place === place.slice(0, cut) && n.id === place.slice(cut + 1))) return "On the sheet above, this one has no such pin yet.";
  }
  return "";
}

/** Labels one after the other. With `counts` the number in the name goes up with each. */
export class Labels {
  private label: Label;
  private counts: boolean;
  private textOf: (label: Label) => Promise<string>;

  /** `textOf` has it as KiCad's text, to paste. */
  constructor(label: Label, counts: boolean, textOf: (label: Label) => Promise<string>) {
    this.label = label;
    this.counts = counts;
    this.textOf = textOf;
  }
  async first(): Promise<Some> {
    return { text: await this.textOf(this.label), name: this.label.text, faces: this.label.reach === "sheet" ? undefined : "away" };
  }
  next(): Promise<Some> {
    this.label = { ...this.label, text: (this.counts && raised(this.label.text)) || this.label.text };
    return this.first();
  }
}
