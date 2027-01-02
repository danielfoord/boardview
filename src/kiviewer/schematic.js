import { cellText, cornersFrom, inBox, tableLines } from "../boxes.ts";
import { connectSchematic } from "./connectivity.js";
import { leaf, stem } from "./project-files.js";
import {
  arc,
  bounds,
  closed,
  eachPiece,
  finish,
  path,
  rect,
  rotate,
  sheet,
} from "./model.js";
import { pageOf, titleFields } from "./worksheet.js";
import { textWidth } from "./stroke-font.js";
import {
  all,
  angle,
  dashOf,
  fontOf,
  get,
  graphic,
  hidden,
  justifyOf,
  pictureOf,
  properties,
  propertyList,
  props,
  pts,
  val,
  xy,
} from "./sexpr.js";

const TIP = 0.381;
const UP = -90;

// Drawing settings saved with the project. KiCad stores lengths in mils.
export function drawingRules(config) {
  const saved = config?.schematic?.drawing || {},
    number = (key, standard) =>
      Number.isFinite(saved[key]) ? saved[key] : standard,
    line = (number("default_line_thickness", 6) || 6) * 0.0254;
  return {
    line,
    pinSymbol: number("pin_symbol_size", 25) * 0.0254,
    labelMargin: number("label_size_ratio", 0.375),
    textOffset: number("text_offset_ratio", 0.15),
    pinText: (10 + Math.round(24 * number("text_offset_ratio", 0.15))) * 0.0254,
    junction:
      line * ([0, 1.7, 4, 6, 9, 12][number("junction_size_choice", 3)] ?? 6),
  };
}
// Set for each sheet by schematic(). Parsing a sheet is synchronous.
let rules = drawingRules();
// The ids of the sheets down to this one: "/root/sheet". A file that is used
// for more than one sheet is read once for each.
let here = "";
// What the file says about this use of a symbol or a sheet.
const instance = (n) =>
  all(get(n, "instances"), "project")
    .flatMap((project) => all(project, "path"))
    .find((path) => path[1] === here);

// Pen width of schematic text, and the width KiCad assumes when sizing it.
function textStyle(n) {
  const font = fontOf(n, 1.27);
  const least = Math.min(font.size, font.wide);
  const fixed = font.thickness || (font.bold && least / 5);
  const pen = Math.min(fixed || rules.line, least / 4);
  return { ...font, pen, extent: fixed ? pen : font.size / 8 };
}
const along = (a, [x, y], [u, v]) => {
  const [dx, dy] = rotate([u, v], -a);
  return [x + dx, y + dy];
};
const heading = (n, turn = 0) =>
  ((((+get(n, "at")?.[3] || 0) + turn) % 360) + 360) % 360;

// Text that starts at a point and runs outward in one of four directions. It
// is always drawn upright, reading from the left or from the bottom.
function outward(a, at, str, style, attrs) {
  return {
    ...style,
    str,
    x: at[0],
    y: at[1],
    angle: a % 180 ? UP : 0,
    align: a < 180 ? "left" : "right",
    ...attrs,
  };
}

function flag(shape, h) {
  if (shape === "input")
    return [
      [0, 0],
      [h, h],
      [2 * h, h],
      [2 * h, -h],
      [h, -h],
    ];
  if (shape === "output")
    return [
      [2 * h, 0],
      [h, -h],
      [0, -h],
      [0, h],
      [h, h],
    ];
  if (shape === "passive")
    return [
      [0, -h],
      [2 * h, -h],
      [2 * h, h],
      [0, h],
    ];
  return [
    [0, 0],
    [h, -h],
    [2 * h, 0],
    [h, h],
  ];
}

