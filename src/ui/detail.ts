// The panel about what is selected.

import type { Doc, Part, Selection } from "../types.ts";
import { $, el } from "./dom.ts";
import { editable } from "./fields.ts";
import { jobviewFacts } from "./jobview.ts";
import { page, sheet, shown } from "./shown.ts";

interface Ways {
  select: (next: Selection | null) => void;
  showSheet: (next: Doc) => void;
}

/** `to` is where its links go. */
export function showDetail(to: Ways): void {
  const side = $("#detail");
  side.hidden = !shown.selection;
  if (!shown.selection || !shown.project) return;
  const { type, key, also = [] } = shown.selection;
  const close = el("button", { class: "icon", title: "Close (Esc)", "aria-label": "Close" });
  close.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  close.addEventListener("click", () => to.select(null));
  const facts = (list: [string, string | undefined][]) => el("dl", { class: "facts" }, ...list.filter(([, v]) => v).flatMap(([k, v]) => [el("dt", {}, k), el("dd", {}, v!)]));
  const link = (next: Selection, text = next.key) => {
    const b = el("button", { class: "link" }, text);
    b.addEventListener("click", () => to.select(next));
    return b;
  };
  const others = also.length ? [el("div", { class: "muted" }, "With ", ...also.flatMap((s, n) => [...(n ? [", "] : []), link(s)]))] : [];
  const head = (title: string, about: string) => el("header", {}, el("div", { class: "grow" }, el("h2", {}, title), el("div", { class: "muted" }, about), ...others), close);
  const byNumber = new Intl.Collator("en", { numeric: true }).compare;

  if (type === "sheet") {
    const block = sheet()?.blocks?.find((b) => b.uuid === key), inside = shown.project.sheets.find((s) => s.path === block?.target);
    const go = el("button", {}, "Open Sheet");
    go.addEventListener("click", () => inside && to.showSheet(inside));
    side.replaceChildren(head(block?.title ?? "", "Sheet"), facts([["File", block?.file], ["Page", inside?.pageNumber]]), el("div", { class: "pins" }, ...(inside ? [go] : [])));
    return;
  }
  const docs = [...shown.project.sheets, ...(shown.project.board ? [shown.project.board] : [])];
  if (type === "net") {
    const ends = new Map<string, Selection>();
    for (const d of docs) for (const p of d.parts) for (const pad of p.pads) if (pad.net === key && pad.num) ends.set(`${p.ref} ${pad.num}`, { type: "ref", key: p.ref });
    const list = [...ends].sort((a, b) => byNumber(a[0], b[0])).map(([end, to]) => el("li", {}, el("span", {}, end.slice(to.key.length + 1)), link(to)));
    side.replaceChildren(head(key, "Net"), el("h3", { class: "head" }, `${list.length} ${list.length === 1 ? "pin" : "pins"}`), el("ul", { class: "pins" }, ...list));
    return;
  }
  const mine = (d: Doc) => d.parts.filter((p) => p.ref === key);
  const drawn = shown.project.sheets.flatMap(mine), placed = shown.project.board ? mine(shown.project.board) : [];
  const part: Part = drawn[0] ?? placed[0]!;
  if (!part) return side.replaceChildren(head(key, "No longer there"));
  const fields = new Map<string, string>();
  for (const p of [...drawn, ...placed]) for (const [k, v] of p.properties) if (!["Reference", "Value", "Footprint"].includes(k) && !fields.has(k)) fields.set(k, v);
  const pins = new Map<string, string>();
  for (const p of [...drawn, ...placed]) for (const pad of p.pads) if (pad.num && !pins.get(pad.num)) pins.set(pad.num, pad.net ?? "");
  const on = [...new Set(shown.project.sheets.filter((s) => mine(s).length).map((s) => s.title))].join(", ");
  const known = facts([
    ...(page.canEdit ? [["Value", part.value] as [string, string | undefined]] : []),
    ["Footprint", placed[0]?.footprint ?? part.footprint],
    ["Board", placed.length ? (placed[0]!.side === "B.Cu" ? "Back" : "Front") : shown.project.board ? "Not on the board" : undefined],
    ["Sheet", drawn.length ? on : shown.project.sheets.length ? "Not in the schematic" : undefined],
    ...fields,
  ]);
  side.replaceChildren(
    head(key, part.value ?? ""),
    known,
    ...(placed.length ? [jobviewFacts(shown.project.board!.path, key, facts)] : []),
    el("h3", { class: "head" }, "Pins"),
    el("ul", { class: "pins" }, ...[...pins].sort((a, b) => byNumber(a[0], b[0])).map(([n, net]) => el("li", {}, el("span", {}, n), net ? link({ type: "net", key: net }) : el("span", { class: "muted" }, "–")))),
  );
  editable(known, key);
}
