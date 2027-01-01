// The table of all parts, with a column for each field, to fill in many at once.

import { columnsOf, filtered, fixed, type Row, rowsOf, sorted, valueOf, type Written } from "../table.ts";
import type { Project } from "../project.ts";
import { $, el } from "./dom.ts";
import { canChange, noteOn, setField, written } from "./fields.ts";
import { onCurrentChange } from "./layout.ts";
import { notice } from "./notice.ts";
import { onDetail, select } from "./selection.ts";
import { shown, type Tab } from "./shown.ts";

/** How a tab has its table. */
interface View {
  words: string;
  by: string;
  down: boolean;
  /** The column of the cells that are selected. Their rows are the parts that are. */
  column: string;
  /** Where a range begins, and the cell that is typed in. */
  from: string;
  at: string;
  /** Columns that nothing is filled in of yet. */
  more: string[];
}
const views = new WeakMap<Tab, View>();
const viewOf = (tab: Tab): View => views.get(tab) ?? views.set(tab, { words: "", by: "Reference", down: false, column: "Value", from: "", at: "", more: [] }).get(tab)!;

/** What the table was made from. */
let of: { tab: Tab; project: Project; known: Written } | null = null;
let rows = new Map<string, Row>(), order: string[] = [], columns: string[] = [], widths = "";
/** The cell that is being typed in. */
let open: { end: (does: boolean) => boolean; row: HTMLElement; ref: string } | null = null;

const host = $("#parts-table"), filter = $<HTMLInputElement>("#parts-filter"), why = $("#parts-why");
const head = el("div", { class: "row head", role: "row" }), body = el("div", { class: "body", role: "presentation" });
host.append(head, body);
/** As in styles.css. */
const HIGH = 26;

const selected = () => new Set(shown.selection.flatMap((s) => (s.type === "ref" ? [s.key] : [])));
const chosen = (): Row[] => {
  const all = selected();
  return order.flatMap((ref) => (all.has(ref) ? [rows.get(ref)!] : []));
};

/** Puts them in order. It stays like this while fields are filled in, so that nothing jumps away. */
function arrange(): void {
  const { words, by, down } = viewOf(shown);
  order = sorted(filtered([...rows.values()], words), by, down).map((r) => r.ref);
}

/** Takes over the order for other references, and for parts that are new or gone. */
function keepOrder(before: Map<string, Row>): void {
  const key = (r: Row) => [...r.ids].sort().join(), fresh = new Map([...rows.values()].filter((r) => !before.has(r.ref)).map((r) => [key(r), r.ref]));
  order = order.flatMap((ref) => {
    if (rows.has(ref)) return [ref];
    const now = fresh.get(key(before.get(ref)!));
    if (!now) return [];
    fresh.delete(key(before.get(ref)!));
    return [now];
  });
  order.push(...fresh.values());
}

function measure(): void {
  const view = viewOf(shown), named = columnsOf([...rows.values()]);
  view.more = view.more.filter((c) => !named.includes(c));
  columns = [...named, ...view.more];
  if (!columns.includes(view.column)) view.column = "Value";
  const all = [...rows.values()];
  // Letters of the font that the table has are about this wide.
  widths = columns.map((c) => `${Math.round(Math.min(320, 20 + Math.max(c.length + 2, ...all.map((r) => valueOf(r, c).length), 8) * 7.2))}px`).join(" ");
  host.style.setProperty("--columns", widths);
}

function cell(row: Row, column: string, on: boolean): HTMLElement {
  const view = viewOf(shown), value = valueOf(row, column), no = fixed(column, [row]);
  const c = el("div", { role: "gridcell", "data-column": column, class: `${column === view.column && on ? "on" : ""}${row.ref === view.at && column === view.column ? " at" : ""}${no ? " muted" : ""}`, title: no ?? value }, value.replaceAll("\n", " "));
  c.setAttribute("aria-selected", String(column === view.column && on));
  return c;
}

