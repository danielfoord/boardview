// The panel about what is selected.

import { busOf, looksLikeBus } from "../buses.ts";
import { factsAbout, nameOf, plural } from "../kinds.ts";
import type { Pane } from "../pane.ts";
import { piecesOf } from "../select.ts";
import type { Doc, Part, Piece, Selected, Selection } from "../types.ts";
import { busFields } from "./bus-detail.ts";
import { libraryFacts } from "./differs.ts";
import { $, el } from "./dom.ts";
import { fieldsOf } from "./fields.ts";
import { placeOf, sideOf } from "./place.ts";
import { jobviewFacts } from "./jobview.ts";
import { labelFields } from "./label-fields.ts";
import { button } from "./props.ts";
import { page, panes, shown } from "./shown.ts";
import { nameOf as unitName, type Unit, unplaced } from "../unplaced.ts";

/** More parts than anybody reads through. */
const MOST = 200;

/** Called with a unit of a part that is to be placed. */
let place = (_unit: Unit): void => {};
export const onUnit = (then: typeof place): void => void (place = then);
/** Those of a part that aren't on a sheet yet, to place them from here. */
function missing(ref: string): HTMLElement | undefined {
  const all = unplaced(shown.project!.sheets).filter((u) => u.ref === ref);
  if (!all.length) return undefined;
  return el("span", {}, ...all.flatMap((u, n) => {
    const b = el("button", { class: "link", title: u.name || "Place it" }, unitName(u));
    b.addEventListener("click", () => place(u));
    return [...(n ? [", "] : []), page.canEdit && !shown.mine && panes.schematic.doc ? b : unitName(u)];
  }));
}

let rename = (): void => {};
export const onRename = (then: typeof rename): void => void (rename = then);
const renameIt = (what: "Net" | "Bus") => button(`Rename the ${what}…`, { title: "Everywhere it is used" }, () => rename());
/** To give the net of what is selected another name. */
function renames(): HTMLElement[] {
  if (!page.canEdit || shown.mine || !shown.project!.sheets.length) return [];
  return [el("div", { class: "pins" }, renameIt("Net"))];
}

interface Ways {
  select: (next: Selection, from?: Pane) => void;
  showSheet: (next: Doc) => void;
}

