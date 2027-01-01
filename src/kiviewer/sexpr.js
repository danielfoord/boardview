import { readPicture } from "../picture.ts";
import { arc, dist, path } from "./model.js";

// Read KiCad S-expressions and the values shared by boards and schematics.
export function parse(source) {
  const stack = [],
    roots = [];
  let parent = roots;
  for (const [s] of source.matchAll(/"(?:[^"\\]|\\.)*"|[()]|[^\s()"]+/g)) {
    if (s === "(") {
      const node = [];
      parent.push(node);
      stack.push(parent);
      parent = node;
    } else if (s === ")") {
      parent = stack.pop();
      if (!parent) throw Error("Unmatched closing parenthesis");
    } else
      parent.push(
        s[0] === '"'
          ? s
              .slice(1, -1)
              .replace(/\\([\\nt"])/g, (_, c) =>
                c === "n" ? "\n" : c === "t" ? "\t" : c,
              )
          : s,
      );
  }
  if (stack.length || roots.length !== 1)
    throw Error("Incomplete or invalid KiCad file");
  return roots[0];
}
export const all = (n, k) =>
  n?.filter((a) => Array.isArray(a) && a[0] === k) || [];
export const get = (n, k) => n?.find((a) => Array.isArray(a) && a[0] === k);
export const val = (n, k) => get(n, k)?.[1];
export const xy = (n, k = "at") => {
  let v = get(n, k);
  return [+v?.[1] || 0, +v?.[2] || 0];
};
// Newer files can mark a field: (property private "Name" "Value" ...).
export const properties = (n) =>
  all(n, "property").map((p) =>
    p[1] === "private" && typeof p[3] === "string"
      ? ["property", ...p.slice(2), ["hide", "yes"]]
      : p,
  );
export const props = (n) =>
  Object.fromEntries(properties(n).map((p) => [p[1], p[2]]));
export const pts = (n) => all(get(n, "pts"), "xy").map((p) => [+p[1], +p[2]]);
export const layer = (n) => val(n, "layer") || "";
export const angle = (n) => -(+get(n, "at")?.[3] || 0);
export function circleCenter(a, b, c) {
  const [x, y] = a,
    u = b[0] - x,
    v = b[1] - y,
    s = c[0] - x,
    t = c[1] - y,
    d = 2 * (u * t - v * s);
  if (Math.abs(d) < 1e-9) return null;
  return [
    x + ((u * u + v * v) * t - (s * s + t * t) * v) / d,
    y + ((s * s + t * t) * u - (u * u + v * v) * s) / d,
  ];
}
export function threePoint(a, b, c) {
  const o = circleCenter(a, b, c);
  if (!o) return [a, b, c];
  const d = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
  const theta = ([X, Y]) => Math.atan2(Y - o[1], X - o[0]);
  let delta = theta(c) - theta(a);
  if (d * delta < 0) delta += Math.sign(d) * 2 * Math.PI;
  return arc(o, dist(a, o), theta(a), delta);
}
// Lengths in line widths, allowing for the round caps KiCad draws.
const dashes = {
  dash: [11, 4],
  dot: [0.2, 4],
  dash_dot: [11, 4, 0.2, 4],
  dash_dot_dot: [11, 4, 0.2, 4, 0.2, 4],
};
export const dashOf = (stroke, width) =>
  dashes[val(stroke, "type")]?.map((k) => k * width);
export function graphic(n, move, attrs) {
  let a = xy(n, "start"),
    b = xy(n, "end"),
    o = xy(n, "center"),
    centre,
    smooth = true,
    p;
  switch (n[0].replace(/^(fp|gr)_/, "")) {
    case "line":
      p = [a, b];
      smooth = false;
      break;
    case "arc":
      p = threePoint(a, xy(n, "mid"), b);
      centre = circleCenter(a, xy(n, "mid"), b);
      break;
    case "circle":
      p = arc(o, +val(n, "radius") || dist(o, b));
      centre = o;
      break;
    case "rect":
    case "rectangle":
      p = [a, [b[0], a[1]], b, [a[0], b[1]], a];
      smooth = false;
      break;
    case "poly":
    case "polyline":
      p = pts(n);
      smooth = false;
      break;
    case "curve":
    case "bezier": {
      const [q, r, s, t] = pts(n);
      if (!t) return;
      p = Array.from({ length: 33 }, (_, i) => {
        const v = i / 32,
          u = 1 - v;
        return [0, 1].map(
          (k) =>
            u * u * u * q[k] +
            3 * u * u * v * r[k] +
            3 * u * v * v * s[k] +
            v * v * v * t[k],
        );
      });
      break;
    }
    default:
      return;
  }
  const fill = get(n, "fill"),
    stroke = get(n, "stroke"),
    width = +val(stroke, "width") || +val(n, "width") || 0.1524;
  const dash = dashOf(stroke, width);
  if (p.length)
    return path(p.map(move), layer(n) || "Symbols", width, {
      fill:
        ["yes", "solid"].includes(fill?.[1]) || val(fill, "type") === "outline",
      ...(smooth && { smooth }),
      ...(centre && { centre: move(centre) }),
      ...(dash && { dash }),
      ...attrs,
    });
}

// A picture, in the middle of its place. "problems" gets why one isn't shown.
export function pictureOf(n, layer, problems, move = (p) => p) {
  try {
    const old = get(n, "pngdata"),
      data = old
        ? all(old, "data").flatMap((d) => d.slice(1))
        : (get(n, "data") || []).slice(1),
      picture = readPicture(data, !!old),
      scale = +val(n, "scale") || 1,
      [x, y] = move(xy(n)),
      size = (pixels) => (pixels * 25.4 * scale) / picture.ppi;
    return {
      layer,
      x,
      y,
      picture,
      wide: size(picture.width),
      high: size(picture.height),
    };
  } catch (e) {
    problems.push(e.message);
  }
}

const set = (n, k) => n?.includes(k) || val(n, k) === "yes";
export const hidden = (n) => set(n, "hide") || set(get(n, "effects"), "hide");
export function fontOf(n, standard) {
  const font = get(get(n, "effects"), "font"),
    size = get(font, "size");
  return {
    size: +size?.[1] || standard,
    wide: +size?.[2] || +size?.[1] || standard,
    thickness: +val(font, "thickness") || 0,
    bold: !!set(font, "bold"),
    italic: !!set(font, "italic"),
    ...(val(font, "face") && { face: val(font, "face") }),
  };
}
export function justifyOf(n) {
  const justify = get(get(n, "effects"), "justify") || [];
  const find = (...sides) => sides.find((s) => justify.includes(s)) || "center";
  return {
    align: find("left", "right"),
    valign: find("top", "bottom"),
    mirror: justify.includes("mirror"),
  };
}
// Fields as written in the design, without empty ones.
export const propertyList = (n) =>
  properties(n)
    .filter((p) => p[1] && p[2] && p[2] !== "~" && !/^ki_/.test(p[1]))
    .map((p) => [p[1], p[2]]);
