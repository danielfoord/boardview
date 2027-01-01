// The form for the measurements of a part, as its datasheet has them. What they make shows at once.

import { invoke } from "@tauri-apps/api/core";
import { type Mark, type Measures, type Pattern, type Range, rangeOf, renamed, SAMPLES } from "../footprint.ts";
import { amount } from "../units.ts";
import { el } from "./dom.ts";
import type { Editor } from "./editor.ts";
import { button, count, type Options, pick, size, text, tick } from "./props.ts";

const KINDS: Options = [["two", "Two ends"], ["rows", "Leads at two sides"], ["sides", "Leads at four sides"], ["holes", "Pins through the board"], ["balls", "A grid of balls"]];
/** What a distance between pads is measured from. */
const FROM: Options = [["middle", "Middle to middle"], ["outside", "Outside to outside"], ["inside", "Inside to inside"]];
const neat = (v: number) => amount(v, "mm").replace(/\.?0+$/, "") || "0";
const written = ([a, b]: Range) => (b ? (a === b ? neat(a) : `${neat(a)} – ${neat(b)}`) : "");

/** Gives the panel for it. `done` goes back to the usual one. */
export function measuring(e: Editor<Pattern, Mark>, done: () => void): () => Node[] {
  const tag = {};
  /** The datasheet's own pads are used. */
  let it: Measures = structuredClone(SAMPLES.sides!), own = false, from = "middle", given: { pad: [number, number]; apart: [number, number] } = { pad: [0.3, 0.8], apart: [3, 3] }, called = "", turn = 0;
  const had = e.draft.items.length > 1;

  const make = async () => {
    const mine = ++turn, far = (v: number) => (from === "middle" ? v : from === "outside" ? v - given.pad[1] : v + given.pad[1]);
    const measures: Measures = { ...it, ...(own ? { pad: given.pad, apart: [far(given.apart[0]), far(given.apart[1])] } : {}) };
    try {
      const made = await invoke<{ draft: Pattern; name: string }>("measured_footprint", { draft: e.draft, measures });
      if (mine !== turn) return;
      // It is called by its measurements until the user has another name for it.
      const named = !made.draft.name || made.draft.name === called ? renamed(made.draft, made.name) : made.draft;
      called = made.name;
      e.change(named, [], tag);
    } catch (why) {
      e.say(String(why));
    }
  };
  const set = (more: Partial<Measures>) => ((it = { ...it, ...more }), void make());
  /** A measurement with the least and the most that it can be. */
  const range = (label: string, now: Range, apply: (v: Range) => void, { title = "", none = false } = {}) =>
    text(label, written(now), (said) => {
      const v = rangeOf(said);
      if (v && (v[1] > 0 || none)) apply(v);
      else e.say(v ? `${label}: it has to be more than 0.` : `${label}: write one number, the least and the most, or 3.0 ±0.1.`), e.again();
    }, { placeholder: none ? "None" : "2.9 – 3.1", title: title || "In millimetres: 3, 2.9 – 3.1 or 3.0 ±0.1. Or with a unit at the end" });
  const both = <K extends "body" | "span" | "lead">(key: K, n: 0 | 1, v: Range) => set({ [key]: it[key].map((o, k) => (k === n ? v : o)) } as Partial<Measures>);
  const number = (label: string, v: number, apply: (v: number) => void, title = "") => size(label, v, apply, { least: 0, title });

  void make();
  return () => {
    const { kind } = it, leads = kind === "rows" || kind === "sides", flat = kind !== "holes" && kind !== "balls", heat = it.thermal[0] > 0;
    return [
      el("h3", {}, "From Measurements"),
      ...(had ? [el("p", { class: "note" }, "This takes the place of its pads and of what is drawn. You can undo it.")] : []),
      pick("It has", kind, KINDS, (k) => ((it = structuredClone(SAMPLES[k]!)), (own = false), (given = k === "two" ? { pad: [0.9, 0.8], apart: [1.6, 0] } : k === "rows" ? { pad: [0.6, 1.5], apart: [5.4, 0] } : { pad: [0.3, 0.8], apart: [3, 3] }), void make())),
      ...(kind === "holes" ? [count("Columns", it.across, (across) => set({ across, count: across === 2 ? it.count : "across" }), { most: 50 }), count("Pins in each", it.pins, (pins) => set({ pins }), { most: 200 })]
        : kind === "balls" ? [count("Columns", it.across, (across) => set({ across }), { most: 60 }), count("Rows", it.pins, (pins) => set({ pins }), { most: 60 })]
        : kind === "two" ? [] : [count("Pins", it.pins, (pins) => set({ pins }), { most: 1000 })]),
      ...(kind === "sides" ? [count("Of these on top", it.across || Math.floor(it.pins / 4), (v) => set({ across: v === Math.floor(it.pins / 4) ? 0 : v }), { most: 250, least: 0 })] : []),
      ...(kind === "two" ? [] : [number("Pitch", it.pitch, (pitch) => set({ pitch }), "From the middle of a pin to that of the next")]),
      ...(kind === "holes" && it.across > 1 ? [number("Between columns", it.between || it.pitch, (between) => set({ between }))] : []),
      ...(kind === "holes" && it.across === 2 ? [pick("Numbers go", it.count, [["around", "Around, as on a chip"], ["across", "From side to side"]], (c) => set({ count: c }))] : []),
      el("h3", {}, "Body"),
      range(kind === "two" ? "Body length" : "Body width", it.body[0], (v) => both("body", 0, v)), range(kind === "two" ? "Body width" : "Body length", it.body[1], (v) => both("body", 1, v)),
      ...(kind === "two" ? [tick("The first end is marked", it.marked, (marked) => set({ marked }))] : []),
      el("h3", {}, flat ? "Pads" : kind === "holes" ? "Pins" : "Balls"),
      ...(flat ? [pick("From", own ? "own" : "part", [["part", "The part's leads"], ["own", "The datasheet's pads"]], (v) => ((own = v === "own"), void make()))] : []),
      ...(!flat ? [range("Diameter", it.lead[0], (v) => both("lead", 0, v), { title: kind === "holes" ? "Of a square pin from corner to corner" : "" }), number("Pad", it.pad[0], (v) => set({ pad: [v, v] }), "0 is as large as is usual")]
        : own ? [
            number("Pad width", given.pad[0], (v) => ((given.pad[0] = v), void make())), number("Pad length", given.pad[1], (v) => ((given.pad[1] = v), void make()), "Towards the middle of the part"),
            number(kind === "sides" ? "Left to right" : "Apart", given.apart[0], (v) => ((given.apart[0] = v), void make())), ...(kind === "sides" ? [number("Top to bottom", given.apart[1], (v) => ((given.apart[1] = v), void make()))] : []),
            pick("That is", from, FROM, (v) => ((from = v), void make())),
          ] : [
            ...(leads || it.span[0][1] > 0 || kind === "two" ? [range(kind === "sides" ? "Across leads" : "End to end", it.span[0], (v) => both("span", 0, v), { none: true, title: "From the end of a lead to that at the other side. Nothing if leads end with the body" })] : []),
            ...(kind === "sides" ? [range("Down leads", it.span[1], (v) => both("span", 1, v), { none: true })] : []),
            range("Lead width", it.lead[0], (v) => both("lead", 0, v)), range("Lead length", it.lead[1], (v) => both("lead", 1, v), { title: "Only what lies on the board" }),
            el("p", { class: "note" }, "The pads get the room for solder that IPC-7351 asks for."),
          ]),
      ...(leads ? [
        el("h3", {}, "Pad in the Middle"),
        tick("It has one", heat, (v) => set({ thermal: v ? [neatly(it.body[0][0] * 0.55), neatly(it.body[1][0] * 0.55)] : [0, 0] })),
        ...(heat ? [
          number("Its width", it.thermal[0], (v) => v > 0 && set({ thermal: [v, it.thermal[1]] })), number("Its length", it.thermal[1], (v) => v > 0 && set({ thermal: [it.thermal[0], v] })),
          count("Holes across", it.vias[0], (v) => set({ vias: [v, v ? it.vias[1] || 1 : 0] }), { most: 20, least: 0 }), ...(it.vias[0] ? [count("Holes down", it.vias[1], (v) => set({ vias: [it.vias[0], v] }), { most: 20 }), number("Hole", it.via[0] || 0.3, (v) => set({ via: [v, Math.max(it.via[1], v + 0.2)] })), number("Copper around", it.via[1] || 0.6, (v) => set({ via: [it.via[0], v] }))] : []),
        ] : []),
      ] : []),
      ...(kind === "balls" ? [count("Columns without", it.empty[0], (v) => set({ empty: [v, it.empty[1]] }), { most: 60, least: 0 }), count("Rows without", it.empty[1], (v) => set({ empty: [it.empty[0], v] }), { most: 60, least: 0 })] : []),
      button("Done", { class: "primary" }, done),
    ];
  };
}
const neatly = (v: number) => Math.round(v * 20) / 20;