/** `to` is where its links go. */
export function showDetail(to: Ways): void {
  const side = $("#detail");
  const { selection, project } = shown, [first] = selection;
  side.hidden = !first;
  if (!first || !project) return;
  const { type, key } = first;
  const close = el("button", { class: "icon", title: "Close (Esc)", "aria-label": "Close" });
  close.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  close.addEventListener("click", () => to.select([]));
  const facts = (list: [string, string | HTMLElement | undefined][]) => el("dl", { class: "facts" }, ...list.filter(([, v]) => v).flatMap(([k, v]) => [el("dt", {}, k), el("dd", {}, v!)]));
  const link = (next: Selection, text: string, from?: Pane) => {
    const b = el("button", { class: "link" }, text);
    b.addEventListener("click", () => to.select(next, from));
    return b;
  };
  const ref = (key: string, text = key) => link([{ type: "ref", key }], text), net = (key: string) => link([{ type: "net", key }], key);
  const head = (title: string, about: string) => el("header", {}, el("div", { class: "grow" }, el("h2", {}, title), el("div", { class: "muted" }, about)), close);
  const byNumber = new Intl.Collator("en", { numeric: true }).compare;

  // The units of a part that were clicked one after the other are still one part.
  const refs = [...new Set(selection.filter((s) => s.type === "ref").map((s) => s.key))].sort(byNumber);
  const where = Object.values(panes).filter((p) => p.doc), home = shown.selectedIn ?? where.find((p) => p.doc!.pieces.has(key)) ?? null;
  const pieces = home?.doc ? piecesOf(home.doc, selection.filter((s) => s.type === "item")) : [];
  const docs = [...project.sheets, ...(project.board ? [project.board] : [])];
  /** The symbols or footprints that are meant: those that were clicked, or else the footprints. */
  const mainly = home ?? panes.board, meant = mainly.doc ? piecesOf(mainly.doc, selection) : [];
  /** The side of the board that parts are on. */
  const sideFact = (of: (p: Part) => boolean): [string, string | HTMLElement | undefined] => {
    const all = (project.board?.parts ?? []).filter(of), on = panes.board.doc, placed = all.map((p) => on?.pieces.get(p.uuid ?? ""));
    return ["Side", all.length && placed.every((p) => p) ? sideOf(panes.board, placed as Piece[], all.map((p) => p.side === "B.Cu")) : undefined];
  };
  if (selection.length > 1 && !(refs.length === 1 && selection.every((s) => s.type === "ref"))) {
    const nets = selection.filter((s) => s.type === "net").map((s) => s.key), kinds = new Map<string, Piece[]>();
    for (const p of pieces) kinds.set(nameOf(p), [...(kinds.get(nameOf(p)) ?? []), p]);
    const count = (n: number, name: string) => `${n} ${plural(name, n).toLowerCase()}`;
    // Choosing one of them narrows it down.
    const rows = [...kinds].map(([name, all]) => el("li", {}, link(all.map((p): Selected => ({ type: "item", key: p.id })), count(all.length, name), home!)));
    const list = (title: string, all: HTMLElement[]) => (all.length ? [el("h3", { class: "head" }, title), el("ul", { class: "pins plain" }, ...all)] : []);
    const only = refs.length && !nets.length && !pieces.length, set = new Set(refs), place = nets.length ? [] : placeOf(mainly, meant);
    side.replaceChildren(
      head(`${(refs.length + nets.length + pieces.length).toLocaleString("en-GB")} selected`, [...(refs.length ? [count(refs.length, "Part")] : []), ...(nets.length ? [count(nets.length, "Net")] : []), ...[...kinds].map(([name, all]) => count(all.length, name))].join(", ")),
      ...(only ? fieldsOf(refs, [sideFact((p) => set.has(p.ref)), ...place]) : place.length ? [facts(place)] : []),
      ...list("Parts", refs.slice(0, MOST).map((r) => el("li", {}, ref(r)))),
      ...(refs.length > MOST ? [el("p", { class: "pins muted" }, `And ${refs.length - MOST} more`)] : []),
      ...list("Nets", nets.map((n) => el("li", {}, net(n)))),
      ...list("Others", rows),
    );
    return;
  }

  const [piece] = pieces, doc = home?.doc, onBus = home === panes.board ? null : busOf(panes.schematic.doc, selection);
  if (type === "item" && piece?.kind !== "sheet") {
    if (!piece || !doc) return side.replaceChildren(head("No longer there", ""));
    const on = piece.items.find((i) => i.net)?.net;
    const label = /label$|^netclass_flag$/.test(piece.kind), about = factsAbout(piece, doc), isText = ([name]: (typeof about)[number]) => label && name === "Text";
    const bus = onBus ? [busFields(shown, onBus, ref, label ? [] : [renameIt("Bus")])] : [];
    const own = onBus && !label ? [] : label ? [labelFields(shown, piece, doc.file, facts(about.filter(isText)), () => rename())] : on && doc.schematic ? renames() : [];
    side.replaceChildren(head(nameOf(piece), doc.title), facts([[onBus ? "Name" : "Net", on ? net(on) : undefined], ...placeOf(home!, [piece]), ...about.filter((a) => !isText(a))]), ...own, ...bus);
    return;
  }
  if (type === "item") {
    const block = doc?.blocks?.find((b) => b.uuid === key), inside = project.sheets.find((s) => s.path === block?.target);
    const go = el("button", {}, "Open Sheet");
    go.addEventListener("click", () => inside && to.showSheet(inside));
    side.replaceChildren(head(block?.title ?? "", "Sheet"), facts([["File", block?.file], ["Page", inside?.pageNumber]]), el("div", { class: "pins" }, ...(inside ? [go] : [])));
    return;
  }
  if (type === "net" && onBus && looksLikeBus(key)) return side.replaceChildren(head(key, "Bus"), busFields(shown, onBus, ref, [renameIt("Bus")]));
  if (type === "net") {
    const ends = new Map<string, string>();
    for (const d of docs) for (const p of d.parts) for (const pad of p.pads) if (pad.net === key && pad.num) ends.set(`${p.ref} ${pad.num}`, p.ref);
    const list = [...ends].sort((a, b) => byNumber(a[0], b[0])).map(([end, on]) => el("li", {}, el("span", {}, end.slice(on.length + 1)), ref(on)));
    side.replaceChildren(head(key, "Net"), ...renames(), el("h3", { class: "head" }, `${list.length} ${list.length === 1 ? "pin" : "pins"}`), el("ul", { class: "pins" }, ...list));
    return;
  }
  const mine = (d: Doc) => d.parts.filter((p) => p.ref === key);
  const drawn = project.sheets.flatMap(mine), placed = project.board ? mine(project.board) : [];
  const part: Part = drawn[0] ?? placed[0]!;
  if (!part) return side.replaceChildren(head(key, "No longer there"));
  const pins = new Map<string, string>();
  for (const p of [...drawn, ...placed]) for (const pad of p.pads) if (pad.num && !pins.get(pad.num)) pins.set(pad.num, pad.net ?? "");
  const on = [...new Set(project.sheets.filter((s) => mine(s).length).map((s) => s.title))].join(", ");
  // Where the one is that was clicked, or else the footprint.
  const own = meant.filter((p) => p.ref === key).slice(0, 1), onBoard = placed[0]?.footprint;
  const known = fieldsOf([key], [
    ["On the board", onBoard && drawn.length && drawn[0]!.footprint !== onBoard ? onBoard : undefined],
    ["Board", !placed.length && project.board ? "Not on the board" : undefined],
    placed.length === 1 ? sideFact((p) => p.ref === key) : sideFact((p) => p.uuid === first.id),
    ["Sheet", drawn.length ? on : project.sheets.length ? "Not in the schematic" : undefined],
    ["Not placed", missing(key)],
    ...placeOf(mainly, own),
  ], first.id);
  side.replaceChildren(
    head(key, part.value ?? ""),
    ...known,
    ...libraryFacts(key, [...new Set([...placed, ...drawn].map((p) => p.uuid ?? "").filter((i) => i))]),
    ...(placed.length ? [jobviewFacts(project.board!.path, key, facts)] : []),
    el("h3", { class: "head" }, "Pins"),
    el("ul", { class: "pins" }, ...[...pins].sort((a, b) => byNumber(a[0], b[0])).map(([n, on]) => el("li", {}, el("span", {}, n), on ? net(on) : el("span", { class: "muted" }, "–")))),
  );
}
