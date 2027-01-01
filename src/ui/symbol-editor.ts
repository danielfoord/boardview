// The editor of symbols: of one in a library, of the copy that a schematic has of it, or of a new one.

import { invoke } from "@tauri-apps/api/core";
import { INK } from "../colours.ts";
import { readPart } from "../project.ts";
import { bulge, pinEnd } from "../shapes.ts";
import { copied, DOES, type Draft, field, forOneSheet, letterOf, made, nextPin, renamed, SHAPES, sideOf, SIDES, stylesOf, type Thing, unitsOf, withField, withoutUnit, withUnit } from "../symbol.ts";
import type { Point } from "../types.ts";
import { ask } from "./ask.ts";
import { change } from "./edit.ts";
import { type Editor, type Kit, openEditor, type Tool } from "./editor.ts";
import { el } from "./dom.ts";
import { notice } from "./notice.ts";
import { fromTable, noTable, showPins } from "./pin-table.ts";
import { button, common, long, type Options, pick, size, text, tick } from "./props.ts";
import { page, sheet, shown, type Tab } from "./shown.ts";
import { saving } from "./saving.ts";

interface Opened {
  draft: Draft;
  /** The one that it is from, and what it is called there. */
  library: string;
  name: string;
  /** As the sheets have it, and how many are drawn as that. */
  copy: string | null;
  used: number;
}
export type Source = { from: "library"; library: string; name: string } | { from: "sheet"; file: string; id: string };

const GRIDS = [[2.54, "2.54 mm"], [1.27, "1.27 mm"], [0.635, "0.635 mm"], [0.254, "0.254 mm"], [0.127, "0.127 mm"]] as const;
const LINES: Options = [["default", "As usual"], ["solid", "Solid"], ["dash", "Dashes"], ["dot", "Dots"], ["dash_dot", "Dash and dot"], ["dash_dot_dot", "Dash, dot, dot"]];
const FILLS: Options = [["none", "None"], ["background", "As a body"], ["outline", "As the line"]];
const ACROSS: Options = [["left", "From the left"], ["", "In the middle"], ["right", "To the right"]], UPRIGHT: Options = [["top", "Below"], ["", "In the middle"], ["bottom", "Above"]];
/** Fields that are on the panel under a better name, or as part of it. */
const KNOWN = ["Reference", "Value", "Footprint", "Datasheet", "Description"];

/** Opens one that is there. `then` gets its name once it is saved. */
export async function editSymbol(tab: Tab, source: Source, then: (name: string | null, library: string | null) => void = () => {}): Promise<void> {
  try {
    edit(tab, await invoke<Opened>("open_symbol", { project: tab.path, source }), then);
  } catch (e) {
    notice(String(e), tab);
    then(null, null);
  }
}
/** The one that is selected on the sheet that shows. */
export function editSelected(): void {
  const on = sheet(), [only, ...more] = shown.selection, part = only?.type === "ref" && !more.length ? on?.parts.find((p) => p.ref === only.key && (!only.id || p.uuid === only.id)) : undefined;
  if (!on || !part?.uuid) return notice("Select one symbol on a sheet first.");
  if (shown.mine) return notice("This is the version on the disk. Go back to yours to change something.");
  void editSymbol(shown, { from: "sheet", file: on.file, id: part.uuid });
}
/** Begins one with nothing in it. */
export async function newSymbol(tab: Tab, then: (name: string | null, library: string | null) => void = () => {}): Promise<void> {
  edit(tab, { draft: await invoke<Draft>("new_symbol", { name: "" }), library: "", name: "", copy: null, used: 0 }, then);
}
/** Begins one for a net on a single sheet, which looks as another one that is for all sheets. */
export async function newLike(tab: Tab, library: string, name: string, then: (name: string | null, library: string | null) => void): Promise<void> {
  try {
    const { draft } = await invoke<Opened>("open_symbol", { project: tab.path, source: { from: "library", library, name } satisfies Source });
    const own = draft.like === null ? draft : await invoke<Draft>("own_symbol", { project: tab.path, library, draft });
    edit(tab, { draft: forOneSheet(own), library: "", name: "", copy: null, used: 0 }, then);
  } catch (e) {
    notice(String(e), tab);
    then(null, null);
  }
}