/** Only the rows that can be seen are there. */
function draw(): void {
  const all = selected(), from = Math.max(0, Math.floor(host.scrollTop / HIGH) - 10), to = Math.ceil((host.scrollTop + host.clientHeight) / HIGH) + 10;
  const here = order.slice(from, to).map((ref, n) => {
    if (open?.ref === ref) return open.row;
    const row = rows.get(ref)!, on = all.has(ref), line = el("div", { class: "row", role: "row", "data-ref": ref, "aria-rowindex": String(from + n + 2) }, ...columns.map((c) => cell(row, c, on)));
    line.style.top = `${(from + n) * HIGH}px`;
    return line;
  });
  body.style.height = `${order.length * HIGH}px`;
  if (open && !here.includes(open.row)) here.push(open.row);
  // What is typed in would lose the focus if it were put there again.
  for (const old of [...body.children]) if (old !== open?.row) old.remove();
  for (const line of here) if (line !== open?.row) body.append(line);
  const count = all.size && chosen().length;
  $("#parts-count").textContent = `${order.length === rows.size ? "" : `${order.length.toLocaleString("en-GB")} of `}${rows.size.toLocaleString("en-GB")} ${rows.size === 1 ? "part" : "parts"}${count ? ` · ${count.toLocaleString("en-GB")} selected` : ""}`;
}

function drawHead(): void {
  const { by, down } = viewOf(shown);
  head.replaceChildren(...columns.map((c) => {
    const b = el("button", { role: "columnheader", "data-column": c, title: `Sort by ${c}`, ...(c === by ? { "aria-sort": down ? "descending" : "ascending" } : {}) }, el("span", { class: "name" }, c), ...(c === by ? [down ? "↓" : "↑"] : []));
    b.addEventListener("click", () => {
      const view = viewOf(shown);
      view.down = view.by === c && !view.down;
      view.by = c;
      arrange();
      drawHead();
      draw();
    });
    return b;
  }));
}

/** Call when something else is to be seen. The fields are asked for anew if the project is another one than before. */
function show(): void {
  if (shown.layout !== "parts") return;
  const tab = shown, { project } = tab, view = viewOf(tab);
  $("#parts .none").hidden = !project || project.sheets.length > 0 || project.board !== null;
  if (!project) return void ((of = null), (rows = new Map()), (order = []), (columns = []), head.replaceChildren(), draw());
  if (of?.project === project) return draw();
  const same = of?.tab === tab;
  const take = (known: Written, keeps: boolean) => {
    open?.end(false);
    const before = rows;
    rows = new Map(rowsOf(project, known).map((r) => [r.ref, r]));
    of = { tab, project, known };
    if (keeps) keepOrder(before);
    else arrange();
    measure();
    drawHead();
    draw();
  };
  if (!same) {
    filter.value = view.words;
    host.scrollTo(0, 0);
    take(new Map(), false);
  }
  // Until then those from before the change are there.
  written(tab).then((known) => tab === shown && tab.project === project && shown.layout === "parts" && take(known, same), (e) => {
    if (tab !== shown) return;
    take(new Map(), same);
    if (canChange()) notice(String(e), tab);
  });
}

let drawing = 0;
host.addEventListener("scroll", () => {
  cancelAnimationFrame(drawing);
  drawing = requestAnimationFrame(draw);
});
new ResizeObserver(() => shown.layout === "parts" && draw()).observe(host);

/** Selects the parts from one row to another, or a single one. */
function pick(ref: string, column: string, more: "" | "range" | "one" = ""): void {
  const view = viewOf(shown);
  why.textContent = "";
  view.column = column;
  view.at = ref;
  if (more === "one") {
    view.from = ref;
    const all = selected(), had = all.delete(ref);
    if (!had) all.add(ref);
    return go([...all]);
  }
  if (more !== "range" || !order.includes(view.from)) view.from = ref;
  const [a, b] = [order.indexOf(view.from), order.indexOf(ref)].sort((x, y) => x - y) as [number, number];
  go(order.slice(a, b + 1));
}
function go(refs: string[]): void {
  select(refs.map((key) => ({ type: "ref", key })));
  reveal();
}

