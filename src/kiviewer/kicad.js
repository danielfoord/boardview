import { cellText, cornersFrom, inBox, tableLines } from "../boxes.ts";
import { dimension } from "../dimension.ts";
import { schematic } from "./schematic.js";
import {
  arc,
  closed,
  eachPiece,
  sheet,
  finish,
  pad,
  path,
  bounds,
  rad,
  rotate,
} from "./model.js";
import {
  all,
  angle,
  circleCenter,
  dashOf,
  fontOf,
  get,
  graphic,
  hidden,
  justifyOf,
  layer,
  pictureOf,
  propertyList,
  props,
  pts,
  threePoint,
  val,
  xy,
} from "./sexpr.js";
import { pageOf, titleFields } from "./worksheet.js";

// Board text: the angle is already absolute, and KiCad keeps it readable.
function label(n, move, str, attrs) {
  if (!str || hidden(n)) return;
  const font = fontOf(n, 1),
    least = Math.min(font.size, font.wide),
    pen = font.thickness || least / (font.bold ? 5 : 8);
  const [x, y] = move(xy(n));
  return {
    ...font,
    ...justifyOf(n),
    str,
    x,
    y,
    pen: Math.min(pen, least / 4),
    layer: layer(n) || "Labels",
    angle: angle(n),
    knockout: !!get(n, "layer")?.includes("knockout"),
    ...attrs,
  };
}
// Footprint text turns over rather than read upside down, unless unlocked.
const upright = (a) => a - 180 * Math.floor((a + 90) / 180);
const COPPER = /\.Cu$/;
const yes = (n, k) => {
  const v = get(n, k);
  return !!v && v[1] !== "no";
};
// A box with text on a board, or a cell of a table. "turn" is its footprint's.
function textBox(n, move, turn, str, attrs, frame) {
  const [x, y] = xy(n, "start"),
    [u, v] = xy(n, "end"),
    own = pts(n),
    points = (
      own.length
        ? own
        : [
            [x, y],
            [u, y],
            [u, v],
            [x, v],
          ]
    ).map(move);
  const stroke = get(n, "stroke"),
    width = +val(stroke, "width") || 0,
    spot = layer(n) || "Labels",
    knockout = !!get(n, "layer")?.includes("knockout") || yes(n, "knockout");
  const text = label(n, (p) => p, str || " ", attrs),
    items = [];
  if (knockout)
    items.push(
      path(closed(points), spot, 0, { ...attrs, fill: true, solid: true }),
    );
  if (frame && width >= 0 && yes(n, "border")) {
    const dash = dashOf(stroke, width);
    items.push(
      path(closed(points), spot, width, { ...attrs, ...(dash && { dash }) }),
    );
  }
  if (!text) return { items, points };
  const margin = width / 2 + 0.75 * text.size,
    [left, top, right, bottom] = get(n, "margins")?.slice(1).map(Number) || [
      margin,
      margin,
      margin,
      margin,
    ];
  text.angle = turn - (+val(n, "angle") || 0);
  // The text keeps its distance from the outside of an upright frame.
  const more = own.length || turn % 90 ? 0 : -Math.max(width, 0) / 2,
    room = {
      left: left + more,
      top: top + more,
      right: right + more,
      bottom: bottom + more,
    };
  const placed = inBox(text, points, room, text.pen);
  if (str)
    items.push({
      ...placed,
      knockout: false,
      ...(knockout && { ink: "knockout" }),
    });
  return { items, points };
}
function table(n, move, turn, attrs) {
  const cells = all(get(n, "cells"), "table_cell"),
    columns = +val(n, "column_count") || 1,
    border = get(n, "border"),
    separators = get(n, "separators"),
    texts = cells.map((c) => ({ text: c[1] }));
  const boxes = cells.map((c, i) => {
    const span = get(c, "span")?.slice(1).map(Number) || [1, 1];
    return {
      span,
      ...textBox(c, move, turn, cellText(texts, columns, i), attrs),
    };
  });
  const angles = -(+val(cells[0], "angle") || 0) + turn;
  const stroke = (of) => {
    const width = +(val(get(of, "stroke"), "width") ?? -1);
    return { width, dash: dashOf(get(of, "stroke"), width) };
  };
  const lines = tableLines(
    boxes.map((b) => ({ ...b, corners: cornersFrom(b.points, angles) })),
    {
      columns,
      outside: yes(border, "external"),
      header: yes(border, "header"),
      betweenRows: yes(separators, "rows"),
      betweenColumns: yes(separators, "cols"),
      border: stroke(border),
      separators: stroke(separators),
    },
  );
  return [
    ...boxes.flatMap((b) => (b.span[0] && b.span[1] ? b.items : [])),
    ...lines.map(({ points, stroke: { width, dash } }) =>
      path(points, layer(n) || "Labels", width, {
        ...attrs,
        ...(dash && { dash }),
      }),
    ),
  ];
}
// What a dimension measures and how it looks.
// Its places are those on the board, also in a footprint.
function dimensionItems(n, attrs) {
  const text = label(get(n, "gr_text"), (p) => p, " ", attrs) || {
      str: "",
      x: 0,
      y: 0,
      size: 1,
      pen: 0.15,
      layer: layer(n),
    },
    format = get(n, "format"),
    style = get(n, "style"),
    said = get(n, "gr_text")?.[1] || "",
    old = get(n, "feature1"),
    number = (of, k, other) => +(val(of, k) ?? other),
    // Without a unit it takes the one of the program, which the text tells.
    fromText = / in\b|"/.test(said) ? "in" : / mils\b/.test(said) ? "mils" : "mm",
    [from, to] = old
      ? [pts(old)[0], pts(get(n, "feature2"))[0]]
      : pts(n);
  if (!from || !to) return [];
  const kind = old ? "aligned" : val(n, "type");
  let height = number(n, "height", 0);
  if (old) {
    // Files of KiCad 5 have the line with the arrows itself.
    const [b, a] = pts(get(n, "crossbar"));
    if (!a) return [];
    const [hx, hy] = [a[0] - from[0], a[1] - from[1]];
    const side = hx * (b[1] - a[1]) - hy * (b[0] - a[0]);
    height = Math.hypot(hx, hy) * (side > 0 ? -1 : 1);
  }
  const drawn = dimension(
    {
      kind,
      start: from,
      end: to,
      height,
      upright: val(n, "orientation") === "1",
      leader: number(n, "leader_length", 0),
      prefix: val(format, "prefix") ?? "",
      suffix: val(format, "suffix") ?? "",
      units: { 0: "in", 1: "mils", 2: "mm" }[val(format, "units")] || fromText,
      unitsFormat: old ? 0 : number(format, "units_format", 1),
      precision: number(format, "precision", 4),
      // What the file says, where KiCad would now write inches.
      override: old ? said : val(format, "override_value"),
      noZeroes: yes(format, "suppress_zeroes"),
      thickness: number(style, "thickness", +val(n, "width") || 0.2),
      arrow: number(style, "arrow_length", 1.27),
      inward: val(style, "arrow_direction") === "inward",
      position: number(style, "text_position_mode", 0),
      extension: number(style, "extension_height", 0.58642),
      offset: number(style, "extension_offset", 0),
      aligned: !!old || yes(style, "keep_text_aligned"),
      frame: number(style, "text_frame", 0),
    },
    text,
  );
  const width = number(style, "thickness", +val(n, "width") || 0.2);
  return [
    ...drawn.lines.map((points) => path(points, layer(n), width, attrs)),
    ...(drawn.text ? [{ ...drawn.text, layer: layer(n) }] : []),
  ];
}
// The copper of a pad or via on each layer, if the file has it by layer: with
// a shape for all inner layers, or for each layer. The front has the usual one.
function stack(n, copper, spec) {
  const more = get(n, "padstack");
  if (!more) return null;
  const by = new Map(all(more, "layer").map((l) => [l[1], l]));
  return copper.map((side) => {
    const own =
      side === copper[0]
        ? null
        : by.get(side) || (side === "B.Cu" ? null : by.get("Inner"));
    return { side, ...spec(own) };
  });
}
// The copper outlines of a pad that is not a plain rectangle, circle or oval,
// in its own directions and around its own position.
function padShapes(n, w, h, [ox, oy]) {
  const kind = n[3],
    corners = get(n, "chamfer")?.slice(1) || [],
    [dx, dy] = xy(n, "rect_delta").map((v) => v / 2),
    a = w / 2,
    b = h / 2;
  const moved = (shapes) =>
    shapes.map((s) => s.map(([x, y]) => [x + ox, y + oy]));
  if (kind === "trapezoid")
    return moved([
      [
        [-a - dy, b + dx],
        [a + dy, b - dx],
        [a - dy, -b + dx],
        [-a + dy, -b - dx],
      ],
    ]);
  if (corners.length) {
    const least = Math.min(w, h),
      cut = least * (+val(n, "chamfer_ratio") || 0),
      r = least * (+val(n, "roundrect_rratio") || 0);
    // Clockwise from the top left. Each corner is left out, cut or rounded.
    const outline = [
      ["top_left", -1, -1, 180],
      ["top_right", 1, -1, 270],
      ["bottom_right", 1, 1, 0],
      ["bottom_left", -1, 1, 90],
    ].flatMap(([name, sx, sy, from]) => {
      const flat = corners.includes(name),
        k = flat ? cut : r,
        cx = sx * (a - k),
        cy = sy * (b - k);
      if (!k) return [[sx * a, sy * b]];
      return (flat ? [0, 90] : [0, 15, 30, 45, 60, 75, 90]).map((t) => [
        cx + k * Math.cos((from + t) * rad),
        cy + k * Math.sin((from + t) * rad),
      ]);
    });
    return moved([outline]);
  }
  if (kind !== "custom") return;
  // The anchor, and the drawn shapes with the width of their lines.
  const anchor =
    val(get(n, "options"), "anchor") === "circle"
      ? arc([0, 0], a)
      : [
          [-a, -b],
          [a, -b],
          [a, b],
          [-a, b],
        ];
  const shapes = [anchor];
  for (const g of (get(n, "primitives") || []).slice(1)) {
    const s = graphic(g, (p) => p, {});
    if (!s) continue;
    const width = +val(g, "width") || 0,
      points = g[0] === "gr_poly" ? [...s.points, s.points[0]] : s.points;
    if (s.fill || g[0] === "gr_poly") shapes.push(points);
    if (width)
      for (let i = 1; i < points.length; i++)
        shapes.push(thick(points[i - 1], points[i], width / 2));
  }
  return moved(shapes);
}
// A line with round ends, as an outline.
function thick(a, b, r) {
  const turn = Math.atan2(b[1] - a[1], b[0] - a[0]);
  return [
    ...arc(b, r, turn - Math.PI / 2, Math.PI),
    ...arc(a, r, turn + Math.PI / 2, Math.PI),
  ];
}
// Every number in a drill, which can say "oval" and have an offset too.
const drillSizes = (drill) =>
  drill.slice(1).flatMap((v) => (Number.isFinite(+v) ? [+v] : []));