// Returns the text and, except for local labels, its outline.
function labelItems(n, net) {
  const k = n[0],
    at = xy(n),
    a = heading(n),
    style = textStyle(n),
    { size } = style,
    shape = val(n, "shape");
  if (k === "label")
    return [
      outward(a, at, n[1], style, {
        layer: "Labels",
        net,
        valign: "bottom",
        drop: -rules.textOffset * size - style.extent,
      }),
    ];
  if (k === "hierarchical_label")
    return [
      outward(
        a,
        along(a, at, [(1 + rules.textOffset) * size, 0]),
        n[1],
        style,
        {
          layer: "Hierarchical labels",
          net,
        },
      ),
      path(
        closed(flag(shape, size / 2).map((p) => along(a, at, p))),
        "Hierarchical labels",
        style.pen,
        { net },
      ),
    ];
  const margin = rules.labelMargin * size,
    tip = size / 2 + margin,
    h = tip + style.extent,
    two = shape === "bidirectional" || shape === "tri_state",
    start = two || shape === "input" ? tip : 0,
    item = outward(a, at, n[1], style, {
      layer: "Global labels",
      net,
      drop: 0.0715 * size,
    });
  const end =
    start + textWidth(item) + 2 * margin + 4 * style.extent - 0.2 * size;
  const text = along(a, at, [margin + (start ? 0.75 * size : 0), 0]);
  item.x = text[0];
  item.y = text[1];
  const outline = [
    [start, h],
    [end, h],
    ...(two || shape === "output" ? [[end + tip, 0]] : []),
    [end, -h],
    [start, -h],
    ...(start ? [[0, 0]] : []),
  ];
  return [
    item,
    path(
      closed(outline.map((p) => along(a, at, p))),
      "Global labels",
      style.pen,
      { net },
    ),
  ];
}

// Free text and the fields of sheets and net class flags.
function plainText(n, str, attrs) {
  if (!str || hidden(n)) return;
  const [x, y] = xy(n);
  return {
    ...textStyle(n),
    ...justifyOf(n),
    str,
    x,
    y,
    angle: angle(n) % 180 ? UP : 0,
    ...attrs,
  };
}

const square = (n) => {
  const [x, y] = xy(n),
    [w, h] = xy(n, "size");
  return [
    [x, y],
    [x + w, y],
    [x + w, y + h],
    [x, y + h],
  ];
};
// A frame with text wrapped to fit between its margins, or a cell of a table.
function textBox(n, str = n[1], cell = false) {
  const points = square(n),
    style = { ...textStyle(n), ...justifyOf(n), mirror: false },
    width = +val(get(n, "stroke"), "width") || 0,
    margin = Math.max(width, 0) / 2 + style.size * 0.75,
    [left, top, right, bottom] = get(n, "margins")?.slice(1).map(Number) || [
      margin,
      margin,
      margin,
      margin,
    ];
  const border = drawing(
    ["rectangle", ["start", ...points[0]], ["end", ...points[2]], ...n.slice(2)],
    (p) => p,
    { layer: "Drawings" },
  ).filter((i) => !cell || i.fill);
  if (!str) return border;
  const text = {
    ...style,
    str,
    angle: angle(n) % 180 ? UP : 0,
    layer: "Text",
  };
  return [
    ...border,
    inBox(text, points, { left, top, right, bottom }, style.extent),
  ];
}
function table(n) {
  const cells = all(get(n, "cells"), "table_cell"),
    columns = +val(n, "column_count") || 1,
    border = get(n, "border"),
    separators = get(n, "separators"),
    texts = cells.map((c) => ({ text: c[1] })),
    turn = angle(cells[0]) % 180 ? UP : 0;
  const stroke = (of) => {
    const width = +val(get(of, "stroke"), "width") || rules.line;
    return { width, dash: dashOf(get(of, "stroke"), width) };
  };
  const spans = cells.map(
    (c) => get(c, "span")?.slice(1).map(Number) || [1, 1],
  );
  const lines = tableLines(
    cells.map((c, i) => ({
      text: c[1],
      span: spans[i],
      corners: cornersFrom(square(c), turn),
    })),
    {
      columns,
      outside: val(border, "external") === "yes",
      header: val(border, "header") === "yes",
      betweenRows: val(separators, "rows") === "yes",
      betweenColumns: val(separators, "cols") === "yes",
      border: stroke(border),
      separators: stroke(separators),
    },
  );
  return [
    ...cells.flatMap((c, i) =>
      spans[i][0] && spans[i][1]
        ? textBox(c, cellText(texts, columns, i), true)
        : [],
    ),
    ...lines.map(({ points, stroke: { width, dash } }) =>
      path(points, "Drawings", width, dash && { dash }),
    ),
  ];
}