/** Scrolls to the cell in use. */
function reveal(): void {
  const view = viewOf(shown), n = order.indexOf(view.at), top = n * HIGH;
  if (n < 0) return;
  const room = host.clientHeight - HIGH;
  if (top < host.scrollTop) host.scrollTop = top;
  else if (top + HIGH > host.scrollTop + room) host.scrollTop = top + HIGH - room;
  const c = head.children[columns.indexOf(view.column)] as HTMLElement | undefined;
  if (!c) return;
  if (c.offsetLeft < host.scrollLeft) host.scrollLeft = c.offsetLeft;
  else if (c.offsetLeft + c.offsetWidth > host.scrollLeft + host.clientWidth) host.scrollLeft = c.offsetLeft + c.offsetWidth - host.clientWidth;
}

/** Opens the cell in use. What is typed goes into all that are selected. */
function type(start?: string): void {
  const tab = shown, view = viewOf(tab), { column } = view, all = chosen(), row = rows.get(view.at);
  if (!canChange() || !row || !all.length) return;
  const no = fixed(column, all);
  if (no) return void (why.textContent = no);
  reveal();
  draw();
  const line = body.querySelector<HTMLElement>(`[data-ref="${CSS.escape(row.ref)}"]`), at = line?.children[columns.indexOf(column)];
  if (!line || !at) return;
  const input = el("input", { "aria-label": `${column} of ${row.ref}`, spellcheck: "false", autocomplete: "off" }) as HTMLInputElement, note = noteOn(column, all);
  const below = el("div", { class: "below", role: "alert" }), say = (text: string) => void ((below.textContent = text), (below.hidden = !text));
  input.value = start ?? valueOf(row, column);
  say([...(all.length > 1 ? [`For ${all.length.toLocaleString("en-GB")} parts`] : []), ...(note ? [note] : [])].join(". "));
  const end = (does: boolean): boolean => {
    if (open !== mine) return true;
    const wrong = does ? setField(tab, all, column, input.value) : undefined;
    if (wrong) {
      input.setAttribute("aria-invalid", "true");
      say(wrong);
      return false;
    }
    open = null;
    draw();
    return true;
  };
  const mine = (open = { end, row: line, ref: row.ref });
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (!["Enter", "Tab", "Escape"].includes(e.key)) return;
    e.preventDefault();
    if (!end(e.key !== "Escape")) return;
    host.focus();
    if (e.key === "Tab") across(e.shiftKey ? -1 : 1);
    else if (e.key === "Enter" && all.length === 1) down(1);
  });
  input.addEventListener("blur", () => end(true) || end(false));
  at.replaceChildren(input, below);
  at.classList.add("open");
  input.focus();
  if (start === undefined) input.select();
}

/** Goes to another row. With `more` those on the way are selected too. */
function down(by: number, more = false): void {
  const view = viewOf(shown), at = order[Math.max(0, Math.min(order.length - 1, order.indexOf(view.at) + by))];
  if (at) pick(at, view.column, more ? "range" : "");
}
/** Goes to another column, with the same rows. */
function across(by: number): void {
  const view = viewOf(shown);
  view.column = columns[Math.max(0, Math.min(columns.length - 1, columns.indexOf(view.column) + by))] ?? view.column;
  why.textContent = "";
  reveal();
  draw();
}

