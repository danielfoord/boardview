import { closed, path, rotate } from "./model.js";
import { all, get, parse, pictureOf, pts, val } from "./sexpr.js";

// The page border, grid references and title block around a schematic, as set
// out by a .kicad_wks drawing sheet. Positions are distances from a corner of
// the margins, counted inwards, and the lower right corner is the default.
const LAYER = "Drawing sheet";
const MIL = 0.0254;
const PEN = 6 * MIL;

const inches = ([w, h]) => [w * 25.4, h * 25.4];
const papers = {
  A5: [210, 148],
  A4: [297, 210],
  A3: [420, 297],
  A2: [594, 420],
  A1: [841, 594],
  A0: [1189, 841],
  A: inches([11, 8.5]),
  B: inches([17, 11]),
  C: inches([22, 17]),
  D: inches([34, 22]),
  E: inches([44, 34]),
  USLetter: inches([11, 8.5]),
  USLegal: inches([14, 8.5]),
  USLedger: inches([17, 11]),
  GERBER: inches([32, 32]),
};

// Page size in mm. KiCad rounds the page to whole mils.
export function pageOf(root) {
  const paper = get(root, "paper") || get(root, "page") || ["paper", "A4"];
  const own = paper[1] === "User" && +paper[2] && +paper[3];
  let size = own ? [+paper[2], +paper[3]] : papers[paper[1]] || papers.A4;
  if (paper.includes("portrait")) size = size.slice().reverse();
  const [w, h] = size.map((v) => Math.round(v / MIL) * MIL);
  return { name: paper[1], w, h };
}

const standard = `(kicad_wks
(rect (start 110 34) (end 2 2))
(rect (start 0 0 ltcorner) (end 0 0) (repeat 2) (incrx 2) (incry 2))
(line (start 50 2 ltcorner) (end 50 0 ltcorner) (repeat 30) (incrx 50))
(line (start 50 2 lbcorner) (end 50 0 lbcorner) (repeat 30) (incrx 50))
(line (start 0 50 ltcorner) (end 2 50 ltcorner) (repeat 30) (incry 50))
(line (start 0 50 rtcorner) (end 2 50 rtcorner) (repeat 30) (incry 50))
(tbtext "1" (pos 25 1 ltcorner) (font (size 1.3 1.3)) (repeat 100) (incrx 50))
(tbtext "1" (pos 25 1 lbcorner) (font (size 1.3 1.3)) (repeat 100) (incrx 50))
(tbtext "A" (pos 1 25 ltcorner) (font (size 1.3 1.3)) (justify center) (repeat 100) (incry 50))
(tbtext "A" (pos 1 25 rtcorner) (font (size 1.3 1.3)) (justify center) (repeat 100) (incry 50))
(line (start 110 5.5) (end 2 5.5))
(line (start 110 8.5) (end 2 8.5))
(line (start 110 12.5) (end 2 12.5))
(line (start 110 18.5) (end 2 18.5))
(line (start 90 8.5) (end 90 5.5))
(line (start 26 8.5) (end 26 2))
(tbtext "Date: \${ISSUE_DATE}" (pos 87 6.9))
(tbtext "\${KICAD_VERSION}" (pos 109 4.1))
(tbtext "Rev: \${REVISION}" (pos 24 6.9) (font bold))
(tbtext "Size: \${PAPER}" (pos 109 6.9))
(tbtext "Id: \${#}/\${##}" (pos 24 4.1))
(tbtext "Title: \${TITLE}" (pos 109 10.7) (font (size 2 2) bold italic))
(tbtext "File: \${FILENAME}" (pos 109 14.3))
(tbtext "Sheet: \${SHEETPATH}" (pos 109 17))
(tbtext "\${COMPANY}" (pos 109 20) (font bold))
(tbtext "\${COMMENT1}" (pos 109 23))
(tbtext "\${COMMENT2}" (pos 109 26))
(tbtext "\${COMMENT3}" (pos 109 29))
(tbtext "\${COMMENT4}" (pos 109 32)))`;

export function drawingSheet(source = standard) {
  const root = parse(source.trim());
  if (!/^(kicad_wks|page_layout|drawing_sheet)$/.test(root[0]))
    throw Error("not a drawing sheet");
  return root;
}

// Drawing sheets from KiCad 5 use letters for the title block fields.
const oldFields = {
  D: "ISSUE_DATE",
  K: "KICAD_VERSION",
  R: "REVISION",
  Z: "PAPER",
  S: "#",
  N: "##",
  T: "TITLE",
  F: "FILENAME",
  P: "SHEETPATH",
  Y: "COMPANY",
  L: "LAYER",
};
function modern(str) {
  return str.replace(/%(?:C(\d)|([%A-Z]))/g, (match, comment, key) => {
    if (comment) return "${COMMENT" + (+comment + 1) + "}";
    if (key === "%") return "%";
    return oldFields[key] ? "${" + oldFields[key] + "}" : match;
  });
}