// Symbol fields turn and mirror with the symbol but stay readable: KiCad
// transforms their box, then centres upright text in it.
function fieldText(n, str, place, turned, attrs) {
  if (!str || hidden(n)) return;
  const style = textStyle(n),
    { size, extent, italic } = style,
    { align, valign } = justifyOf(n),
    vertical = angle(n) % 180 !== 0,
    lines = str.split("\n").length;
  const w =
    textWidth({ ...style, str }) / 2 +
    1.5 * extent -
    0.1 * size -
    (italic ? size / 16 : 0);
  const h = 0.415 * size + 1.245 * extent + ((lines - 1) / 2) * 1.61 * size;
  const side = { left: 1, right: -1, top: 1, bottom: -1 };
  let offset = [(side[align] || 0) * w, (side[valign] || 0) * h];
  if (vertical) offset = rotate(offset, UP);
  const [dx, dy] = place(offset),
    [x, y] = xy(n),
    drawn = vertical !== turned ? UP : 0,
    [ix, iy] = rotate([italic ? size / 16 : 0, 0], drawn);
  return {
    ...style,
    str,
    x: x + dx + ix,
    y: y + dy + iy,
    angle: drawn,
    ...attrs,
  };
}

// A shape may need a separate fill: bodies sit behind everything else, and
// KiCad closes filled arcs at their centre.
function drawing(n, move, attrs) {
  const line = graphic(n, move, attrs);
  if (!line) return [];
  const { fill: solid, ...rest } = line;
  const type = val(get(n, "fill"), "type");
  const body = type === "background" || type === "color";
  const items = [];
  if (body || solid)
    items.push({
      ...rest,
      points:
        n[0] === "arc" && line.centre
          ? [...line.points, line.centre]
          : line.points,
      fill: true,
      solid: true,
      body,
    });
  if (line.width > 0) items.push(rest);
  return items;
}

const unitName = (n) =>
  (n > 26 ? String.fromCharCode(64 + Math.floor((n - 1) / 26)) : "") +
  String.fromCharCode(65 + ((n - 1) % 26));

// The tail of a pin, its decorations, name and number.
function pinItems(g, part, move, attrs) {
  const a = xy(g),
    length = +val(g, "length") || 0,
    [dx, dy] = rotate([length, 0], -angle(g)),
    tip = move(a),
    end = move([a[0] + dx, a[1] + dy]),
    // Direction from the tip towards the body, also for zero-length pins.
    far = move([
      a[0] + rotate([1, 0], -angle(g))[0],
      a[1] + rotate([1, 0], -angle(g))[1],
    ]),
    dir = [Math.round(far[0] - tip[0]), Math.round(far[1] - tip[1])],
    vertical = dir[1] !== 0,
    // Decorations and texts sit above horizontal pins and left of vertical ones.
    side = vertical ? [-1, 0] : [0, -1],
    at = (p, u, v = 0) => [
      p[0] + dir[0] * u + side[0] * v,
      p[1] + dir[1] * u + side[1] * v,
    ];
  const number = get(g, "number"),
    name = get(g, "name"),
    numberStyle = textStyle(number || []),
    nameStyle = textStyle(name || []),
    out = rules.pinSymbol || numberStyle.size / 2,
    inside = rules.pinSymbol || nameStyle.size / 2,
    shape = g[2],
    stroke = (points) => path(points, "Pins", rules.line, attrs);
  const items = [];
  let start = end;
  if (shape === "inverted" || shape === "inverted_clock") {
    start = at(end, -2 * out);
    items.push(stroke(arc(at(end, -out), out)));
  } else if (shape === "edge_clock_high") {
    start = at(end, -2 * out);
    items.push(stroke([at(end, 0, out), start, at(end, 0, -out)]));
  }
  if (/^(inverted_)?clock$|^clock_low$/.test(shape))
    items.push(
      stroke([at(end, 0, inside), at(end, 2 * inside), at(end, 0, -inside)]),
    );
  if (shape === "input_low" || shape === "clock_low")
    items.push(stroke([at(end, -2 * out), at(end, -2 * out, 2 * out), end]));
  if (shape === "output_low")
    items.push(stroke([at(end, 0, 2 * out), at(end, -2 * out)]));
  if (shape === "non_logic")
    for (const s of [1, -1])
      items.push(stroke([at(end, -out, s * out), at(end, out, -s * out)]));
  if (g[1] === "no_connect")
    for (const s of [1, -1])
      items.push(stroke([at(tip, -TIP, s * TIP), at(tip, TIP, -s * TIP)]));

  const settings = get(part, "pin_names"),
    offset = +(val(settings, "offset") ?? 0.508),
    label = name?.[1] === "~" ? "" : name?.[1];
  const showName = label && !hidden(settings),
    showNumber =
      number?.[1] && number[1] !== "~" && !hidden(get(part, "pin_numbers")),
    middle = [(tip[0] + end[0]) / 2, (tip[1] + end[1]) / 2],
    turn = vertical ? UP : 0,
    text = (style, str, [x, y], layer, more) =>
      items.push({
        ...style,
        str,
        x,
        y,
        angle: turn,
        layer,
        ...attrs,
        ...more,
      });
  if (showName && offset)
    text(nameStyle, label, at(end, offset), "Pin names", {
      align: dir[0] > 0 || dir[1] < 0 ? "left" : "right",
    });
  else if (showName)
    text(nameStyle, label, middle, "Pin names", {
      valign: "bottom",
      drop: -rules.pinText,
    });
  if (showNumber) {
    const below = showName && !offset;
    text(numberStyle, number[1], middle, "Pin numbers", {
      valign: below ? "top" : "bottom",
      drop: below ? rules.pinText : -rules.pinText,
    });
  }
  return { items, tip, end, start };
}

