// What a label that is selected is called, where that counts, and its shape, in the details.

import { invoke } from "@tauri-apps/api/core";
import { looksLikeBus } from "../buses.ts";
import { type Label, type Reach, REACHES, shapeFor, SHAPES } from "../labels.ts";
import type { Piece } from "../types.ts";
import { el } from "./dom.ts";
import { notice } from "./notice.ts";
import { button, pick, refill, text } from "./props.ts";
import { page, type Tab } from "./shown.ts";

/** Gives back why it can't be done, or nothing. */
let apply = async (_tab: Tab, _file: string, _id: string, _to: Label): Promise<string> => "";
export const onLabelChange = (then: typeof apply): void => void (apply = then);

/** They come a moment later, in the place of `said`, which stays if it can only be looked at. */
export function labelFields(tab: Tab, piece: Piece, file: string, said: HTMLElement, rename: () => void): HTMLElement {
  const host = el("div", { class: "fields" }, said);
  const fill = async () => {
    let label: Label;
    try {
      label = await invoke<Label>("label_of", { project: tab.path, file, id: piece.id });
    } catch {
      // It is from a version that can only be looked at.
      return;
    }
    const set = async (to: Partial<Label>) => {
      const next = { ...label, ...to };
      const why = await apply(tab, file, piece.id, { ...next, shape: shapeFor(next.reach, next.shape) });
      if (why) notice(why, tab), void fill();
    };
    refill(host, [
      text(label.reach === "class" ? "Net class" : "Name", label.text, (value) => void set({ text: value })),
      pick("Counts for", label.reach, REACHES.map(([value, name]) => [value, name]), (value) => void set({ reach: value as Reach })),
      ...(SHAPES[label.reach].length ? [pick("Shape", label.shape, SHAPES[label.reach], (value) => void set({ shape: value }))] : []),
      ...(label.reach === "class" ? [] : [button(`Rename the ${looksLikeBus(label.text) ? "Bus" : "Net"}…`, { title: "Everywhere it is used, and not only here" }, rename)]),
    ]);
  };
  if (page.canEdit && !tab.mine) void fill();
  return host;
}