// Grid references count up from their first value.
function step(str, n) {
  if (!n) return str;
  if (/^\d+$/.test(str)) return String(+str + n);
  return (
    str.slice(0, -1) + String.fromCharCode(str.charCodeAt(str.length - 1) + n)
  );
}

export function titleFields(root, page) {
  const block = get(root, "title_block");
  const fields = {
    PAPER: page.name,
    ISSUE_DATE: val(block, "date") || "",
    REVISION: val(block, "rev") || "",
    TITLE: val(block, "title") || "",
    COMPANY: val(block, "company") || "",
    KICAD_VERSION: (
      "KiCad E.D.A. " + (val(root, "generator_version") || "")
    ).trim(),
  };
  for (let i = 1; i < 10; i++) fields["COMMENT" + i] = "";
  for (const c of all(block, "comment")) fields["COMMENT" + c[1]] = c[2] || "";
  return fields;
}

// Draw a drawing sheet around a page. "expand" fills in the ${FIELDS}.
export function frame(sheet, page, expand, first = true, problems = []) {
  const setup = get(sheet, "setup"),
    number = (n, key, fallback) => +(val(n, key) ?? fallback),
    margin = (side) => number(setup, side + "_margin", 10),
    left = margin("left"),
    top = margin("top"),
    right = page.w - margin("right"),
    bottom = page.h - margin("bottom"),
    pen = Math.max(PEN, number(setup, "linewidth", 0.15)),
    textPen = Math.max(PEN, number(setup, "textlinewidth", 0.15)),
    textSize = get(setup, "textsize");

  function place(at, dx = 0, dy = 0) {
    const x = (+at?.[1] || 0) + dx,
      y = (+at?.[2] || 0) + dy,
      corner = at?.[3] || "rbcorner";
    return [
      corner[0] === "l" ? left + x : right - x,
      corner[1] === "t" ? top + y : bottom - y,
    ];
  }
  const inside = ([x, y]) =>
    x >= left - 0.01 &&
    x <= right + 0.01 &&
    y >= top - 0.01 &&
    y <= bottom + 0.01;

  const items = [];
  for (const n of sheet.slice(1)) {
    if (!Array.isArray(n)) continue;
    const only = val(n, "option");
    if (only === (first ? "notonpage1" : "page1only")) continue;
    const count = number(n, "repeat", 1),
      width = +val(n, "linewidth") || pen;
    for (let i = 0; i < count; i++) {
      const dx = i * number(n, "incrx", 0),
        dy = i * number(n, "incry", 0);
      if (n[0] === "line" || n[0] === "rect") {
        const a = place(get(n, "start"), dx, dy),
          b = place(get(n, "end"), dx, dy);
        if (i && !(inside(a) && inside(b))) break;
        const points =
          n[0] === "line" ? [a, b] : closed([a, [b[0], a[1]], b, [a[0], b[1]]]);
        items.push(path(points, LAYER, width));
      } else if (n[0] === "polygon") {
        const [x, y] = place(get(n, "pos"), dx, dy);
        if (i && !inside([x, y])) break;
        const turn = -number(n, "rotate", 0);
        for (const part of all(n, "pts")) {
          const points = pts([part]).map((p) => {
            const [u, v] = rotate(p, turn);
            return [x + u, y + v];
          });
          if (points.length)
            items.push(path(closed(points), LAYER, width, { fill: true }));
        }
      } else if (n[0] === "bitmap") {
        const [x, y] = place(get(n, "pos"), dx, dy);
        if (i && !inside([x, y])) break;
        const picture = pictureOf(n, LAYER, problems, () => [x, y]);
        if (picture) items.push(picture);
      } else if (n[0] === "tbtext") {
        const [x, y] = place(get(n, "pos"), dx, dy);
        if (i && !inside([x, y])) break;
        const str = expand(modern(step(n[1], i * number(n, "incrlabel", 1))));
        if (!str.trim()) continue;
        const font = get(n, "font") || [],
          justify = get(n, "justify") || [],
          [, w, h] = get(font, "size") || [],
          bold = font.includes("bold"),
          size = +h || +textSize?.[2] || 1.5,
          either = (a, b, other) =>
            justify.includes(a) ? a : justify.includes(b) ? b : other;
        items.push({
          x,
          y,
          str,
          layer: LAYER,
          size,
          wide: +w || +textSize?.[1] || 1.5,
          pen: +val(font, "linewidth") || (bold ? size / 5 : textPen),
          face: val(font, "face"),
          bold,
          italic: font.includes("italic"),
          angle: -number(n, "rotate", 0),
          // A lone "center" centres the text across its own direction.
          align: either(
            "left",
            "right",
            justify.includes("center") ? "center" : "left",
          ),
          valign: either("top", "bottom", "center"),
        });
      }
    }
  }
  return items;
}