function symbolItems(n, part, anchors) {
  const at = xy(n),
    id = val(n, "lib_id"),
    p = props(n),
    use = instance(n),
    ref = val(use, "reference") || p.Reference || "?",
    unit = val(use, "unit") || val(n, "unit") || "1",
    style = val(n, "body_style") || val(n, "convert") || "1",
    dnp = val(n, "dnp") === "yes",
    turn = angle(n),
    turned = turn % 180 !== 0,
    mirror = val(n, "mirror"),
    attrs = dnp ? { ref, dim: true } : { ref };
  const power =
    (get(part, "power") ||
      id?.startsWith("power:") ||
      ref.startsWith("#PWR")) &&
    p.Value !== "PWR_FLAG";
  // Turn an offset on the sheet, then place library points, whose Y points up.
  function place(offset) {
    let [x, y] = rotate(offset, turn);
    if (mirror === "y") x = -x;
    if (mirror === "x") y = -y;
    return [x, y];
  }
  function move([u, v]) {
    const [x, y] = place([u, -v]);
    return [x + at[0], y + at[1]];
  }
  const bodies = [],
    pins = [],
    pads = [],
    letters = [],
    units = new Map();
  for (const sub of all(part, "symbol")) {
    const [, u, s] = sub[1].match(/_(\d+)_(\d+)$/) || [];
    if (u && u !== "0")
      units.set(+u, val(sub, "unit_name") || units.get(+u) || "");
    if ((u && u !== "0" && u !== unit) || (s && s !== "0" && s !== style))
      continue;
    for (const g of sub.slice(2)) {
      // Private shapes are notes for the symbol editor.
      if (g[1] === "private") continue;
      if (g[0] === "pin") {
        const { items, tip, end, start } = pinItems(g, part, move, attrs);
        const line = path([tip, start], "Pins", rules.line, {
          ...attrs,
          num: val(g, "number"),
          x: tip[0],
          y: tip[1],
        });
        pads.push(line);
        // Only such a pin names the net, and not that of a flag for the check.
        const names = !!power && g[1] === "power_in";
        anchors.push({
          at: tip,
          item: line,
          pin: true,
          name: names ? p.Value : null,
          rank: get(part, "power")?.[1] === "local" ? 4 : 5,
          same: names,
        });
        // Hidden pins still connect but are not drawn.
        if (!hidden(g)) {
          pins.push(line, ...items);
          line.tail = end;
        }
      } else if (g[0] === "text") {
        // Library files store this angle in tenths of a degree.
        const t = +get(g, "at")?.[3] || 0;
        const item = fieldText(
          [
            ...g.filter((e) => e[0] !== "at"),
            ["at", 0, 0, t >= 360 ? t / 10 : t],
          ],
          g[1],
          place,
          turned,
          { ...attrs, layer: "Symbols" },
        );
        if (item) {
          const [x, y] = move(xy(g));
          letters.push({ ...item, x: item.x + x, y: item.y + y });
        }
      } else bodies.push(...drawing(g, move, attrs));
    }
  }
  const fields = [];
  for (const property of properties(n)) {
    const isRef = property[1] === "Reference";
    let str = isRef ? ref : property[2];
    if (isRef && units.size > 1) str += unitName(+unit);
    if (val(property, "show_name") === "yes") str = property[1] + ": " + str;
    const item = fieldText(property, str, place, turned, {
      ...attrs,
      layer: "Fields",
      reference: isRef,
    });
    if (item) fields.push(item);
  }
  const shapes = [...bodies, ...pins.filter((i) => i.points)];
  if (dnp && shapes.length) {
    const inner = bounds(bodies.length ? bodies : shapes),
      w = inner.w + (bodies.at(-1)?.width || 0),
      h = inner.h + (bodies.at(-1)?.width || 0);
    const reach = (axis, size) =>
      Math.max(
        0,
        ...pads.map(
          (i) =>
            Math.abs(i[axis] - inner[axis]) + (i.tail ? TIP : 0) - size / 2,
        ),
      );
    const rx = reach("x", w),
      ry = reach("y", h),
      mx = w / 2 + Math.max(0.6 * rx, 0.3 * ry),
      my = h / 2 + Math.max(0.6 * ry, 0.3 * rx);
    for (const s of [1, -1])
      letters.push(
        path(
          [
            [inner.x - mx, inner.y - s * my],
            [inner.x + mx, inner.y + s * my],
          ],
          "Symbols",
          3 * rules.line,
          { ref, ink: "#e5484d" },
        ),
      );
  }
  // Every part of a power symbol belongs to the net it names.
  if (power && pads.length)
    for (const item of [...bodies, ...fields])
      anchors.push({ at: pads[0].points[0], item });
  const box = shapes.length
    ? bounds(shapes)
    : { x: at[0], y: at[1], w: 4, h: 4 };
  return {
    items: [...bodies, ...pins, ...letters, ...fields],
    part: ref.startsWith("#")
      ? null
      : {
          ...box,
          ref,
          value: p.Value,
          // As in the board's file, which leaves out the first sheet.
          symbolId: here.replace(/^\/[^/]*/, "") + "/" + val(n, "uuid"),
          uuid: val(n, "uuid"),
          symbol: id,
          unit: +unit,
          units: [...units].sort(([a], [b]) => a - b),
          footprint: p.Footprint,
          pads,
          properties: [
            ...propertyList(n),
            ["Library symbol", id],
            ...["in_bom", "on_board"]
              .filter((k) => val(n, k) === "no")
              .map((k) => [
                k === "in_bom" ? "Bill of materials" : "Board",
                "Excluded",
              ]),
            ...(dnp ? [["Assembly", "Do not populate"]] : []),
          ],
          side: "Schematic",
        },
  };
}