function edit(tab: Tab, opened: Opened, then: (name: string | null, library: string | null) => void): void {
  let unit = 1, style = 1, base: Draft | null = null, result: [string, string | null] | null = null;
  const complete = () => (now().like !== null && base) || now();
  const at = { unit: () => (unit > unitsOf(complete()) ? (unit = 1) : unit), style: () => (style > stylesOf(complete()).length ? (style = 1) : style) };
  let now = () => opened.draft;
  noTable();

  const here = (t: Thing) => (!t.unit || t.unit === at.unit()) && (!t.style || t.style === at.style());
  const things = (d: Draft) =>
    new Map<string, Thing>([
      ...d.items.flatMap((t, n) => (here(t) && t.points.length ? [[`i${n}`, t] as const] : [])),
      ...d.fields.flatMap((t, n) => (!t.hidden && t.said && !t.name.startsWith("ki_") ? [[`f${n}`, t.name === "Reference" ? { ...t, said: `${t.said}?` } : t] as const] : [])),
    ]);
  const own = (key: string, t: Thing, d: Draft) => (key[0] === "f" && t.name === "Reference" ? { ...t, said: d.fields[Number(key.slice(1))]!.said } : t);
  const put: Kit<Draft, Thing>["put"] = (d, set, add = []) => {
    const other = (kind: string, all: Thing[]) => all.flatMap((t, n) => {
      const key = `${kind}${n}`, next = set.get(key);
      // A field that every symbol has can only be hidden.
      return next === undefined ? [t] : next ? [own(key, next, d)] : kind === "f" && KNOWN.includes(t.name) ? [{ ...t, hidden: true }] : [];
    });
    const items = other("i", d.items);
    return [{ ...d, fields: other("f", d.fields), items: [...items, ...add] }, add.map((_, n) => `i${items.length + n}`)];
  };
  const draw: Kit<Draft, Thing>["draw"] = async (d) => {
    now = () => d;
    const drawn = await invoke<{ text: string; complaints: { what: string; items: number[] }[]; base: Draft | null }>("draw_symbol", { project: tab.path, library: opened.library, draft: d, unit: at.unit(), style: at.style() });
    const more = !base && !!drawn.base;
    base = drawn.base;
    return { more, doc: { ...readPart(drawn.text, tab.project!), page: null, alone: true }, complaints: drawn.complaints.map(({ what, items }) => ({ what, keys: items.map((n) => `i${n}`) })) };
  };
  const inUnit = (more: Partial<Thing> = {}) => ({ unit: at.unit(), style: at.style(), ...more });
  const two = (kind: string, more: Partial<Thing> = {}) => ([a, b]: Point[]) => (a && b && (a[0] !== b[0] || a[1] !== b[1]) ? made(kind, [a, b], inUnit(more)) : null);
  const tools: Tool<Thing>[] = [
    { id: "pin", name: "Pin", icon: "M4 12h10M17.5 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM4 8v8", clicks: 1, make: ([p]) => (p ? nextPin(now().items.filter((i) => i.kind === "pin"), p, at.unit(), at.style()) : null), hint: "Click where the wire is to end. R turns the last one, and the next is like it" },
    { id: "rectangle", name: "Rectangle", icon: "M4 6h16v12H4z", clicks: 2, make: two("rectangle", { fill: "background" }), hint: "Click two corners" },
    { id: "line", name: "Line", icon: "M4 18L10 7l5 7 5-9", clicks: 0, make: (p) => (p.length > 1 ? made("polyline", p, inUnit()) : null), hint: "Click each corner, and twice at the last one" },
    { id: "circle", name: "Circle", icon: "M12 20a8 8 0 1 0 0-16 8 8 0 0 0 0 16z", clicks: 2, make: ([a, b]) => (a && b && (a[0] !== b[0] || a[1] !== b[1]) ? made("circle", [a], inUnit({ radius: Math.round(Math.hypot(b[0] - a[0], b[1] - a[1]) * 1e6) / 1e6 })) : null), hint: "Click the middle, and then how large it is" },
    { id: "arc", name: "Arc", icon: "M4 17A9 9 0 0 1 20 17", clicks: 3, make: ([a, b, c]) => (a && b && c ? made("arc", bulge(a, b, c), inUnit()) : a && b ? made("polyline", [a, b], inUnit()) : null), hint: "Click both ends, and then how far out it goes" },
    { id: "text", name: "Text", icon: "M5 7V5h14v2M12 5v14M9 19h6", clicks: 1, once: true, make: ([p]) => (p ? made("text", [p], inUnit({ said: "Text" })) : null), hint: "Click where it is to be" },
  ];

  const where = saving(tab, "symbols", opened, () => now().name);
  const kit: Kit<Draft, Thing> = {
    title: opened.name ? `Symbol ${opened.name}` : "New Symbol",
    start: opened.draft,
    things,
    put,
    draw,
    tools,
    closed: (d) => d.like !== null,
    copy: copied,
    grids: GRIDS,
    grid: 1,
    head: (e) => heads(e),
    panel: (e) => (e.selection.size ? chosen(e, things(e.draft)) : whole(e)),
    views: [{ name: "Pins", show: (e, host) => showPins(e, host, () => e.again(true)) }],
    paint(ctx, pixel, d) {
      const ink = INK[page.theme], all = (base ?? d).items.filter((i) => i.kind === "pin" && here(i));
      ctx.strokeStyle = ctx.fillStyle = ink.grid;
      ctx.lineWidth = pixel;
      for (const p of all) {
        const [x, y] = p.points[0]!;
        ctx.beginPath();
        ctx.arc(x, y, 3.5 * pixel, 0, 2 * Math.PI);
        ctx.stroke();
        if (!p.hidden) continue;
        // Those that don't show on a sheet are faint here.
        const [u, v] = pinEnd(p);
        ctx.setLineDash([4 * pixel, 3 * pixel]);
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(u, v);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.font = `${p.size}px sans-serif`;
        ctx.fillText(`${p.number} ${p.name}`, u + 0.4, v - 0.4);
      }
    },
    foot: where.foot,
    async save(d) {
      const goal = await where.goal();
      if (typeof goal === "string") return goal;
      let draft = goal.library === null ? { ...d, name: opened.draft.name } : d;
      // Elsewhere there isn't the one that it is drawn as.
      if (draft.like && goal.library !== opened.library) draft = await invoke<Draft>("own_symbol", { project: tab.path, library: opened.library, draft });
      const why = await change(tab, "save_symbol", { draft, goal });
      if (!why) result = [draft.name, goal.library];
      return why;
    },
  };

  const heads = (e: Editor<Draft, Thing>) => {
    const all = (e.draft.like !== null && base) || e.draft, units = unitsOf(all), styles = stylesOf(all), set = (apply: () => void) => (apply(), e.select([]), e.again());
    const named = (n: number) => all.units.find((u) => u.unit === n && u.name)?.name;
    return [
      ...(units > 1 ? [pick("Unit", String(at.unit()), Array.from({ length: units }, (_, n) => [String(n + 1), named(n + 1) ?? letterOf(n + 1)] as const), (v) => set(() => (unit = Number(v))))] : []),
      ...(styles.length > 1 ? [pick("Drawn", String(at.style()), styles.map((s, n) => [String(n + 1), s] as const), (v) => set(() => (style = Number(v))))] : []),
    ];
  };

  /** What there is to know about the symbol itself. */
  const whole = (e: Editor<Draft, Thing>): Node[] => {
    const d = e.draft, set = (more: Partial<Draft>) => e.change({ ...d, ...more }), said = (label: string, name: string, more = {}) => text(label, field(d, name), (v) => e.change(withField(d, name, name === "Reference" ? v.trim().replace(/\?$/, "") : name === "Footprint" ? v.trim() : v)), more);
    const flag = (label: string, key: "inBom" | "onBoard" | "inPosFiles" | "jumpers", other = false) => (d[key] === null ? [] : [tick(label, d[key] !== other, (v) => set({ [key]: v !== other }))]);
    const more = d.fields.filter((f) => !KNOWN.includes(f.name) && !f.name.startsWith("ki_")), pins = (base ?? d).items.some((i) => i.kind === "pin"), units = unitsOf(d);
    return [
      ...(d.like !== null
        ? [el("p", { class: "note" }, `It is drawn as ${d.like}, and has only fields of its own. `, button("Give It a Drawing of Its Own", { class: "link" }, () => void invoke<Draft>("own_symbol", { project: tab.path, library: opened.library, draft: d }).then((own) => e.change(own, []), (why) => e.say(String(why)))))]
        : pins ? [] : [button("Pins from a Table…", { class: "primary" }, () => (fromTable(), e.view("Pins")))]),
      el("h3", {}, "Symbol"),
      ...(where.only() ? [] : [text("Name", d.name, (v) => e.change(renamed(d, v.trim())))]),
      said("Description", "Description"), said("Keywords", "ki_keywords"), said("Reference", "Reference", { placeholder: "U" }), said("Value", "Value"),
      said("Footprint", "Footprint", { placeholder: "None yet" }), said("Footprints that fit", "ki_fp_filters", { placeholder: "SOIC*3.9x4.9mm* DIP*" }), said("Datasheet", "Datasheet"),
      ...more.map((f) => text(f.name, f.said, (v) => e.change(v ? withField(d, f.name, v) : { ...d, fields: d.fields.filter((o) => o !== f) }), { title: "Empty it to take it out" })),
      adding(e),
      ...(d.like !== null ? [] : [
        el("h3", {}, "Pins"),
        tick("Names show", !d.namesHidden, (v) => set({ namesHidden: !v })), tick("Numbers show", !d.numbersHidden, (v) => set({ numbersHidden: !v })),
        tick("Names are inside", d.namesOffset > 0, (v) => set({ namesOffset: v ? 1.016 : 0 })),
        ...(d.namesOffset > 0 ? [size("How far inside", d.namesOffset, (v) => set({ namesOffset: v }), { least: 0 })] : []),
        ...flag("Those with the same number are connected", "jumpers"),
        el("h3", {}, "Units"),
        el("p", { class: "units" }, units > 1 ? `${units}, which are placed one by one ` : "All of it is placed at once. ", button("Add One", { class: "small", title: "With a copy of the last one" }, () => (unit = units + 1, e.change(withUnit(d), []))), ...(units > 1 ? [button(`Take out ${letterOf(at.unit())}`, { class: "small" }, () => e.change(withoutUnit(d, at.unit()), []))] : [])),
        ...(units > 1 ? [text("This one is called", d.units.find((u) => u.unit === at.unit() && u.name)?.name ?? "", (name) => set({ units: [...d.units.map((u) => (u.unit === at.unit() ? { ...u, name } : u)), ...(d.units.some((u) => u.unit === at.unit()) ? [] : [{ unit: at.unit(), style: 1, name }])] }), { placeholder: letterOf(at.unit()) })] : []),
        ...(d.styles.length ? [] : [tick("It has a De Morgan drawing too", d.demorgan, (v) => (style = 1, e.change(v ? { ...d, demorgan: true } : { ...d, demorgan: false, items: d.items.filter((i) => i.style < 2), units: d.units.filter((u) => u.style < 2) }, [])))]),
        el("h3", {}, "Use"),
        pick("It is", d.power, [["", "A part"], ["global", "A supply, for all sheets"], ["local", "A supply, for its sheet"]], (power) => set({ power })),
        ...flag("In the parts list", "inBom"), ...flag("On the board", "onBoard"), ...flag("In the file for placing parts", "inPosFiles"),
        ...(d.excludeFromSim === null ? [] : [tick("In simulations", !d.excludeFromSim, (v) => set({ excludeFromSim: !v }))]),
      ]),
      ...(where.within() ? [button(`Take It out of ${where.within()}…`, { class: "link" }, () => void remove(e, where.within()!))] : []),
    ];
  };
  const remove = async (e: Editor<Draft, Thing>, library: string) => {
    const { name } = opened, sure = await ask(`Take ${name} out of ${library}?`, "Schematics that have it keep their copy. You can undo this.", { out: "Take It Out", stay: "Cancel" }, null);
    if (sure !== "out") return;
    const why = await change(tab, "delete_symbol", { library, name });
    if (why) e.say(why);
    else e.close();
  };
  const adding = (e: Editor<Draft, Thing>) => button("Add a Field…", { class: "link" }, () => {
    const name = el("input", { "aria-label": "The name of the new field", placeholder: "Name of the field", autocomplete: "off", spellcheck: "false" }) as HTMLInputElement, link = document.activeElement as HTMLElement;
    name.addEventListener("change", () => {
      const called = name.value.trim(), d = e.draft;
      if (!called) return;
      if (d.fields.some((f) => f.name.toLowerCase() === called.toLowerCase())) return e.say(`There is a field ${called} already.`);
      const next = withField(d, called, "");
      e.change(next);
    });
    link.replaceWith(name);
    name.focus();
  });

  /** What those that are selected have. */
  const chosen = (e: Editor<Draft, Thing>, there: Map<string, Thing>): Node[] => {
    const all = [...e.selection].flatMap((k) => there.get(k) ?? []), is = (...kinds: string[]) => all.every((t) => kinds.includes(t.kind)), one = all.length === 1 ? all[0]! : null;
    const set = (more: Partial<Thing>) => e.changeSelected((t) => ({ ...t, ...more }));
    const word = (key: "name" | "number" | "said", label: string) => text(label, common(all, (t) => t[key]), (v) => set({ [key]: key === "said" ? v : v.trim() }));
    const far = (label: string, key: "length" | "size" | "numberSize" | "width" | "radius", least = 0) => size(label, common(all, (t) => t[key]), (v) => set({ [key]: v }), { least });
    const place = one && one.points.length === 1 ? ([0, 1] as const).map((k) => size("XY"[k]!, one.points[0]![k], (v) => set({ points: [k ? [one.points[0]![0], v] : [v, one.points[0]![1]]] }))) : [];
    const many = unitsOf(e.draft) > 1, styles = stylesOf(e.draft).length > 1;
    const shared = is("property") ? [] : [
      ...(many ? [tick("In every unit", common(all, (t) => !t.unit), (v) => set({ unit: v ? 0 : at.unit() }))] : []),
      ...(styles ? [tick("However it is drawn", common(all, (t) => !t.style), (v) => set({ style: v ? 0 : at.style() }))] : []),
    ];
    const titles: Record<string, string> = { pin: "Pin", property: "Field", text: "Text", text_box: "Text in a Box", rectangle: "Rectangle", polyline: "Line", circle: "Circle", arc: "Arc", bezier: "Curve" };
    const title = one ? (titles[one.kind] ?? one.kind) : is("pin") ? `${all.length} Pins` : `${all.length} Things`, side = (word_: string, from: Options) => from.map(([v]) => v).find((v) => v && word_.split(" ").includes(v)) ?? "";
    const justify = (label: string, mine: Options, other: Options, first: boolean) => pick(label, common(all, (t) => side(t.justify, mine)), mine, (v) => e.changeSelected((t) => ({ ...t, justify: (first ? [v, side(t.justify, other)] : [side(t.justify, other), v]).filter(Boolean).join(" ") })));
    return [
      el("h3", {}, title),
      ...(is("pin") ? [
        ...(one ? [word("number", "Number")] : []), word("name", "Name"),
        pick("Type", common(all, (t) => t.does), DOES, (does) => set({ does })), pick("Shape", common(all, (t) => t.shape), SHAPES, (shape) => set({ shape })),
        pick("Side", common(all, (t) => sideOf(t.angle)), SIDES.map((s) => [s, s[0]!.toUpperCase() + s.slice(1)] as const), (v) => set({ angle: { left: 0, bottom: 90, right: 180, top: 270 }[v as (typeof SIDES)[number]] })),
        ...place, far("Length", "length"), far("Name height", "size", 0.01), far("Number height", "numberSize", 0.01), tick("Hidden", common(all, (t) => t.hidden), (hidden) => set({ hidden })),
        ...(one ? [long("Also used as", one.others.map((o) => o.name).join("\n"), (v) => set({ others: v.split("\n").map((n) => n.trim()).filter(Boolean).map((name) => one.others.find((o) => o.name === name) ?? { name, does: one.does, shape: "line" }) }))] : []),
      ] : []),
      ...(is("property", "text", "text_box") ? [
        ...(one?.kind === "property" ? [text(one.name, field(e.draft, one.name), (v) => set({ said: one.name === "Reference" ? `${v.replace(/\?$/, "")}?` : v }))] : is("text", "text_box") ? [long("Text", common(all, (t) => t.said), (said) => set({ said }))] : []),
        ...place, far("Height", "size", 0.01), justify("Across", ACROSS, UPRIGHT, true), justify("Upright", UPRIGHT, ACROSS, false), tick("Bold", common(all, (t) => t.bold), (bold) => set({ bold })), tick("Italic", common(all, (t) => t.italic), (italic) => set({ italic })),
        ...(is("property") ? [tick("With its name", common(all, (t) => t.named), (named) => set({ named }))] : []),
      ] : []),
      ...(is("rectangle", "polyline", "circle", "arc", "bezier", "text_box") ? [
        ...(one?.kind === "circle" ? [...place, far("Radius", "radius", 0.01)] : one?.kind === "rectangle" ? [far("Round corners", "radius")] : []),
        far("Line width", "width"), pick("Line", common(all, (t) => t.dash), LINES, (dash) => set({ dash })), pick("Filled", common(all, (t) => t.fill), FILLS, (fill) => set({ fill })),
      ] : []),
      ...shared,
    ];
  };

  openEditor(kit, () => (result ? then(...result) : then(null, null)));
}
