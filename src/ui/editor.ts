// The window in which a symbol or a footprint is changed: its drawing, the tools for it, and what is selected beside it. What only
// one of the two has is in the kit that it is opened with. Nothing outside knows of a change before it is saved.

import { INK } from "../colours.ts";
import { commandFor, pressed, shown as written } from "../commands.ts";
import { type Grid, onGrid } from "../grid.ts";
import { Pane, type Pointer } from "../pane.ts";
import * as shapes from "../shapes.ts";
import type { Line, Shape } from "../shapes.ts";
import type { Doc, Point } from "../types.ts";
import { amount } from "../units.ts";
import { ask, whileOpen } from "./ask.ts";
import { $, el, icon, log, mac } from "./dom.ts";
import { choice } from "./keys.ts";
import { button, refill } from "./props.ts";
import { page } from "./shown.ts";

/** Draws something new with a few clicks. */
export interface Tool<S extends Shape> {
  id: string;
  name: string;
  /** The lines of its picture. */
  icon: string;
  /** How many clicks it takes. 0 is as many as the user wants. */
  clicks: number;
  make: (points: Point[]) => S | S[] | null;
  hint: string;
  /** Only one, and then it is to be filled in beside the drawing. */
  once?: boolean;
}
export interface Complaint {
  what: string;
  keys: string[];
}
export interface Editor<D, S extends Shape> {
  readonly draft: D;
  readonly selection: ReadonlySet<string>;
  /** Puts another draft in its place, to undo by itself, or together with the last one if both are `same`. */
  change(draft: D, select?: Iterable<string>, same?: object): void;
  /** Changes each thing that is selected. */
  changeSelected(how: (s: S) => S): void;
  select(keys: Iterable<string>): void;
  /** Draws it again after something else is to be seen of it. */
  again(fit?: boolean): void;
  say(why: string): void;
  /** Turns to one of the other views, or to the drawing for none. */
  view(name: string): void;
  /** Without saving, and without asking. */
  close(): void;
}
export interface Kit<D, S extends Shape> {
  title: string;
  start: D;
  /** What can be selected now, by a key that stays. */
  things: (d: D) => Map<string, S>;
  /** Puts others in the place of some, takes out those that are null, and adds some. Gives the keys of those. */
  put: (d: D, set: ReadonlyMap<string, S | null>, add?: readonly S[]) => [D, string[]];
  /** Copies of some, moved by so much. */
  copy: (d: D, things: readonly S[], by: Point) => S[];
  /** Where that takes more than it does for lines. */
  mirror?: (s: S, about: Point, down: boolean) => S;
  /** Is no matter when all of it is to show. */
  aside?: (s: S) => boolean;
  /** The layers that don't show. */
  hidden?: () => ReadonlySet<string>;
  /** `more`: what is beside it has more to say now. */
  draw: (d: D) => Promise<{ doc: Doc; complaints: Complaint[]; more?: boolean }>;
  tools: readonly Tool<S>[];
  /** Nothing can be drawn in it as it is. */
  closed?: (d: D) => boolean;
  /** From coarse to fine, and the one to begin with. */
  grids: readonly (readonly [size: number, name: string])[];
  grid: number;
  lines?: (s: S) => Line[];
  /** What is beside the drawing. */
  panel: (e: Editor<D, S>) => (Node | string)[];
  /** After the name. */
  head?: (e: Editor<D, S>) => Node[];
  /** Other ways to see it than as a drawing. */
  views?: readonly { name: string; show: (e: Editor<D, S>, host: HTMLElement) => void }[];
  /** Over the drawing. */
  paint?: (ctx: CanvasRenderingContext2D, pixel: number, d: D) => void;
  /** Where it is saved. */
  foot: (e: Editor<D, S>) => Node[];
  /** What is wrong, or nothing. */
  save: (d: D) => Promise<string>;
}

const canvas = el("canvas", { "aria-label": "The drawing", role: "img" }) as HTMLCanvasElement;
/** It stays, and goes into each window in turn. */
let pane: Pane | null = null;
let colour = () => {};
/** In the colours of the page, which can change. */
export const colourEditor = () => colour();

const SELECT = { id: "select", name: "Select", icon: "M5 3l6.5 16 2.2-6.3L20 10.5z", hint: "Click or draw a box. Drag to move" };
const TYPED = "input:not([type=checkbox]), select, textarea";

