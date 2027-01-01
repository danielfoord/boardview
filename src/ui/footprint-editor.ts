// The editor of footprints: of one in a library, or of a new one.

import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { apart, canJoin, copied, field, joined, linesOf, made, type Mark, mirrored, type Model, modelPath, nextNumber, nextPad, type Pattern, renamed, sidesOf, widthOn, withField, withSides, withType } from "../footprint.ts";
import { INK } from "../colours.ts";
import { byNumber } from "../parts.ts";
import { readPart } from "../project.ts";
import { bulge, neat } from "../shapes.ts";
import type { Point } from "../types.ts";
import { ask } from "./ask.ts";
import { change } from "./edit.ts";
import { type Editor, type Kit, openEditor, type Tool } from "./editor.ts";
import { el } from "./dom.ts";
import { measuring } from "./measures.ts";
import { notice } from "./notice.ts";
import { button, common, count, long, maybe, type Options, pick, size, text, three, tick } from "./props.ts";
import { saving } from "./saving.ts";
import { page, shown, type Tab } from "./shown.ts";

type Pads = Editor<Pattern, Mark>;
type Then = (name: string | null, library: string | null) => void;

const GRIDS = [[1.27, "1.27 mm"], [1, "1 mm"], [0.5, "0.5 mm"], [0.25, "0.25 mm"], [0.1, "0.1 mm"], [0.05, "0.05 mm"], [0.01, "0.01 mm"]] as const;
const LAYERS = ["F.SilkS", "F.Fab", "F.CrtYd", "F.Cu", "F.Mask", "F.Paste", "F.Adhes", "B.SilkS", "B.Fab", "B.CrtYd", "B.Cu", "B.Mask", "B.Paste", "B.Adhes", "Dwgs.User", "Cmts.User", "Eco1.User", "Eco2.User", "Edge.Cuts"];
const LINES: Options = [["solid", "Solid"], ["dash", "Dashes"], ["dot", "Dots"], ["dash_dot", "Dash and dot"], ["dash_dot_dot", "Dash, dot, dot"], ["default", "As usual"]];
const TYPES: Options = [["smd", "On the surface"], ["thru_hole", "With a hole"], ["np_thru_hole", "Only a hole, no copper"], ["connect", "For a connector's edge"]];
const SHAPES: Options = [["rect", "Rectangle"], ["roundrect", "With round corners"], ["circle", "Circle"], ["oval", "Oval"], ["trapezoid", "Trapezoid"]];
const MADE_OF: readonly [string, string] = ["custom", "Of several shapes"];
const SIDES: Options = [["F", "Front"], ["B", "Back"], ["*", "Both sides"], ["", "None"]];
const ZONES: Options = [["", "As the board says"], ["2", "All of it"], ["1", "With spokes"], ["3", "With spokes if it has a hole"], ["0", "Not at all"]];
const USES: Options = [["", "Nothing special"], ["pad_prop_heatsink", "For heat"], ["pad_prop_testpoint", "To measure at"], ["pad_prop_castellated", "Cut through at the edge"], ["pad_prop_mechanical", "Only to hold it"], ["pad_prop_bga", "For a ball"], ["pad_prop_fiducial_glob", "A mark for the board"], ["pad_prop_fiducial_loc", "A mark for this part"], ["pad_prop_pressfit", "To press a pin in"]];
const ACROSS: Options = [["left", "From the left"], ["", "In the middle"], ["right", "To the right"]], UPRIGHT: Options = [["top", "Below"], ["", "In the middle"], ["bottom", "Above"]];
/** Fields that every footprint has. They can only be hidden. */
const KNOWN = ["Reference", "Value", "Datasheet", "Description"];
/** How a pad is repeated, as package.rs has it. */
interface Repeat {
  kind: string;
  columns: number;
  rows: number;
  pitch: Point;
  radius: number;
  from: number;
  turn: boolean;
  back: boolean;
  count: string;
}

