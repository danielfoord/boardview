// Finds parts and nets by what is typed.
import type { Doc, Selection } from "./types.ts";

export interface Found {
  of: Selection;
  name: string;
  about: string;
}
const MOST = 80;
const order = new Intl.Collator("en", { numeric: true });

/** Each part once, whether it is on the board, in the schematic or in both. */
export function search(words: string, board: Doc | null, sheets: Doc[]): Found[] {
  const wanted = words.toLowerCase().split(/\s+/).filter(Boolean);
  if (!wanted.length) return [];
  const parts = new Map<string, { about: Set<string>; text: string }>();
  for (const doc of [...sheets, ...(board ? [board] : [])]) {
    for (const p of doc.parts) {
      const part = parts.get(p.ref) ?? { about: new Set(), text: "" };
      if (p.value) part.about.add(p.value);
      part.text += ` ${[p.value, p.footprint, ...p.properties.map((f) => f[1])].join(" ")}`.toLowerCase();
      parts.set(p.ref, part);
    }
  }
  const nets = new Set((board ? [board] : sheets).flatMap((d) => d.nets));
  const found: (Found & { rank: number })[] = [];
  const add = (type: "ref" | "net", key: string, about: string, text: string) => {
    const name = key.toLowerCase(), all = `${name} ${text}`;
    if (!wanted.every((w) => all.includes(w))) return;
    const first = wanted[0]!, own = type === "net" ? name.slice(name.lastIndexOf("/") + 1) : name;
    const rank = own === first ? 0 : own.startsWith(first) ? 1 : name.includes(first) ? 2 : 3;
    found.push({ of: { type, key }, name: key, about, rank });
  };
  for (const [ref, p] of parts) add("ref", ref, [...p.about].join(", "), p.text);
  for (const net of nets) add("net", net, "Net", "");
  found.sort((a, b) => a.rank - b.rank || (a.of.type === b.of.type ? order.compare(a.name, b.name) : a.of.type === "ref" ? -1 : 1));
  return found.slice(0, MOST).map(({ rank: _, ...f }) => f);
}
