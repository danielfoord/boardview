import { drawingRules, schematic } from "./schematic.js";
import {
  ignored,
  isProject,
  isArchive,
  isDesign,
  isDrawingSheet,
  isModel,
  normalize,
  stem,
  leaf,
} from "./project-files.js";
import { sheet, finish, pad, path, bounds, rotate } from "./model.js";
import {
  all,
  angle,
  fontOf,
  get,
  graphic,
  hidden,
  justifyOf,
  layer,
  parse,
  propertyList,
  props,
  pts,
  threePoint,
  val,
  xy,
} from "./sexpr.js";
import { drawingSheet, frame, titleFields } from "./worksheet.js";
import { modelLibrary } from "./model-files.js";
import { unzipSync, strFromU8 } from "fflate";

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
// Sides ("F", "B") where the solder mask leaves a pad or via open.
function openSides(layers) {
  return ["F", "B"].filter((s) =>
    layers?.some((l) => l === "*.Mask" || l === s + ".Mask"),
  );
}
// Vias are covered unless the board or the via itself says otherwise.
function bareSides(n, usual) {
  const rule = get(n, "tenting");
  if (!rule) return usual;
  return ["front", "back"]
    .filter((s) => {
      const own = val(rule, s);
      if (own === "none") return usual.includes(s === "front" ? "F" : "B");
      return own ? own === "no" : !rule.includes(s);
    })
    .map((s) => (s === "front" ? "F" : "B"));
}
// 3D models are placed in mm, or in inches by KiCad 5.
const visibleModel = (n) => val(n, "hide") !== "yes" && !n.includes("hide");
function modelOf(n) {
  const triple = (key, other) =>
    get(get(n, key), "xyz")?.slice(1, 4).map(Number) || other;
  return {
    path: n[1],
    offset: triple("offset") || triple("at", [0, 0, 0]).map((v) => v * 25.4),
    scale: triple("scale", [1, 1, 1]),
    rotate: triple("rotate", [0, 0, 0]),
  };
}
// Files stored in the board are compressed and wrapped in base64 text.
function embeddedModels(root) {
  const found = new Map();
  for (const n of [root, ...all(root, "footprint")])
    for (const f of all(get(n, "embedded_files"), "file")) {
      const data = get(f, "data");
      if (val(f, "type") === "model" && data)
        found.set(val(f, "name"), data.slice(1).join("").replace(/\|/g, ""));
    }
  return found;
}
// A pad seen in the footprint's own directions, with its sides swapped if it
// stands across them.
function quarter({ w, h }, [x, y], angle) {
  const across = Math.abs(Math.round(angle / 90)) % 2;
  return { x, y, w: across ? h : w, h: across ? w : h };
}
function pcb(root, name) {
  let doc = sheet(name),
    items = doc.items;
  doc.fields = { ...titleFields(root, {}), FILENAME: name };
  doc.embedded = embeddedModels(root);
  doc.copper = (get(root, "layers") || [])
    .filter((l) => l[1]?.endsWith(".Cu"))
    .map((l) => l[1]);
  doc.thickness = +val(get(root, "general"), "thickness") || 1.6;
  const nets = new Map(all(root, "net").map((n) => [n[1], n[2] ?? n[1]]));
  const bare = bareSides(get(root, "setup"), []);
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
          open: bareSides(n, bare),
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
          side = val(sub, "layers");
        const drill = get(sub, "drill") || [],
          size = drill.filter((v) => Number.isFinite(+v)).map(Number);
        const land = pad(...move(xy(sub)), w, h, sub[1], net(sub), {
          angle: angle(sub),
          round: ["circle", "oval"].includes(sub[3]),
          radius: w * (+val(sub, "roundrect_rratio") || 0),
          // A slot has a second size, along the pad's own vertical axis.
          hole: size[0] || 0,
          ...(size[1] && size[1] !== size[0] && { slot: size[1] }),
          side,
          open: openSides(get(sub, "layers")),
          ref,
          npth: sub[2] === "np_thru_hole",
        });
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
    // The body outline in the footprint's own directions, for the 3D view.
    const silk = shapes.filter((s) => s.layer.endsWith(".SilkS"));
    const turned = (
      fab.length ? fab : pads.length ? [...pads, ...silk] : []
    ).map((i) =>
      i.points
        ? { points: i.points.map(([a, b]) => rotate([a - x, b - y], -ang)) }
        : quarter(i, rotate([i.x - x, i.y - y], -ang), i.angle - ang),
    );
    const body = turned.length ? bounds(turned) : null;
    let box = bounds(fab.length ? fab : pads.length ? pads : shapes);
    if (!Number.isFinite(box.x)) box = { x, y, w: 2, h: 2 };
    doc.parts.push({
      ...box,
      w: Math.max(1, box.w),
      h: Math.max(1, box.h),
      ref,
      value,
      symbolId: val(n, "path")?.split("/").at(-1),
      footprint: n[1],
      pose: { at: [x, y], angle: ang },
      ...(body && { body: { ...body, fab: !!fab.length } }),
      models: all(n, "model").filter(visibleModel).map(modelOf),
      pads,
      properties: propertyList(n),
      side: l,
    });
  }
  return finish(doc);
}
export function readDesign(source, name, rules) {
  const root = parse(source.trim());
  if (root[0] === "kicad_pcb") return pcb(root, name);
  if (root[0] === "kicad_sch") return schematic(root, name, rules);
  throw Error("Expected a modern KiCad board or schematic.");
}
// Reconcile local labels and the qualified names assigned by PCB Editor.
// Use numbered component pins as evidence and keep ambiguous names separate.
function linkNets(schematic, board) {
  const byRef = new Map(board.parts.map((p) => [p.ref, p]));
  const links = new Map();
  for (const p of schematic.parts) {
    const footprint = byRef.get(p.ref);
    if (!footprint) continue;
    // A reused designator may refer to a different part on an older board.
    if (p.symbolId && footprint.symbolId && p.symbolId !== footprint.symbolId)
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
  for (const i of schematic.items) {
    const candidates = links.get(i.net);
    if (candidates?.size === 1) i.net = candidates.values().next().value;
  }
  finish(schematic);
}
export function projectEntries(files) {
  const entries = new Map();
  const archives = [];
  let total = 0;
  function accept(name, size) {
    if (
      !(isDesign(name) || isDrawingSheet(name)) ||
      ignored(name) ||
      !normalize(name)
    )
      return false;
    total += size;
    if (total > 60 * 1024 * 1024)
      throw Error(
        "KiCad design files exceed 60 MB. Choose a smaller project folder.",
      );
    return true;
  }
  function add(name, bytes) {
    const path = normalize(name);
    if (entries.has(path))
      throw Error(
        "Duplicate project path " +
          path +
          ". Open one folder or ZIP at a time.",
      );
    entries.set(path, bytes);
  }
  for (const { name, bytes } of files) {
    if (isArchive(name)) {
      archives.push(bytes);
      const selected = unzipSync(bytes, {
        filter: (f) => accept(f.name, f.originalSize),
      });
      for (const [path, content] of Object.entries(selected))
        add(path, content);
    } else if (accept(name, bytes.length)) add(name, bytes);
  }
  const projects = [...entries.keys()].filter(isProject).sort();
  if (![...entries.keys()].some((n) => /\.kicad_(pcb|sch)$/i.test(n)))
    throw Error(
      projects.length
        ? "A .kicad_pro file contains project settings. Choose the containing folder or a ZIP with the board and schematic files."
        : "No KiCad designs found. Choose a folder or ZIP containing .kicad_pcb or .kicad_sch files.",
    );
  return { entries, projects, archives };
}

export function openProject({ entries, projects }, project = projects[0]) {
  const docs = [],
    warnings = [],
    seen = new Set();
  const paths = [...entries.keys()].filter(
    (n) => !isProject(n) && !isDrawingSheet(n),
  );
  const lower = new Map([...entries.keys()].map((p) => [p.toLowerCase(), p]));
  const lookup = (p) => (entries.has(p) ? p : lower.get(p.toLowerCase()));
  const directory = (p) => p.slice(0, p.lastIndexOf("/") + 1);
  const root = project ? stem(project) : "";
  const projectDir = directory(root);
  const label = leaf(root);
  const variables = new Map();
  let rules, border;
  if (project) {
    if (!projects.includes(project))
      throw Error("Select a project from this folder.");
    try {
      const config = JSON.parse(
        strFromU8(entries.get(project)).replace(/^\uFEFF/, ""),
      );
      rules = drawingRules(config);
      for (const [key, value] of Object.entries(config.text_variables || {}))
        if (typeof value === "string") variables.set(key, value);
      border = config.schematic?.page_layout_descr_file;
    } catch {
      warnings.push("Could not read settings from " + leaf(project) + ".");
    }
    variables.set("PROJECTNAME", label);
  }
  function expand(s, fields) {
    return s.replace(
      /\$\{([^}]+)\}/g,
      (match, key) => fields?.[key] ?? variables.get(key) ?? match,
    );
  }
  function visit(path, depth = 0) {
    if (!path || seen.has(path)) return;
    seen.add(path);
    let doc;
    try {
      doc = readDesign(strFromU8(entries.get(path)), leaf(path), rules);
    } catch (e) {
      warnings.push(path + " — " + e.message);
      return;
    }
    doc.path = path;
    doc.depth = depth;
    doc.displayPath = path.startsWith(projectDir)
      ? path.slice(projectDir.length)
      : path;
    docs.push(doc);
    for (const block of doc.blocks || []) {
      const file = block.file;
      let child = expand(file).replaceAll("\\", "/");
      const prefix = "${KIPRJMOD}/";
      const fromRoot = child.startsWith(prefix);
      if (fromRoot) child = child.slice(prefix.length);
      const target =
        (!fromRoot && lookup(normalize(directory(path) + child))) ||
        lookup(normalize(projectDir + child));
      if (target && /\.kicad_sch$/i.test(target)) {
        block.target = target;
        visit(target, depth + 1);
      } else warnings.push("Missing sheet " + file + " in " + doc.name);
    }
  }
  // Prefer the project board and root sheet, independent of ZIP/directory order.
  const boardPath = lookup(root + ".kicad_pcb");
  const sheetPath = lookup(root + ".kicad_sch");
  if (project) {
    visit(boardPath);
    visit(sheetPath);
  }
  if (projects.length < 2) {
    paths.sort(
      (a, b) => a.split("/").length - b.split("/").length || a.localeCompare(b),
    );
    for (const path of paths) visit(path);
  } else if (!docs.length && !warnings.length) {
    throw Error(
      "No board or schematic matches " +
        leaf(project) +
        ". Choose the project folder directly.",
    );
  }
  if (!docs.length)
    throw Error(warnings[0] || "No readable board or schematic found.");
  // Number the sheets, then draw their borders and title blocks.
  let layout = drawingSheet();
  if (border) {
    const file = lookup(
      normalize(projectDir + expand(border).replace(/^\$\{KIPRJMOD\}/, "")),
    );
    try {
      layout = drawingSheet(strFromU8(entries.get(file)));
    } catch {
      warnings.push("Could not read the drawing sheet " + border + ".");
    }
  }
  const byPath = new Map(docs.map((d) => [d.path, d]));
  for (const top of docs.filter((d) => d.schematic && !d.depth)) {
    let count = 0;
    const found = [];
    function walk(doc, path, name, page, parents) {
      if (parents.includes(doc) || ++count > 5000) return;
      if (!doc.fields["#"]) {
        Object.assign(doc.fields, {
          "#": page || String(count),
          SHEETPATH: path,
          SHEETNAME: name,
          FILENAME: doc.name,
        });
        found.push(doc);
      }
      for (const b of doc.blocks)
        if (byPath.has(b.target))
          walk(
            byPath.get(b.target),
            path + b.title + "/",
            b.title,
            b.page || top.pages.get(b.uuid),
            [...parents, doc],
          );
    }
    walk(top, "/", "", top.pages.get(""), []);
    for (const doc of found) doc.fields["##"] = String(count);
  }
  for (const doc of docs) {
    const fill = (s) => expand(expand(s, doc.fields), doc.fields);
    for (const i of doc.items) if (i.str) i.str = fill(i.str);
    for (const part of doc.parts) {
      if (part.value) part.value = fill(part.value);
      for (const field of part.properties) field[1] = fill(field[1]);
    }
    if (doc.schematic) {
      doc.items.push(...frame(layout, doc.page, fill, doc.fields["#"] === "1"));
      finish(doc);
    }
  }
  const boards = docs.filter((d) => !d.schematic);
  const sheets = docs.filter((d) => d.schematic);
  const childPaths = new Set(
    sheets.flatMap((d) => d.blocks.map((b) => b.target)),
  );
  const mainBoard = boards.find((b) => b.path === boardPath) || boards[0];
  const mainSheet =
    sheets.find((s) => s.path === sheetPath) ||
    sheets.find((s) => mainBoard && stem(s.path) === stem(mainBoard.path)) ||
    sheets.find((s) => !childPaths.has(s.path)) ||
    sheets[0];
  for (const b of boards) {
    b.pair =
      sheets.find((s) => stem(s.path) === stem(b.path))?.path ||
      mainSheet?.path;
  }
  for (const s of sheets) {
    const b = boards.find((b) => stem(s.path) === stem(b.path)) || mainBoard;
    if (b) {
      s.pair = b.path;
      linkNets(s, b);
    }
  }
  const main = mainBoard || mainSheet;
  return {
    docs: [main, ...docs.filter((d) => d !== main)],
    warnings,
    project: label,
  };
}
// Unpack only those 3D models in a ZIP that its boards use.
export function archivedModels({ archives }, docs) {
  const paths = new Set(
    docs.flatMap((d) =>
      d.parts.flatMap((p) => (p.models || []).map((m) => m.path)),
    ),
  );
  const found = [];
  if (!paths.size) return found;
  for (const bytes of archives) {
    const names = [];
    unzipSync(bytes, {
      filter(f) {
        if (isModel(f.name) && !ignored(f.name)) names.push({ name: f.name });
        return false;
      },
    });
    const library = modelLibrary();
    library.add(names);
    const used = new Set([...paths].map((p) => library.find(p)?.name));
    let total = 0;
    const models = unzipSync(bytes, {
      filter: (f) =>
        used.has(f.name) && (total += f.originalSize) < 200 * 1024 * 1024,
    });
    for (const [name, content] of Object.entries(models))
      found.push({ name: normalize(name), bytes: content });
  }
  return found;
}
export function loadFiles(files) {
  return openProject(projectEntries(files)).docs;
}