const cellAt = (e: Event) => {
  const c = (e.target as HTMLElement).closest<HTMLElement>("[role=gridcell]"), ref = c?.closest<HTMLElement>("[data-ref]")?.dataset.ref;
  return ref !== undefined && c ? { ref, column: c.dataset.column!, typing: c.classList.contains("open") } : null;
};
body.addEventListener("pointerdown", (e) => {
  const c = cellAt(e);
  if (!c || c.typing || e.button) return;
  e.preventDefault();
  if (open && !open.end(true)) return;
  host.focus({ preventScroll: true });
  pick(c.ref, c.column, e.shiftKey ? "range" : e.metaKey || e.ctrlKey ? "one" : "");
  if (e.shiftKey || e.metaKey || e.ctrlKey) return;
  const over = (e: PointerEvent) => {
    const now = cellAt(e);
    if (now && now.ref !== viewOf(shown).at) pick(now.ref, c.column, "range");
  };
  body.addEventListener("pointermove", over);
  addEventListener("pointerup", () => body.removeEventListener("pointermove", over), { once: true });
});
body.addEventListener("dblclick", (e) => cellAt(e)?.typing === false && type());

const PAGE = () => Math.max(1, Math.floor(host.clientHeight / HIGH) - 2);
host.addEventListener("keydown", (e) => {
  if (e.metaKey || e.ctrlKey || e.altKey || (e.target as HTMLElement).matches("button")) return;
  const by = ({ ArrowUp: -1, ArrowDown: 1, PageUp: -PAGE(), PageDown: PAGE(), Home: -order.length, End: order.length } as Record<string, number>)[e.key];
  if (by) down(by, e.shiftKey);
  else if (e.key === "ArrowLeft" || e.key === "ArrowRight") across(e.key === "ArrowLeft" ? -1 : 1);
  else if (e.key === "Enter" || e.key === "F2") type();
  else if (e.key === "Tab") return;
  else if (e.key === "Delete" || e.key === "Backspace") {
    const all = chosen(), no = all.length ? fixed(viewOf(shown).column, all) : undefined;
    if (all.length && canChange()) why.textContent = no ?? setField(shown, all, viewOf(shown).column, "") ?? "";
  } else if (e.key.length === 1) type(e.key);
  else return;
  e.preventDefault();
  e.stopPropagation();
});

filter.addEventListener("input", () => {
  viewOf(shown).words = filter.value;
  arrange();
  host.scrollTop = 0;
  draw();
});
filter.addEventListener("keydown", (e) => {
  if (e.key === "Escape") (filter.value = ""), filter.dispatchEvent(new Event("input"));
  else if (e.key !== "Enter" && e.key !== "ArrowDown") return;
  e.stopPropagation();
  e.preventDefault();
  host.focus();
  if (e.key !== "Escape" && order[0]) pick(order[0], viewOf(shown).column);
});

const add = $("#parts-add"), called = $<HTMLInputElement>("#parts-new");
const adding = (on: boolean) => void ((add.hidden = on), (called.hidden = !on), (called.value = ""), (why.textContent = ""));
add.addEventListener("click", () => (adding(true), called.focus()));
called.addEventListener("blur", () => adding(false));
called.addEventListener("keydown", (e) => {
  if (e.key !== "Enter" && e.key !== "Escape") return;
  e.stopPropagation();
  const name = called.value.trim(), view = viewOf(shown), there = columns.find((c) => c.toLowerCase() === name.toLowerCase());
  if (e.key === "Enter" && name) {
    if (!there) view.more.push(name);
    view.column = there ?? name;
    measure();
    drawHead();
    draw();
    view.at ||= order[0] ?? "";
    reveal();
  }
  host.focus();
});

/** All that are there after filtering. */
export const selectRows = (): void => go([...order]);

onDetail(() => {
  // What was found or clicked elsewhere comes into view.
  const [first] = shown.layout === "parts" ? selected() : [], view = viewOf(shown);
  if (first !== undefined && !selected().has(view.at)) view.at = view.from = first;
  show();
  if (first !== undefined && view.at === first && document.activeElement !== host) reveal();
});
onCurrentChange(show);