/** Opens one that is there. `then` gets its name once it is saved. */
export async function editFootprint(tab: Tab, library: string, name: string, then: Then = () => {}, follow = false): Promise<void> {
  try {
    edit(tab, await invoke<Pattern>("open_footprint", { project: tab.path, library, name }), library, name, then, follow);
  } catch (e) {
    notice(String(e), tab);
    then(null, null);
  }
}
/** That of the part that is selected on the board. */
export function editSelectedFootprint(): void {
  const [only, ...more] = shown.selection, part = only?.type === "ref" && !more.length ? shown.project?.board?.parts.find((p) => p.ref === only.key && (!only.id || p.uuid === only.id)) : undefined;
  if (!part) return notice("Select one part on the board first.");
  if (shown.mine) return notice("This is the version on the disk. Go back to yours to change something.");
  const [library, ...name] = (part.footprint ?? "").split(":");
  if (!library || !name.length) return notice(`${part.ref} doesn't say which library its footprint is from.`);
  void editFootprint(shown, library, name.join(":"), undefined, true);
}
/** Begins one with nothing in it. */
export async function newFootprint(tab: Tab, then: Then = () => {}): Promise<void> {
  edit(tab, await invoke<Pattern>("new_footprint", { name: "" }), "", "", then);
}

function edit(tab: Tab, start: Pattern, library: string, name: string, then: Then, follow = false): void {
  let layer = "F.SilkS", result: [string, string] | null = null, room = 0.25, now = () => start;
  /** Another panel in the place of the usual one, until it is done with. */
  let instead: ((e: Pads) => Node[]) | null = null;
  const off = new Set<string>();

  const shows = (m: Mark) => m.points.length > 0 && (!m.layers.length || m.layers.some((l) => (l.startsWith("*") ? ["F", "B"].map((s) => l.replace("*", s)) : [l]).some((l) => !off.has(l))));
  const things = (d: Pattern) =>
    new Map<string, Mark>([
      ...d.items.flatMap((m, n) => (shows(m) ? [[`i${n}`, m] as const] : [])),
      ...d.fields.flatMap((m, n) => (!m.hidden && m.said && shows(m) ? [[`f${n}`, m] as const] : [])),
    ]);
  const put: Kit<Pattern, Mark>["put"] = (d, set, add = []) => {
    const other = (kind: string, all: Mark[]) => all.flatMap((m, n) => {
      const next = set.get(`${kind}${n}`);
      return next === undefined ? [m] : next ? [next] : kind === "f" && KNOWN.includes(m.name) ? [{ ...m, hidden: true }] : [];
    });
    const items = other("i", d.items);
    return [{ ...d, fields: other("f", d.fields), items: [...items, ...add] }, add.map((_, n) => `i${items.length + n}`)];
  };
  const draw: Kit<Pattern, Mark>["draw"] = async (d) => {
    now = () => d;
    const { text, complaints } = await invoke<{ text: string; complaints: { what: string; items: number[] }[] }>("draw_footprint", { draft: d });
    return { doc: { ...readPart(text, tab.project!), page: null, alone: true }, complaints: complaints.map(({ what, items }) => ({ what, keys: items.map((n) => `i${n}`) })) };
  };

  const apartFrom = (a?: Point, b?: Point) => !!a && !!b && (a[0] !== b[0] || a[1] !== b[1]);
  const two = (kind: string) => ([a, b]: Point[]) => (apartFrom(a, b) ? made(kind, [a!, b!], layer) : null);
  const tools: Tool<Mark>[] = [
    { id: "pad", name: "Pad", icon: "M4 8h16v8H4zM9 12h6", clicks: 1, make: ([p]) => (p ? nextPad(now(), p) : null), hint: "Click where it is to be. R turns the last one, and the next is like it" },
    { id: "line", name: "Line", icon: "M4 18L10 7l5 7 5-9", clicks: 0, make: (p) => p.slice(1).flatMap((to, n) => (apartFrom(p[n], to) ? [made("line", [p[n]!, to], layer)] : [])), hint: "Click each corner, and twice at the last one" },
    { id: "rectangle", name: "Rectangle", icon: "M4 6h16v12H4z", clicks: 2, make: two("rectangle"), hint: "Click two corners" },
    { id: "circle", name: "Circle", icon: "M12 20a8 8 0 1 0 0-16 8 8 0 0 0 0 16z", clicks: 2, make: ([a, b]) => (apartFrom(a, b) ? made("circle", [a!], layer, { radius: neat(Math.hypot(b![0] - a![0], b![1] - a![1])) }) : null), hint: "Click the middle, and then how large it is" },
    { id: "arc", name: "Arc", icon: "M4 17A9 9 0 0 1 20 17", clicks: 3, make: ([a, b, c]) => (a && b && c ? made("arc", bulge(a, b, c), layer) : two("line")([a!, b!])), hint: "Click both ends, and then how far out it goes" },
    { id: "polygon", name: "Filled Shape", icon: "M5 19L4 9l8-5 8 6-3 9z", clicks: 0, make: (p) => (p.length > 2 ? made("polygon", p, layer) : two("line")(p)), hint: "Click each corner, and twice at the last one" },
    { id: "text", name: "Text", icon: "M5 7V5h14v2M12 5v14M9 19h6", clicks: 1, once: true, make: ([p]) => (p ? made("text", [p], layer, { said: "Text" }) : null), hint: "Click where it is to be" },
  ];

  const onBoard = name ? (tab.project?.board?.parts ?? []).filter((p) => p.footprint === `${library}:${name}`).map((p) => p.ref).sort(byNumber) : [];
  const where = saving(tab, "footprints", { library, name, copy: null, used: 0, board: onBoard, follow }, () => now().name);
  const kit: Kit<Pattern, Mark> = {
    title: name ? `Footprint ${name}` : "New Footprint",
    start,
    things,
    put,
    draw,
    tools,
    copy: copied,
    lines: linesOf,
    mirror: mirrored,
    hidden: () => off,
    aside: (m) => m.kind === "property" && !!m.layers[0]?.endsWith(".Fab"),
    paint(ctx, pixel, d) {
      // The number of each pad, and the holes, which can be under solder paste.
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      for (const m of things(d).values()) {
        if (m.kind !== "pad") continue;
        const [x, y] = m.points[0]!, [w, h] = m.hole, holes = w > 0, long = holes ? w < h : m.sizes[0] < m.sizes[1] && m.shape !== "circle", [wide, high] = holes ? [Math.max(w, h), Math.min(w, h)] : [Math.max(...m.sizes), Math.min(...m.sizes)];
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate((-m.angle * Math.PI) / 180);
        ctx.strokeStyle = ctx.fillStyle = INK[holes === (page.theme === "light") ? "dark" : "light"].back;
        if (holes) {
          const r = Math.min(w, h) / 2;
          ctx.lineWidth = pixel;
          ctx.beginPath();
          ctx.roundRect(-w / 2, -h / 2, w, h, r);
          ctx.stroke();
        }
        if (m.shape !== "custom" && !holes) ctx.translate(...m.beside);
        // Upright, or along the pad. It can be read from below or from the right.
        const turn = (m.angle + (long ? 90 : 0)) % 360;
        ctx.rotate((((long ? -90 : 0) + (turn > 90 && turn <= 270 ? 180 : 0)) * Math.PI) / 180);
        const size = Math.min(high * 0.75, (wide * 1.3) / Math.max(m.number.length, 1), 1.5);
        // The holes in a pad for heat have its number, which it says itself. WebKit puts letters of less than a pixel in the wrong place.
        if (size > 6 * pixel && !(holes && m.property === "pad_prop_heatsink")) {
          ctx.scale(0.01, 0.01);
          ctx.font = `${size * 100}px sans-serif`;
          ctx.fillText(m.number, 0, size * 5);
        }
        ctx.restore();
      }
      ctx.textAlign = "start";
      ctx.textBaseline = "alphabetic";
    },
    grids: GRIDS,
    grid: 2,
    head: () => [pick("Draw on", layer, LAYERS.map((l) => [l, l] as const), (v) => void (layer = v))],
    panel: (e) => instead?.(e) ?? (e.selection.size ? chosen(e) : whole(e)),
    foot: where.foot,
    async save(d) {
      const goal = await where.goal();
      if (typeof goal === "string") return goal;
      const why = await change(tab, "save_footprint", { draft: d, goal: { library: goal.library, was: goal.was, board: goal.board } });
      if (!why) result = [d.name, goal.library!];
      return why;
    },
  };
  const back = (e: Pads, select: string[] = []) => ((instead = null), e.select(select));

  /** What there is to know about the footprint itself. */
  const whole = (e: Pads): Node[] => {
    const d = e.draft, set = (more: Partial<Pattern>) => e.change({ ...d, ...more }), pads = d.items.some((i) => i.kind === "pad");
    const flag = (label: string, flag: string, other = false) => tick(label, d.flags.includes(flag) !== other, (v) => set({ flags: v !== other ? [...d.flags, flag] : d.flags.filter((f) => f !== flag) }));
    const more = d.fields.filter((f) => !KNOWN.includes(f.name) && !f.name.startsWith("KiLib_")), there = [...new Set([...d.items, ...d.fields.filter((f) => !f.hidden && f.said)].flatMap((m) => m.layers.flatMap((l) => (l.startsWith("*") ? [l.replace("*", "F"), l.replace("*", "B")] : [l]))))];
    return [
      button("From Measurements…", pads ? { class: "link" } : { class: "primary" }, () => {
        instead = measuring(e, () => back(e));
        e.select([]);
      }),
      el("h3", {}, "Footprint"),
      text("Name", d.name, (v) => e.change(renamed(d, v.trim()))), text("Description", d.about, (about) => set({ about })), text("Keywords", d.tags, (tags) => set({ tags })),
      ...["Reference", "Value"].map((n) => text(n, field(d, n), (v) => e.change(withField(d, n, v)))),
      ...more.map((f) => text(f.name, f.said, (v) => e.change(v ? withField(d, f.name, v) : { ...d, fields: d.fields.filter((o) => o !== f) }), { title: "Empty it to take it out" })),
      pick("It is", d.mount, [["smd", "On the surface"], ["through_hole", "Through the board"], ["", "Something else"]], (mount) => set({ mount })),
      el("h3", {}, "Use"),
      flag("In the parts list", "exclude_from_bom", true), flag("In the file for placing parts", "exclude_from_pos_files", true), flag("Only on the board, in no schematic", "board_only"),
      el("h3", {}, "Courtyard"),
      size("Room around it", room, (v) => void (room = v), { least: 0 }),
      button("Draw the Courtyard", { class: "small", title: "A rectangle around the pads and the body, in the place of the one that it has" }, () => void invoke<Pattern>("draw_courtyard", { draft: d, more: room }).then((next) => e.change(next), (why) => e.say(String(why)))),
      flag("It needs none", "allow_missing_courtyard"),
      el("h3", {}, "Pads"),
      ...(d.jumpers === null ? [] : [tick("Those with the same number are connected", d.jumpers, (jumpers) => set({ jumpers }))]),
      text("Connected here", d.ties.join("; "), (v) => set({ ties: v.split(";").map((t) => t.split(",").map((n) => n.trim()).filter(Boolean).join(", ")).filter(Boolean) }), { placeholder: "1, 2; 3, 4", title: "Pads of different nets that this footprint connects on purpose" }),
      flag("Solder mask between them can be missing", "allow_soldermask_bridges"),
      ...margins([d], (more) => set(more)),
      el("h3", {}, "3D Models"),
      ...d.models.flatMap((m, n) => model(m, (next) => set({ models: d.models.flatMap((o, k) => (k !== n ? [o] : next ? [next] : [])) }))),
      button("Add a Model…", { class: "link" }, () => void findModel().then((path) => path && e.change({ ...e.draft, models: [...e.draft.models, { path, hidden: false, offset: [0, 0, 0], scale: [1, 1, 1], rotate: [0, 0, 0], text: "" }] }))),
      el("h3", {}, "Layers"),
      ...LAYERS.concat(there.filter((l) => !LAYERS.includes(l))).filter((l) => there.includes(l)).map((l) => tick(l, !off.has(l), (v) => (v ? off.delete(l) : off.add(l), e.again()))),
      ...(where.within() ? [button(`Take It out of ${where.within()}…`, { class: "link" }, () => void remove(e, where.within()!))] : []),
    ];
  };
  /** What a pad has of its own, or else from the footprint, or from the board. */
  const margins = (all: readonly Pick<Mark, "mask" | "paste" | "pasteRatio" | "clearance" | "zone">[], set: (more: Partial<Pick<Mark, "mask" | "paste" | "pasteRatio" | "clearance" | "zone">>) => void): Node[] => [
    maybe("Mask margin", all.map((m) => m.mask), (mask) => set({ mask })), maybe("Paste margin", all.map((m) => m.paste), (paste) => set({ paste })),
    maybe("Paste, in part", all.map((m) => m.pasteRatio), (pasteRatio) => set({ pasteRatio }), { unit: "%", times: 100, title: "How much larger the opening for paste is than the pad, as a part of it. Less than 0 is smaller" }),
    maybe("Clearance", all.map((m) => m.clearance), (clearance) => set({ clearance }), { least: 0 }),
    pick("To a zone", common(all, (m) => (m.zone === null ? "" : String(m.zone))), ZONES, (v) => set({ zone: v ? Number(v) : null })),
  ];
  const model = (m: Model, set: (next: Model | null) => void): Node[] => [
    text("File", m.path, (path) => set(path.trim() ? { ...m, path: path.trim() } : null), { title: m.path }),
    three("Moved", m.offset, (offset) => set({ ...m, offset })), three("Turned", m.rotate, (rotate) => set({ ...m, rotate }), "°"), three("Scaled", m.scale, (scale) => set({ ...m, scale }), "×"),
    el("p", { class: "units" }, button(m.hidden ? "Show It" : "Hide It", { class: "small" }, () => set({ ...m, hidden: !m.hidden })), " ", button("Take It Out", { class: "small" }, () => set(null))),
  ];
  const findModel = async () => {
    const found = await open({ title: "A 3D Model", filters: [{ name: "3D models", extensions: ["step", "stp", "stpz", "wrl", "wrz"] }] });
    return typeof found === "string" ? modelPath(found, tab.path) : null;
  };
  const remove = async (e: Pads, from: string) => {
    const sure = await ask(`Take ${name} out of ${from}?`, "Boards that have it keep their copy. You can undo this.", { out: "Take It Out", stay: "Cancel" }, null);
    if (sure !== "out") return;
    const why = await change(tab, "delete_footprint", { library: from, name });
    if (why) e.say(why);
    else e.close();
  };

  /** What those that are selected have. */
  const chosen = (e: Pads): Node[] => {
    const there = things(e.draft), all = [...e.selection].flatMap((k) => there.get(k) ?? []), is = (...kinds: string[]) => all.every((t) => kinds.includes(t.kind)), one = all.length === 1 ? all[0]! : null;
    const set = (more: Partial<Mark>) => e.changeSelected((t) => ({ ...t, ...more })), far = (label: string, key: "size" | "wide" | "thick" | "width" | "radius", least = 0) => size(label, common(all, (t) => t[key]), (v) => set({ [key]: v }), { least });
    const pair = (names: [string, string], key: "sizes" | "hole" | "beside" | "slant", least = -Infinity) => names.map((label, k) => size(label, common(all, (t) => t[key][k]!), (v) => e.changeSelected((t) => ({ ...t, [key]: t[key].map((o, n) => (n === k ? v : o)) as Point })), { least }));
    const place = all.every((t) => t.points.length === 1) ? ([0, 1] as const).map((k) => size("XY"[k]!, common(all, (t) => t.points[0]![k]), (v) => e.changeSelected((t) => ({ ...t, points: [k ? [t.points[0]![0], v] : [v, t.points[0]![1]]] })))) : [];
    const ends = one && (one.kind === "line" || one.kind === "rectangle") ? one.points.flatMap((p, n) => ([0, 1] as const).map((k) => size(`${"XY"[k]}, ${n ? "end" : "start"}`, p[k], (v) => set({ points: one.points.map((q, m): Point => (m !== n ? q : k ? [q[0], v] : [v, q[1]])) })))) : [];
    const angle = size("Angle", common(all, (t) => t.angle), (v) => set({ angle: ((v % 360) + 360) % 360 }), { unit: "°" });
    const join = canJoin(all) && button(all.some((m) => m.kind === "pad") ? "Make It Part of the Pad" : "Make a Pad of Them", { class: "small" }, () => {
      const pads = e.draft.items.filter((i) => i.kind === "pad"), [draft, keys] = put(e.draft, new Map([...e.selection].map((k) => [k, null])), [joined(all, nextNumber(pads))]);
      e.change(draft, keys);
    });
    const names: Record<string, string> = { pad: "Pad", property: "Field", text: "Text", text_box: "Text in a Box", rectangle: "Rectangle", line: "Line", circle: "Circle", arc: "Arc", polygon: "Filled Shape", bezier: "Curve", zone: "Zone", point: "Point" };
    const side = (word_: string, from: Options) => from.map(([v]) => v).find((v) => v && word_.split(" ").includes(v)) ?? "", mirror = (t: Mark) => (t.justify.includes("mirror") ? ["mirror"] : []);
    const justify = (label: string, mine: Options, other: Options, first: boolean) => pick(label, common(all, (t) => side(t.justify, mine)), mine, (v) => e.changeSelected((t) => ({ ...t, justify: [...(first ? [v, side(t.justify, other)] : [side(t.justify, other), v]), ...mirror(t)].filter(Boolean).join(" ") })));
    return [
      el("h3", {}, one ? (names[one.kind] ?? one.kind) : is("pad") ? `${all.length} Pads` : `${all.length} Things`),
      ...(join ? [el("p", { class: "units" }, join)] : []),
      ...(is("pad") ? pads(e, all, one, { set, pair, place, angle }) : []),
      ...(is("property", "text", "text_box") ? [
        ...(one?.kind === "property" ? [text(one.name, one.said, (said) => set({ said }))] : is("text", "text_box") ? [long("Text", common(all, (t) => t.said), (said) => set({ said }))] : []),
        ...place, angle, far("Height", "size", 0.01), far("Width", "wide", 0.01), far("Thickness", "thick"), justify("Across", ACROSS, UPRIGHT, true), justify("Upright", UPRIGHT, ACROSS, false),
        tick("Bold", common(all, (t) => t.bold), (bold) => set({ bold })), tick("Italic", common(all, (t) => t.italic), (italic) => set({ italic })),
        tick("Mirrored, for the back", common(all, (t) => t.justify.includes("mirror")), (v) => e.changeSelected((t) => ({ ...t, justify: [...t.justify.split(" ").filter((w) => w && w !== "mirror"), ...(v ? ["mirror"] : [])].join(" ") }))),
      ] : []),
      ...(is("line", "rectangle", "circle", "arc", "polygon", "bezier") ? [
        ...(one?.kind === "circle" ? [...place, far("Radius", "radius", 0.001)] : ends), far("Line width", "width"), pick("Line", common(all, (t) => t.dash), LINES, (dash) => set({ dash })),
        ...(is("rectangle", "circle", "polygon") ? [tick("Filled", common(all, (t) => t.fill === "yes"), (v) => set({ fill: v ? "yes" : "no" }))] : []),
      ] : []),
      ...(all.some((t) => t.kind === "pad" || t.kind === "zone") ? [] : [pick("Layer", common(all, (t) => t.layers[0] ?? ""), LAYERS.map((l) => [l, l] as const), (l) => e.changeSelected((t) => ({ ...t, layers: [l], ...(t.width === widthOn(t.layers[0] ?? "") && { width: widthOn(l) }) })))]),
    ];
  };

  type Fields = { set: (more: Partial<Mark>) => void; pair: (names: [string, string], key: "sizes" | "hole" | "beside" | "slant", least?: number) => Node[]; place: Node[]; angle: Node };
  const pads = (e: Pads, all: readonly Mark[], one: Mark | null, { set, pair, place, angle }: Fields): Node[] => {
    const same = <V>(of: (t: Mark) => V) => common(all, of), shape = same((t) => t.shape), holes = all.every((t) => t.does.includes("thru_hole")), part = (v: number | null) => (v === null ? null : neat(v * 100));
    const on = (label: string, of: string) => pick(label, same((t) => sidesOf(t, of)), SIDES, (v) => e.changeSelected((t) => withSides(t, of, v)));
    const corner = (label: string, name: string) => tick(label, same((t) => t.cut.includes(name)), (v) => e.changeSelected((t) => ({ ...t, cut: v ? [...t.cut, name] : t.cut.filter((c) => c !== name) })));
    return [
      ...(all.some((t) => t.does === "np_thru_hole") ? [] : [text("Number", same((t) => t.number), (v) => set({ number: v.trim() }))]),
      pick("Type", same((t) => t.does), TYPES, (does) => e.changeSelected((t) => withType(t, does))),
      pick("Shape", shape, shape === "custom" ? [...SHAPES, MADE_OF] : SHAPES, (next) => e.changeSelected((t) => ({ ...t, shape: next, parts: [], ...(next === "circle" && { sizes: [t.sizes[0], t.sizes[0]] as Point }), ...(next === "roundrect" && !t.round && { round: 0.25 }), ...(next !== "trapezoid" && { slant: [0, 0] as Point }) }))),
      ...place,
      ...(shape === "circle" ? [size("Diameter", same((t) => t.sizes[0]), (v) => set({ sizes: [v, v] }), { least: 0 })] : pair(shape === "custom" ? ["Middle width", "Middle height"] : ["Width", "Height"], "sizes", 0)), angle,
      ...(shape === "roundrect" ? [size("Rounding", part(same((t) => t.round)), (v) => set({ round: Math.min(v, 50) / 100 }), { unit: "%", least: 0, title: "The radius of its corners, as a part of its shorter side" }), size("Corners cut", part(same((t) => t.chamfer)), (v) => set({ chamfer: Math.min(v, 50) / 100 }), { unit: "%", least: 0, title: "How much is cut off, as a part of its shorter side" })] : []),
      ...(shape === "roundrect" && all.some((t) => t.chamfer > 0) ? [el("div", { class: "corners" }, corner("Top left", "top_left"), corner("Top right", "top_right"), corner("Bottom left", "bottom_left"), corner("Bottom right", "bottom_right"))] : []),
      ...(shape === "trapezoid" ? pair(["Left longer", "Bottom longer"], "slant") : []),
      ...(one?.shape === "custom" ? [el("p", { class: "units" }, `It is made of ${one.parts.length + 1} shapes. `, button("Take It Apart", { class: "small", title: "To change them one by one, and make a pad of them again" }, () => {
        const [draft, keys] = put(e.draft, new Map([[[...e.selection][0]!, null]]), apart(one));
        e.change(draft, keys);
      }))] : []),
      ...(holes ? [el("h3", {}, "Hole"), ...pair(["Hole width", "Hole height"], "hole", 0), ...pair(["Pad to the right", "Pad down"], "beside")] : []),
      el("h3", {}, "Layers"),
      on("Copper", "Cu"), on("Mask open", "Mask"), on("Paste", "Paste"),
      el("h3", {}, "More"),
      pick("It is", same((t) => t.property), USES, (property) => set({ property })),
      ...margins(all, set), maybe("Spoke width", all.map((t) => t.spoke), (spoke) => set({ spoke }), { least: 0 }),
      ...(one ? [button("Repeat It…", { class: "primary", title: "In a row, in a grid or around a circle" }, () => {
        instead = repeating(e, [...e.selection][0]!, one);
        e.select(e.selection);
      })] : []),
    ];
  };

  /** Several pads like one. They show at once, and are changed until they are right. */
  const repeating = (e: Pads, key: string, pad: Mark) => {
    const before = e.draft, tag = {};
    const how: Repeat = { kind: "grid", columns: 1, rows: 4, pitch: [2.54, 2.54], radius: 5, from: 90, turn: true, back: true, count: "down" };
    let turn = 0;
    const make = (more: Partial<Repeat>) => {
      Object.assign(how, more);
      const mine = ++turn;
      void invoke<Mark[]>("repeat_pad", { pad, how }).then((all) => {
        if (mine !== turn) return;
        const [draft, keys] = put(before, new Map([[key, null]]), all);
        e.change(draft, keys, tag);
      }, (why) => e.say(String(why)));
    };
    make({});
    return (): Node[] => {
      const circle = how.kind === "circle", two = !circle && how.columns > 1;
      return [
        el("h3", {}, `Repeat Pad ${pad.number}`),
        pick("Arranged", how.kind, [["grid", "In rows and columns"], ["circle", "Around a circle"]], (kind) => make({ kind, rows: kind === "circle" ? 8 : 4 })),
        ...(circle ? [] : [count("Columns", how.columns, (columns) => make({ columns }), { most: 100 })]), count(circle ? "How many" : "Rows", how.rows, (rows) => make({ rows }), { most: 400 }),
        ...(circle
          ? [size("Radius", how.radius, (radius) => make({ radius }), { least: 0 }), size("The first at", how.from, (from) => make({ from }), { unit: "°", title: "From the right, against the clock" }), tick("With the clock", how.back, (back) => make({ back })), tick("Each points outwards", how.turn, (turn) => make({ turn }))]
          : [...(two ? [size("Across", how.pitch[0], (v) => make({ pitch: [v, how.pitch[1]] }))] : []), size("Down", how.pitch[1], (v) => make({ pitch: [how.pitch[0], v] }))]),
        ...(two ? [pick("Numbers go", how.count, [["down", "Down each column"], ["across", "Across each row"], ...(how.columns === 2 ? [["around", "Around, as on a chip"] as const] : []), ["letters", "A1, A2, B1"]], (c) => make({ count: c }))] : []),
        el("p", { class: "note" }, circle ? "The pad that there was is in the middle of it." : "The pad that there was is the first one."),
        button("Done", { class: "primary" }, () => back(e, [...e.selection])),
      ];
    };
  };

  openEditor(kit, () => (result ? then(...result) : then(null, null)));
}
