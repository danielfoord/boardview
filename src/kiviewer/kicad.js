import { schematic } from "./schematic.js";
import { arc, sheet, finish, pad, path, bounds, rad, rotate } from "./model.js";
import {
  all,
  angle,
  fontOf,
  get,
  graphic,
  hidden,
  justifyOf,
  layer,
  propertyList,
  props,
  pts,
  threePoint,
  val,
  xy,
} from "./sexpr.js";
import { titleFields } from "./worksheet.js";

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
function pcb(root, name) {
  let doc = sheet(name),
    items = doc.items;
  doc.fields = { ...titleFields(root, {}), FILENAME: name };
  // Layers can have a name of the user's.
  doc.names = Object.fromEntries(
    (get(root, "layers") || [])
      .filter((l) => typeof l[3] === "string" && l[3] !== "hide")
      .map((l) => [l[1], l[3]]),
  );
  doc.copper = (get(root, "layers") || [])
    .filter((l) => l[1]?.endsWith(".Cu"))
    .map((l) => l[1]);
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
  for (let n of root.slice(1)) {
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
        }),
      );
    if (k === "via") {
      let d = +val(n, "size");
      items.push(
        pad(...xy(n), d, d, "", net(n), {
          layer: "Vias",
          round: true,
          hole: +val(n, "drill") || d * 0.48,
        }),
      );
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
    if (k !== "footprint" && k !== "module") continue;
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
        // An opening for paste or mask alone has no copper.
        if (!copper.length && layers.length && !land.npth)
          land.layer = layers[0];
        pads.push(land);
        items.push(land);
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
        }
      }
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
      footprint: n[1],
      pads,
      properties: propertyList(n),
      side: l,
    });
  }
  return finish(doc);
}
// `root` is a parsed file.
export function readDesign(root, name, rules, sheetPath) {
  if (root[0] === "kicad_pcb") return pcb(root, name);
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
