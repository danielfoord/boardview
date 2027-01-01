import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { Files, openProject } from "./project.ts";
import { type Look, Scene } from "./scene.ts";
import { thing } from "./select.ts";
import type { Piece } from "./types.ts";

/** What is drawn with it, as text. */
class Path {
  did: string[] = [];
  constructor() {
    const note = (name: string) => (...all: unknown[]) => void this.did.push(`${name} ${all}`);
    for (const name of ["moveTo", "lineTo", "closePath", "rect", "roundRect"]) Object.assign(this, { [name]: note(name) });
  }
  addPath({ did }: Path, { a, b, c, d, e, f }: DOMMatrix2DInit) {
    this.did.push(`${[a, b, c, d, e, f]}: ${did}`);
  }
}
Object.assign(globalThis, { Path2D: Path });

const look: Look = { hidden: new Set(["F.Fab"]), selection: [], dim: false, theme: "light", grid: { size: 1, origin: [0, 0] } };

/** Everything that a picture is made of, whatever the order within one colour. */
function painted(scene: Scene, now = look, stale: Parameters<Scene["paint"]>[6] = null): { drawn: string[]; clip: string[] } {
  const drawn: string[] = [], clip: string[] = [];
  const draw = (how: string) => (path?: Path) => void drawn.push([how, ctx.globalAlpha, how === "fill" ? ctx.fillStyle : `${ctx.strokeStyle} ${ctx.lineWidth}`, ...(path?.did ?? []).toSorted()].join("\n"));
  const ctx: any = new Proxy({ fill: draw("fill"), stroke: draw("stroke"), clip: (p: Path) => void clip.push(...p.did), strokeRect: (...all: number[]) => void drawn.push(`frame ${all}`) } as Record<string, unknown>, { get: (o, name) => (name in o ? o[name as string] : () => {}) });
  scene.paint(ctx, 1600, 1000, 2, { x: 120, y: 74, scale: 20, flipped: false }, now, stale);
  return { drawn: drawn.toSorted(), clip };
}

const path = fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url)).replaceAll("\\", "/"), file = path.replace("_pro", "_pcb");

test("after an edit a drawing is the same as one that is put together anew", async () => {
  const text = await readFile(file, "utf8"), pieces = text.slice(0, text.lastIndexOf(")")).split(/\n(?=\t\()/).slice(1);
  const files = new Files((p) => readFile(p)), scene = new Scene((await openProject(path, files)).board!);
  painted(scene);
  let left = pieces.length;
  const edit = async (at: number, remove: number, insert: string[]) => {
    await files.patch([{ file, at, remove, insert }], [[file, (left += insert.length - remove)]]);
    const stale = scene.become((await openProject(path, files)).board!);
    assert.deepEqual(painted(scene).drawn, painted(new Scene(scene.doc)).drawn);
    return stale;
  };
  for (const kind of ["footprint", "segment", "via", "zone", "gr_text"]) {
    const at = pieces.findIndex((p) => p.startsWith(`\t(${kind}`)), piece = pieces[at]!;
    assert.equal((await edit(at, 1, []))?.length, 1, kind);
    assert.equal((await edit(at, 0, [piece]))?.length, 1);
    assert.equal((await edit(at, 1, [piece.replace(/\((at|start|xy) [\d.]+/, "($1 117")]))?.length, 2);
  }
  // The edge is the board's ground too.
  const edge = pieces.findIndex((p) => p.startsWith("\t(gr_") && p.includes("Edge.Cuts"));
  await edit(edge, 1, []);
});

test("what is taken out is gone until it is back, and only what changed is painted again", async () => {
  const doc = (await openProject(path, (p) => readFile(p))).board!, scene = new Scene(doc), all = painted(scene);
  const part = [...doc.pieces.values()].find((p) => p.ref === "R1")!, [x, y] = part.at!;
  const [stale] = scene.take(new Set([part]));
  assert.ok(stale![0] < x && stale![1] < y && stale![2] > x && stale![3] > y);
  const without = new Scene({ ...doc, items: doc.items.filter((i) => i.from !== part), pieces: new Map([...doc.pieces].filter(([, p]) => p !== part)), origin: {} });
  assert.deepEqual(painted(scene).drawn, painted(without).drawn);
  assert.deepEqual(scene.take(new Set([part])), []);
  assert.equal(scene.take(new Set<Piece>()).length, 1);
  assert.deepEqual(painted(scene), all);
  // Only what is near it, in whole pixels.
  const few = painted(scene, look, [stale!]);
  assert.ok(few.drawn.length < all.drawn.length);
  assert.match(few.clip[0]!, /^rect \d+,\d+,\d+,\d+$/);
  assert.deepEqual(painted(scene, look, []), { drawn: [], clip: [] });
});

test("what is selected is painted where it is, unless everything else goes back", async () => {
  const doc = (await openProject(path, (p) => readFile(p))).board!, scene = new Scene(doc), [one, two] = [...doc.pieces.values()];
  const only = { ...look, selection: [thing(one!)] };
  assert.deepEqual(scene.between(look, { ...look, hidden: new Set(look.hidden), grid: { ...look.grid! } }), []);
  assert.equal(scene.between(look, only)?.length, 1);
  assert.equal(scene.between(only, { ...look, selection: [thing(two!)] })?.length, 2);
  for (const other of [{ dim: true }, { theme: "dark" as const }, { hidden: new Set<string>() }, { grid: null }, { selection: [{ type: "net" as const, key: "GND" }] }]) assert.equal(scene.between(only, { ...only, ...other }), null);
});