export function openEditor<D, S extends Shape>(kit: Kit<D, S>, done: () => void = () => {}): void {
  const box = el("dialog", { class: "dialog editor", "aria-labelledby": "editor-title" }) as HTMLDialogElement, lines = kit.lines ?? shapes.lines, mirror = kit.mirror ?? shapes.mirrored<S>;
  const head = el("div", { class: "head" }), bar = el("div", { class: "tools", role: "toolbar", "aria-label": "Tools", "aria-orientation": "vertical" }), side = el("div", { class: "props" }), other = el("div", { class: "other" });
  const where = el("span", { class: "muted where" }), hint = el("span", { class: "muted grow" }), why = el("p", { class: "why", role: "alert" }), foot = el("div", { class: "foot" }), checks = el("div", { class: "checks" });
  const view = (pane ??= new Pane(canvas)), stage = el("div", { class: "stage" }, canvas);
  /** Every draft since it was opened, and which one shows. */
  const all: D[] = [kit.start];
  let last: object | undefined, now = 0, saved = false, selection = new Set<string>(), tool: Tool<S> | null = null, points: Point[] = [], hover: Point | null = null, turn = 0, fits = true, size = kit.grid, shows = "";
  /** Those that are being moved or pulled, as they are at the moment. */
  let held: Map<string, S> | null = null, frame: [Point, Point] | null = null;

  const things = () => kit.things(all[now]!);
  const grid = (): Grid => ({ size: kit.grids[size]![0], origin: [0, 0] });
  const snap = ({ at, free }: Pointer): Point => (free ? [shapes.neat(at[0]), shapes.neat(at[1])] : onGrid(at, grid()));

  const e: Editor<D, S> = {
    get draft() {
      return all[now]!;
    },
    get selection() {
      return selection;
    },
    change(draft, select = selection, same) {
      if (same && same === last) all[now] = draft;
      else all.splice(++now, all.length, draft);
      last = same;
      // What is made from numbers shows as a whole while they change.
      if (same) fits = true;
      selection = new Set(select);
      why.textContent = "";
      show();
    },
    changeSelected(how) {
      const there = things();
      e.change(kit.put(e.draft, new Map([...selection].flatMap((k) => (there.has(k) ? [[k, how(there.get(k)!)] as const] : []))))[0]);
    },
    select(keys) {
      selection = new Set(keys);
      fill();
      view.draw();
    },
    again(fit = false) {
      if (fit) fits = true;
      colour();
      show();
    },
    say: (text) => void (why.textContent = text),
    view: (name) => showView(name),
    close: () => box.close(),
  };

  /** What is beside the drawing, once the field that is being left has given up the focus. */
  let filling = 0;
  const fill = () => {
    clearTimeout(filling);
    filling = window.setTimeout(() => {
      if (!box.open) return;
      const there = things();
      selection = new Set([...selection].filter((k) => there.has(k)));
      refill(side, kit.panel(e));
      refill(head, [el("h2", { id: "editor-title" }, kit.title), ...(kit.views ? [views()] : []), ...(kit.head?.(e) ?? []), el("span", { class: "grow" }), undo, redo]);
      refill(foot, kit.foot(e));
      undo.disabled = now === 0;
      const closed = kit.closed?.(e.draft) ?? false;
      bar.querySelectorAll("button").forEach((b, n) => void (b.disabled = closed && n > 0));
      redo.disabled = now === all.length - 1;
      if (shows) kit.views?.find((v) => v.name === shows)?.show(e, other);
    });
  };
  const show = () => {
    const mine = ++turn;
    fill();
    void kit.draw(e.draft).then(
      ({ doc, complaints, more }) => {
        if (mine !== turn || !box.open) return;
        if (more) fill();
        view.show({ ...doc, box: around(doc) }, !fits);
        fits = false;
        checks.replaceChildren(...(complaints.length ? [el("h3", {}, "To check"), ...complaints.map(({ what, keys }) => (keys.length ? button(what, { class: "link why" }, () => (showView(""), e.select(keys))) : el("p", { class: "why" }, what)))] : []));
      },
      (error) => void (mine === turn && (why.textContent = String(error))),
    );
  };
  /** With room for what isn't there yet. */
  const around = (doc: Doc): Doc["box"] => {
    const [a, b, c, d] = shapes.boxOf([...things().values()].filter((s) => !kit.aside?.(s)), lines) ?? [-10, -10, 10, 10], far = 4 * kit.grids[kit.grid]![0];
    return { ...doc.box, x: (a + c) / 2, y: (b + d) / 2, w: c - a + 2 * far, h: d - b + 2 * far };
  };

  const showView = (name: string) => {
    shows = name;
    box.classList.toggle("elsewhere", !!name);
    use(null);
    fill();
  };
  const views = () => el("div", { class: "group", role: "group", "aria-label": "Shown as" }, ...["", ...kit.views!.map((v) => v.name)].map((name) => button(name || "Drawing", { "aria-pressed": String(shows === name), class: "small" }, () => showView(name))));

  const use = (next: Tool<S> | null) => {
    [tool, points] = [next, []];
    bar.replaceChildren(...[SELECT, ...kit.tools].map((t, n) => {
      const b = button("", { class: "icon", title: `${t.name} (${n + 1})`, "aria-label": t.name, "aria-pressed": String(t.id === (tool?.id ?? "select")) }, () => use(t === SELECT ? null : (t as Tool<S>)));
      b.append(icon(t.icon));
      return b;
    }));
    hint.textContent = (next ?? SELECT).hint;
    canvas.style.cursor = next ? "crosshair" : "";
    view.draw();
  };
  const finish = (given = points) => {
    const made = [tool?.make(given) ?? []].flat() as S[];
    points = [];
    if (!made.length) return view.draw();
    const [draft, keys] = kit.put(e.draft, new Map(), made);
    e.change(draft, keys);
    if (!tool?.once) return;
    use(null);
    setTimeout(() => side.querySelector<HTMLInputElement>("textarea, input")?.select(), 20);
  };

  /** What a drag does from a place: pulls at a handle, moves what is there, or draws a box. */
  const drag = (from: Pointer) => {
    if (tool) return null;
    const there = things(), only = selection.size === 1 ? [...selection][0]! : null, one = only !== null ? there.get(only) : undefined;
    const pull = one ? shapes.handles(one).findIndex(([x, y]) => Math.hypot(x - from.at[0], y - from.at[1]) < 1.5 * from.tolerance) : -1;
    const end = () => {
      const moved = held;
      held = null;
      view.draw();
      if (moved && [...moved].some(([k, s]) => JSON.stringify(s) !== JSON.stringify(there.get(k)))) e.change(kit.put(e.draft, moved)[0]);
    };
    const cancel = () => ((held = frame = null), view.draw());
    if (one && pull >= 0) return { move: (p: Pointer) => ((held = new Map([[only!, shapes.pulled(one, pull, snap(p))]])), view.draw()), end, cancel };
    const key = shapes.at(there, from.at, 1.5 * from.tolerance, lines);
    if (key === null) {
      return {
        move: (p: Pointer) => ((frame = [from.at, p.at]), view.draw()),
        end: (p: Pointer) => {
          frame = null;
          const found = shapes.inBox(there, from.at, p.at, lines);
          e.select(from.shift ? [...selection, ...found] : found);
        },
        cancel,
      };
    }
    if (!selection.has(key)) e.select(from.shift ? [...selection, key] : [key]);
    const mine = [...selection].map((k) => [k, there.get(k)!] as const), origin = there.get(key)!.points[0]!;
    return {
      move: (p: Pointer) => {
        // Its first point goes to the grid, and the others with it.
        const to = snap({ ...p, at: [origin[0] + p.at[0] - from.at[0], origin[1] + p.at[1] - from.at[1]] });
        held = new Map(mine.map(([k, s]) => [k, shapes.moved(s, [to[0] - origin[0], to[1] - origin[1]])]));
        view.draw();
      },
      end,
      cancel,
    };
  };

  view.tool = {
    click(p, double) {
      if (tool) {
        const at = snap(p);
        if (double) return void (tool.clicks === 0 && finish());
        points = [...points, at];
        return tool.clicks && points.length >= tool.clicks ? finish() : view.draw();
      }
      if (double) return void side.querySelector<HTMLElement>("input")?.focus();
      const key = shapes.at(things(), p.at, 1.5 * p.tolerance, lines);
      if (!p.shift) e.select(key === null ? [] : [key]);
      else if (key !== null) e.select(selection.has(key) ? [...selection].filter((k) => k !== key) : [...selection, key]);
    },
    hover(p) {
      hover = p && snap(p);
      where.textContent = hover ? `${amount(hover[0], "mm")}, ${amount(hover[1], "mm")} mm` : "";
      if (tool) view.draw();
    },
    drag,
    paint(ctx, pixel) {
      const ink = INK[page.theme], there = things();
      const stroke = (all: Line[]) => {
        ctx.beginPath();
        for (const { points, closed } of all) points.forEach(([x, y], n) => (n ? ctx.lineTo(x, y) : ctx.moveTo(x, y))), closed && ctx.closePath();
        ctx.stroke();
      };
      // Where KiCad begins to count.
      ctx.strokeStyle = ink.grid;
      ctx.lineWidth = pixel;
      stroke([{ points: [[-1, 0], [1, 0]], closed: false }, { points: [[0, -1], [0, 1]], closed: false }]);
      kit.paint?.(ctx, pixel, e.draft);
      ctx.strokeStyle = ink.found;
      ctx.lineWidth = 2 * pixel;
      const chosen = [...selection].flatMap((k) => held?.get(k) ?? there.get(k) ?? []);
      for (const s of chosen) stroke(lines(s));
      if (chosen.length === 1)
        for (const [x, y] of shapes.handles(chosen[0]!)) {
          ctx.fillStyle = ink.back;
          ctx.fillRect(x - 3.5 * pixel, y - 3.5 * pixel, 7 * pixel, 7 * pixel);
          ctx.strokeRect(x - 3.5 * pixel, y - 3.5 * pixel, 7 * pixel, 7 * pixel);
        }
      ctx.strokeStyle = ink.tool;
      ctx.lineWidth = 1.5 * pixel;
      if (frame) stroke([{ points: [frame[0], [frame[1][0], frame[0][1]], frame[1], [frame[0][0], frame[1][1]]], closed: true }]);
      if (!tool || !hover) return;
      const made = [tool.make([...points, hover]) ?? []].flat() as S[];
      stroke(made.flatMap(lines));
      stroke([{ points: [[hover[0] - 5 * pixel, hover[1]], [hover[0] + 5 * pixel, hover[1]]], closed: false }, { points: [[hover[0], hover[1] - 5 * pixel], [hover[0], hover[1] + 5 * pixel]], closed: false }]);
    },
  };

  colour = () => view.set({ hidden: new Set(kit.hidden?.()), selection: [], dim: false, theme: page.theme, grid: grid() });
  const sizes = Object.assign(el("select", { "aria-label": "Grid", title: "The grid" }, ...kit.grids.map(([, name], n) => el("option", { value: String(n) }, name))) as HTMLSelectElement, { value: String(size) });
  const resize = (next: number) => {
    size = Math.max(0, Math.min(kit.grids.length - 1, next));
    sizes.value = String(size);
    colour();
  };
  sizes.addEventListener("change", () => (resize(Number(sizes.value)), sizes.blur()));

  const step = (by: number) => {
    const next = now + by;
    if (next < 0 || next >= all.length) return;
    [now, last] = [next, undefined];
    show();
  };
  const undo = button("", { class: "icon", title: `Undo (${written("Mod+Z", mac)})`, "aria-label": "Undo" }, () => step(-1)), redo = button("", { class: "icon", title: `Redo (${written("Shift+Mod+Z", mac)})`, "aria-label": "Redo" }, () => step(1));
  undo.append(icon("M8 5L3.5 9.5 8 14M4 9.5h10a5.5 5.5 0 0 1 0 11h-3"));
  redo.append(icon("M16 5l4.5 4.5L16 14M20 9.5H10a5.5 5.5 0 0 0 0 11h3"));

  const selected = (how: (s: S, about: Point) => S) => () => {
    if (!selection.size) return;
    const there = things(), mine = [...selection].map((k) => there.get(k)!);
    // One by itself around where it is, and several around their middle.
    const [a, b, c, d] = shapes.boxOf(mine, lines)!, about: Point = mine.length === 1 && mine[0]!.points.length === 1 ? mine[0]!.points[0]! : onGrid([(a + c) / 2, (b + d) / 2], grid());
    e.changeSelected((s) => how(s, about));
  };
  const save = async () => {
    // What is still being typed belongs to it.
    (document.activeElement as HTMLElement | null)?.blur();
    ok.disabled = true;
    const wrong = await kit.save(e.draft);
    ok.disabled = false;
    why.textContent = wrong;
    if (wrong) return;
    saved = true;
    box.close();
    done();
  };
  const close = async () => {
    if (now > 0 && !(await ask("Close without saving?", "What you changed here would be lost.", { lose: "Don't Save", stay: "Go On" }, null).then((a) => a === "lose"))) return;
    box.close();
  };
  /** What the commands of the menu do here. */
  const does: Record<string, () => void> = {
    undo: () => step(-1), redo: () => step(1), save: () => void save(),
    "select-all": () => e.select(things().keys()), "select-none": () => e.select([]),
    duplicate: () => {
      const there = things(), g = grid().size, by: Point = [2 * g, 2 * g];
      const [draft, keys] = kit.put(e.draft, new Map(), kit.copy(e.draft, [...selection].map((k) => there.get(k)!), by));
      if (keys.length) e.change(draft, keys);
    },
    turn: selected((s, about) => shapes.turned(s, about, 90)), "turn-back": selected((s, about) => shapes.turned(s, about, -90)),
    "mirror-across": selected((s, about) => mirror(s, about, false)), "mirror-down": selected((s, about) => mirror(s, about, true)),
    delete: () => void (selection.size && e.change(kit.put(e.draft, new Map([...selection].map((k) => [k, null])))[0], [])),
    fit: () => view.fit(), "zoom-in": () => view.zoom(1.4), "zoom-out": () => view.zoom(1 / 1.4), "grid-finer": () => resize(size + 1), "grid-coarser": () => resize(size - 1),
  };
  const ok = button("Save", { class: "primary", title: `Save it with the project's changes (${written("Mod+S", mac)})` }, () => void save());

  box.addEventListener("cancel", (event) => event.preventDefault());
  box.addEventListener("keydown", (event) => {
    const on = event.target as HTMLElement, typing = on.matches(TYPED);
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      if (typing) return on.blur(), box.focus();
      if (view.cancel()) return;
      if (points.length) return void ((points = []), view.draw());
      if (tool) return use(null);
      if (shows) return showView("");
      return selection.size ? e.select([]) : void close();
    }
    if (typing) return void (event.key === "Enter" && !on.matches("textarea") && on.blur());
    const keys = pressed(event, mac), arrow = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, Point>)[event.key];
    if (!keys || /\b(Mod|Ctrl)\+/.test(keys)) return;
    const digit = Number(event.key), command = commandFor(keys, "schematic", choice, mac);
    if (arrow && selection.size && !shows) e.changeSelected((s) => shapes.moved(s, [arrow[0] * grid().size * (event.shiftKey ? 10 : 1), arrow[1] * grid().size * (event.shiftKey ? 10 : 1)]));
    else if (event.key === "Enter" && tool?.clicks === 0) finish();
    else if (digit >= 1 && digit <= kit.tools.length + 1 && !shows && !(digit > 1 && kit.closed?.(e.draft))) use(digit === 1 ? null : kit.tools[digit - 2]!);
    else if (command && does[command.id] && !shows) does[command.id]!();
    else return;
    event.preventDefault();
    event.stopPropagation();
  });
  const over = whileOpen(box, (id) => (does[id] ? does[id]!() : undefined));
  box.addEventListener("close", () => {
    over();
    turn++;
    clearTimeout(filling);
    colour = () => {};
    view.tool = { click: () => {} };
    view.show(null);
    box.remove();
    if (!saved) done();
  });

  box.append(head, el("div", { class: "middle" }, bar, stage, other, el("div", { class: "beside" }, side, checks)), el("div", { class: "line" }, where, hint, sizes), why, el("div", { class: "actions" }, foot, button("Cancel", {}, () => void close()), ok));
  $("body").append(box);
  box.showModal();
  box.focus();
  colour();
  use(null);
  show();
  log(`edits ${kit.title}`);
}