function pcb(root, name, made) {
  let doc = sheet(name),
    items = doc.items;
  // What boards and footprints have alike, beside lines and text.
  const others = (n, move, turn, attrs, filled = (s) => s) => {
    const k = n[0].replace(/^(gr|fp)_/, "");
    if (k === "text_box")
      items.push(...textBox(n, move, turn, filled(n[1]), attrs, true).items);
    else if (k === "table") items.push(...table(n, move, turn, attrs));
    else if (k === "dimension")
      items.push(...dimensionItems(n, attrs));
    else if (k === "image") {
      const picture = pictureOf(n, layer(n), doc.problems);
      if (picture) items.push(picture);
    }
  };
  doc.paper = pageOf(root);
  doc.fields = { ...titleFields(root, doc.paper), FILENAME: name };
  // Layers can have a name of the user's.
  doc.names = Object.fromEntries(
    (get(root, "layers") || [])
      .filter((l) => typeof l[3] === "string" && l[3] !== "hide")
      .map((l) => [l[1], l[3]]),
  );
  doc.copper = (get(root, "layers") || [])
    .filter((l) => l[1]?.endsWith(".Cu"))
    .map((l) => l[1]);
  if (get(get(root, "setup"), "grid_origin"))
    doc.grid = xy(get(root, "setup"), "grid_origin");
  const nets = new Map(all(root, "net").map((n) => [n[1], n[2] ?? n[1]]));
  const net = (n) => {
    let v = val(n, "net");
    return (
      val(n, "net_name") ||
      get(n, "net")?.[2] ||
      nets.get(v) ||
      (v !== "0" ? v : "")
    );
  };
  eachPiece(root, doc, (n) => {
    let l = layer(n),
      k = n[0],
      w = +val(n, "width"),
      a = xy(n, "start"),
      b = xy(n, "end");
    if (k === "segment" || k === "arc")
      items.push(
        path(k === "arc" ? threePoint(a, xy(n, "mid"), b) : [a, b], l, w, {
          net: net(n),
          track: true,
          ...(k === "arc" && {
            smooth: true,
            centre: circleCenter(a, xy(n, "mid"), b) ?? undefined,
          }),
        }),
      );
    if (k === "via") {
      let d = +val(n, "size");
      const [from, to] = (get(n, "layers")?.slice(1) || [])
          .map((l) => doc.copper.indexOf(l))
          .sort((a, b) => a - b),
        through = doc.copper.slice(
          Math.max(from ?? 0, 0),
          (to ?? doc.copper.length) + 1,
        );
      const lands =
        stack(n, through, (own) => {
          const size = +val(own, "size") || d;
          return { w: size, h: size };
        }) || [];
      items.push(
        pad(...xy(n), d, d, "", net(n), {
          layer: "Vias",
          round: true,
          hole: +val(n, "drill") || d * 0.48,
          ...lands[0],
        }),
      );
      const via = items.at(-1);
      items.push(...lands.slice(1).map((land) => ({ ...via, ...land })));
    }
    if (k === "zone") {
      let fill = all(n, "filled_polygon");
      for (let poly of fill.length ? fill : all(n, "polygon")) {
        let points = pts(poly);
        if (points.length)
          items.push(
            path(points, layer(poly) || l || val(n, "layers") || "F.Cu", 0.06, {
              zone: true,
              net: net(n),
              fill: !!fill.length,
            }),
          );
      }
    }
    if (k === "gr_text") {
      let t = label(n, (p) => p, n[1]);
      if (t) items.push(t);
    } else if (k.startsWith("gr_")) {
      let shape = graphic(n, (p) => p, {});
      if (shape) items.push(shape);
    }
    others(n, (p) => p, 0, {});
    if (k !== "footprint" && k !== "module") return;
    const [x, y] = xy(n),
      ang = angle(n),
      p = props(n),
      move = (q) => {
        let [u, v] = rotate(q, ang);
        return [x + u, y + v];
      };
    const old = (key) => all(n, "fp_text").find((t) => t[1] === key)?.[2];
    const ref = p.Reference || old("reference") || "?",
      value = p.Value || old("value") || "",
      pads = [];
    let shapes = [];
    for (let sub of n.slice(2)) {
      const key = sub[0];
      if (key === "pad") {
        const [w, h] = xy(sub, "size"),
          layers = get(sub, "layers")?.slice(1) || [],
          copper = layers.filter((l) => COPPER.test(l)),
          drill = get(sub, "drill") || [],
          size = drillSizes(drill),
          // The copper can sit beside the hole.
          shift = xy(drill, "offset"),
          shapes = padShapes(sub, w, h, shift);
        const land = pad(...move(xy(sub)), w, h, sub[1], net(sub), {
          angle: angle(sub),
          round: ["circle", "oval"].includes(sub[3]),
          radius: Math.min(w, h) * (+val(sub, "roundrect_rratio") || 0),
          // A slot has a second size, along the pad's own vertical axis.
          hole: size[0] || 0,
          ...(size[1] && size[1] !== size[0] && { slot: size[1] }),
          ...((shift[0] || shift[1]) && { shift }),
          ...(shapes && { shapes }),
          ...(copper.length === 1 &&
            !/[*&]/.test(copper[0]) && { side: copper[0] }),
          ref,
          npth: sub[2] === "np_thru_hole",
        });
        // Another shape on each layer: one piece of copper for each.
        const on = layers.includes("*.Cu")
          ? doc.copper
          : doc.copper.filter((l) => layers.includes(l));
        const lands = land.npth
          ? null
          : stack(sub, on, (own) => {
              if (!own) return {};
              const [w, h] = xy(own, "size"),
                kind = val(own, "shape"),
                shift = xy(own, "offset");
              return {
                w,
                h,
                shift,
                round: ["circle", "oval"].includes(kind),
                radius: Math.min(w, h) * (+val(own, "roundrect_rratio") || 0),
                shapes: padShapes(["pad", "", "", kind, ...own], w, h, shift),
              };
            });
        if (lands) Object.assign(land, lands[0]);
        // An opening for paste or mask alone has no copper.
        if (!copper.length && layers.length && !land.npth)
          land.layer = layers[0];
        pads.push(land);
        items.push(
          land,
          ...(lands || []).slice(1).map((other) => ({ ...land, ...other })),
        );
      } else if (key === "fp_text" || key === "property") {
        if (!layer(sub)) continue;
        let t = label(
          sub,
          move,
          sub[2]
            .replaceAll("$" + "{REFERENCE}", ref)
            .replaceAll("$" + "{VALUE}", value),
          {
            ref,
            reference: /reference/i.test(sub[1]),
          },
        );
        if (!t) continue;
        if (val(sub, "unlocked") !== "yes") t.angle = upright(t.angle);
        items.push(t);
      } else if (key.startsWith("fp_")) {
        let s = graphic(sub, move, { ref });
        if (s) {
          items.push(s);
          shapes.push(s);
        } else if (key === "fp_text_box")
          others(sub, move, ang, { ref }, (s) =>
            s
              .replaceAll("$" + "{REFERENCE}", ref)
              .replaceAll("$" + "{VALUE}", value),
          );
      } else others(sub, move, ang, { ref });
    }
    const fab = shapes.filter((s) => s.layer.endsWith(".Fab"));
    let box = bounds(fab.length ? fab : pads.length ? pads : shapes);
    if (!Number.isFinite(box.x)) box = { x, y, w: 2, h: 2 };
    doc.parts.push({
      ...box,
      w: Math.max(1, box.w),
      h: Math.max(1, box.h),
      ref,
      value,
      symbolId: val(n, "path"),
      uuid: val(n, "uuid"),
      footprint: n[1],
      pads,
      properties: propertyList(n),
      side: l,
    });
  }, made);
  // A board with nothing on it yet is as large as its page.
  if (!doc.items.length) doc.page = doc.paper;
  return finish(doc);
}
// `root` is a parsed file. `made` is what came of the lists of a board before.
export function readDesign(root, name, rules, sheetPath, made) {
  if (root[0] === "kicad_pcb") return pcb(root, name, made);
  if (root[0] === "kicad_sch") return schematic(root, name, rules, sheetPath);
  throw Error("Expected a modern KiCad board or schematic.");
}
// Reconcile local labels and the qualified names assigned by PCB Editor.
// Use numbered component pins as evidence and keep ambiguous names separate.
// `symbols` has the ids of all symbols of a reference: one for each unit.
export function linkNets(schematic, board, symbols) {
  const byRef = new Map(board.parts.map((p) => [p.ref, p]));
  const links = new Map();
  for (const p of schematic.parts) {
    const footprint = byRef.get(p.ref);
    if (!footprint) continue;
    // A reused designator may refer to a different part on an older board.
    if (footprint.symbolId && !symbols.get(p.ref)?.has(footprint.symbolId))
      continue;
    const pins = new Map(footprint.pads.map((i) => [i.num, i.net]));
    for (const pad of p.pads) {
      const net = pins.get(pad.num);
      if (!net) continue;
      if (!pad.net) {
        pad.net = net;
        continue;
      }
      if (!links.has(pad.net)) links.set(pad.net, new Set());
      links.get(pad.net).add(net);
    }
  }
  for (const net of schematic.nets)
    if (!links.has(net) && !board.nets.includes(net)) {
      const matches = board.nets.filter((n) => n.endsWith("/" + net));
      if (matches.length === 1) links.set(net, new Set(matches));
    }
  // Hidden pins are not among the items that are drawn.
  const pins = schematic.parts.flatMap((p) => p.pads);
  for (const i of new Set([...schematic.items, ...pins])) {
    const candidates = links.get(i.net);
    if (candidates?.size === 1) i.net = candidates.values().next().value;
  }
  finish(schematic);
}