function sheetItems(n, doc, anchors) {
  const [x, y] = xy(n),
    [w, h] = xy(n, "size"),
    layer = "Sheets",
    items = [];
  const named = (pattern) => properties(n).find((p) => pattern.test(p[1]))?.[2];
  const file = named(/^sheet\s*file$/i);
  if (file)
    doc.blocks.push({
      x,
      y,
      w,
      h,
      file,
      title: named(/^sheet\s*name$/i) || stem(leaf(file)),
      uuid: val(n, "uuid"),
      page: val(instance(n), "page"),
    });
  items.push(
    rect(
      x + w / 2,
      y + h / 2,
      w,
      h,
      layer,
      +val(get(n, "stroke"), "width") || rules.line,
    ),
  );
  for (const p of properties(n)) {
    const prefix = /^sheet\s*file$/i.test(p[1])
      ? "File: "
      : val(p, "show_name") === "yes"
        ? p[1] + ": "
        : "";
    items.push(plainText(p, p[2] && prefix + p[2], { layer }));
  }
  for (const pin of all(n, "pin")) {
    const at = xy(pin),
      style = textStyle(pin),
      { size } = style,
      a = heading(pin, 180),
      // An input of the sheet points into it, like an output label.
      shape = { input: "output", output: "input" }[pin[2]] || pin[2];
    const text = outward(
      a,
      along(a, at, [(1 + rules.textOffset) * size, 0]),
      pin[1],
      style,
      {
        layer,
        net: pin[1],
      },
    );
    const outline = path(
      closed(flag(shape, size / 2).map((p) => along(a, at, p))),
      layer,
      style.pen,
      { net: pin[1] },
    );
    items.push(text, outline);
    // The pins of two sheets can have the same name and be of different nets.
    const own = doc.blocks.at(-1)?.title + "/" + pin[1];
    anchors.push({ at, item: text, name: own, rank: 1 });
    anchors.push({ at, item: outline });
  }
  return items.filter(Boolean);
}

// A net class or rule marker: a short tail with a small shape at its end.
function classFlag(n) {
  const at = xy(n),
    a = heading(n, 90),
    length = +val(n, "length") || 2.54,
    shape = val(n, "shape"),
    r = 0.508,
    layer = "Net class flags",
    place = (p) => along(a, at, p);
  const head = {
    diamond: [
      [length - r, 0],
      [length, r],
      [length + r, 0],
      [length, -r],
    ],
    rectangle: [
      [length - r, 2 * r],
      [length + r, 2 * r],
      [length + r, -2 * r],
      [length - r, -2 * r],
    ],
  }[shape];
  return [
    path([at, place([length - r, 0])], layer, rules.line),
    path(
      head ? closed(head.map(place)) : arc(place([length, 0]), r),
      layer,
      rules.line,
      {
        fill: shape === "dot",
      },
    ),
    ...properties(n).map((p) =>
      plainText(
        p,
        p[2] && (val(p, "show_name") === "yes" ? p[1] + ": " : "") + p[2],
        { layer },
      ),
    ),
  ].filter(Boolean);
}

// `sheetPath` has the ids of the sheets down to this one.
export function schematic(root, name, settings = drawingRules(), sheetPath) {
  rules = settings;
  here = sheetPath || "/" + val(root, "uuid");
  const doc = sheet(name, true),
    items = doc.items;
  doc.blocks = [];
  doc.page = pageOf(root);
  doc.fields = titleFields(root, doc.page);
  // KiCad 6 lists the page numbers of all sheets in the root schematic.
  doc.pages = new Map(
    all(get(root, "sheet_instances"), "path").map((p) => [
      p[1].split("/").at(-1),
      val(p, "page"),
    ]),
  );
  const lib = new Map(
    all(get(root, "lib_symbols"), "symbol").map((s) => [s[1], s]),
  );
  const anchors = [],
    wires = [];
  eachPiece(root, doc, (n) => {
    const k = n[0],
      at = xy(n);
    if (k === "wire" || k === "bus") {
      const p = pts(n);
      if (!p.length) return;
      const bus = k === "bus";
      const line = path(
        p,
        bus ? "Buses" : "Wires",
        +val(get(n, "stroke"), "width") || (bus ? 2 * rules.line : rules.line),
      );
      items.push(line);
      wires.push(line);
    } else if (/^(global_|hierarchical_)?label$/.test(k)) {
      const net = n[1],
        [text, outline] = labelItems(n, net);
      items.push(text);
      anchors.push({
        at,
        item: text,
        name: net,
        rank: k === "global_label" ? 6 : k === "hierarchical_label" ? 2 : 3,
        joins: true,
        same: true,
      });
      if (outline) {
        items.push(outline);
        anchors.push({ at, item: outline, joins: true });
      }
    } else if (k === "text") {
      const t = plainText(n, n[1], { layer: "Text", y: at[1] - 0.25 });
      if (t) items.push(t);
    } else if (k === "text_box") {
      items.push(...textBox(n));
    } else if (k === "table") {
      items.push(...table(n));
    } else if (k === "image") {
      const picture = pictureOf(n, "Drawings", doc.problems);
      // Up to KiCad 7 its size didn't depend on the resolution it says.
      if (picture && +val(root, "version") <= 20230121)
        for (const side of ["wide", "high"])
          picture[side] *= picture.picture.ppi / 300;
      if (picture) items.push(picture);
    } else if (k === "no_connect") {
      items.push({
        layer: "No-connect flags",
        noConnect: true,
        x: at[0],
        y: at[1],
      });
    } else if (k === "bus_entry") {
      const [dx, dy] = xy(n, "size");
      const end = [at[0] + dx, at[1] + dy];
      const width = +val(get(n, "stroke"), "width") || rules.line;
      items.push(path([at, end], "Wires", width, { busEntry: true }));
    } else if (k === "junction") {
      const size = +val(n, "diameter") || rules.junction;
      if (!size) return;
      const dot = path(arc(at, size / 2), "Wires", 0.1, {
        fill: true,
        solid: true,
      });
      items.push(dot);
      anchors.push({ at, item: dot, junction: true, joins: true });
    } else if (k === "sheet") {
      items.push(...sheetItems(n, doc, anchors));
    } else if (k === "netclass_flag" || k === "directive_label") {
      items.push(...classFlag(n));
    } else if (k === "symbol") {
      const part = lib.get(val(n, "lib_name")) || lib.get(val(n, "lib_id"));
      const symbol = symbolItems(n, part, anchors);
      items.push(...symbol.items);
      if (symbol.part) doc.parts.push(symbol.part);
    } else items.push(...drawing(n, (p) => p, { layer: "Drawings" }));
  });
  for (const { at, item } of anchors) item.joint = at;
  connectSchematic(doc, wires, anchors);
  return finish(doc);
}
