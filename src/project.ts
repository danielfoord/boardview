// Reads a project: its board, and its schematic with every sheet as often as it is used.
import { wrap } from "./boxes.ts";
import { linkNets, readDesign } from "./kiviewer/kicad.js";
import { finish, sort } from "./kiviewer/model.js";
import { leaf, stem } from "./kiviewer/project-files.js";
import { drawingRules } from "./kiviewer/schematic.js";
import { all, get, parse, val } from "./kiviewer/sexpr.js";
import { decodeName } from "./kiviewer/stroke-font.js";
import { drawingSheet, frame } from "./kiviewer/worksheet.js";
import type { Block, Doc, Item, Part } from "./types.ts";

export interface Project {
  name: string;
  board: Doc | null;
  /** In the order of the schematic, from the first sheet down. */
  sheets: Doc[];
  /** What could not be read. */
  problems: string[];
  /** How the project has its sheets drawn. */
  rules?: unknown;
}

/** Gives a file's contents. Fails if there is none. */
export type Read = (path: string) => Promise<ArrayBuffer | Uint8Array>;

/** Pieces of a file that took the place of others. A piece is what is directly inside the file's outermost brackets. */
export interface Patch {
  file: string;
  at: number;
  remove: number;
  insert: string[];
}

/** What is about a whole board. All of it is drawn anew if one of these changes. */
const WHOLE = /^(version|general|layers|setup|title_block|paper|property|net)$/;

/** What was made of the files. An edit only has that made again which it touched. */
class Made {
  private config: string | null = null;
  private about: unknown[] = [];
  /** By the lists in the file of the board. */
  pieces = new WeakMap<object, unknown>();
  /** By their places. `turn` says how the file was, and `rest` is everything else that they came from. */
  sheets = new Map<string, { doc: Raw; turn: number; rest: string }>();

  /** Call first. The settings are in everything. */
  begin(config: string): void {
    if (config !== this.config) [this.config, this.about, this.sheets] = [config, [], new Map()];
  }

  /** What of a board can be used again. */
  of(board: unknown[]): WeakMap<object, unknown> {
    const about = board.filter((n) => Array.isArray(n) && WHOLE.test(n[0]));
    if (!about.length || about.length !== this.about.length || about.some((n, i) => n !== this.about[i])) this.pieces = new WeakMap();
    this.about = about;
    return this.pieces;
  }
}

/** The files of a project as they were read, with the edits since. Each is read and taken apart once. */
export class Files {
  private texts = new Map<string, Promise<string>>();
  private trees = new Map<string, Promise<unknown[]>>();
  private turns = new Map<string, number>();
  readonly made = new Made();
  private read: Read;

  constructor(read: Read) {
    this.read = read;
  }

  text(file: string): Promise<string> {
    if (!this.texts.has(file)) this.texts.set(file, this.read(file).then((bytes) => new TextDecoder().decode(bytes)));
    return this.texts.get(file)!;
  }

  tree(file: string): Promise<unknown[]> {
    if (!this.trees.has(file)) this.trees.set(file, this.text(file).then((t) => parse(t.trim())));
    return this.trees.get(file)!;
  }

  /** Another number after each edit. */
  turn(file: string): number {
    return this.turns.get(file) ?? 0;
  }

  /**
   * Makes the edits here too. `pieces` says how many each file has then. One with another number is read again.
   * A file can also have the system's name for it, which has backslashes on Windows.
   */
  async patch(edits: Patch[], pieces: [file: string, count: number][]): Promise<void> {
    for (const { file, at, remove, insert } of edits) {
      const tree = await this.trees.get(slashes(file))?.catch(() => null);
      // The first is the file's own name.
      tree?.splice(at + 1, remove, ...insert.map((t) => parse(t.trim())));
    }
    for (const [named, count] of pieces) {
      const file = slashes(named);
      this.turns.set(file, this.turn(file) + 1);
      // The tree is what counts from now on. Settings are text, and have none.
      this.texts.delete(file);
      const tree = await this.trees.get(file)?.catch(() => null);
      if (tree?.length !== count + 1) this.trees.delete(file);
    }
  }
}

/** A sheet that is used again and again inside itself has to end somewhere. */
const MOST_SHEETS = 1000;

type Fields = Record<string, string>;
type Raw = Doc & { fields: Fields; pages: Map<string, string>; fresh?: { items: Item[]; parts: Part[] }; paper?: unknown };

/** In the order of the pages. Those without a number come after the others, as they are in the file. */
const byPage = (a: string | undefined, b: string | undefined): number => (a && b ? sort(a, b) : Number(!a) - Number(!b));
/** The border and the title block of a board are off at first. */
const DRAWING_SHEET = "Drawing sheet";

const slashes = (path: string) => path.replaceAll("\\", "/");
const folderOf = (path: string) => path.slice(0, path.lastIndexOf("/") + 1);

/** Where a sheet's file is, from the folder of the file that names it. */
export function resolve(folder: string, file: string): string {
  file = slashes(file);
  const parts = /^(\/|[a-z]:\/)/i.test(file) ? [] : folder.split("/").slice(0, -1);
  for (const part of file.split("/")) {
    if (part === "..") parts.pop();
    else if (part !== ".") parts.push(part);
  }
  return parts.join("/");
}

/** What is to be pasted on a drawing, as one of its own. */
export function readPasted(text: string, on: Doc, { rules }: Project): Doc {
  return readDesign(parse(text.trim()), on.name, rules as never, on.path) as unknown as Doc;
}

/** A symbol or a footprint from a library, as a drawing of its own. */
export function readPart(text: string, { rules }: Project): Doc {
  const root = /^\s*\(footprint\s/.test(text) ? "kicad_pcb" : "kicad_sch";
  return readDesign(parse(`(${root} ${text.trim()})`), "", rules as never, "") as unknown as Doc;
}

export async function openProject(path: string, from: Read | Files): Promise<Project> {
  path = slashes(path);
  const files = from instanceof Files ? from : new Files(from), text = (file: string) => files.text(file);
  const problems: string[] = [], folder = folderOf(path), name = stem(leaf(path));
  const problem = (what: string, e: unknown) => problems.push(`${what}: ${e instanceof Error ? e.message : String(e)}`);

  let config: Record<string, any> = {}, settings = "";
  try {
    settings = await text(path);
    config = JSON.parse(settings.replace(/^\uFEFF/, ""));
  } catch (e) {
    // It only has settings. A link can be to a board alone.
    if (!/No such file|cannot find/i.test(String(e))) problem(leaf(path), e);
  }
  const variables: Fields = { PROJECTNAME: name };
  for (const [key, value] of Object.entries(config.text_variables ?? {})) if (typeof value === "string") variables[key] = value;
  const expand = (s: string, fields: Fields = {}): string => s.replace(/\$\{([^}]+)\}/g, (all, key) => fields[key] ?? variables[key] ?? all);
  const rules = drawingRules(config), { made } = files;
  made.begin(settings);

  const readBoard = async (): Promise<Raw | null> => {
    const file = `${stem(path)}.kicad_pcb`;
    let root;
    try {
      root = await files.tree(file);
    } catch (e) {
      // A project can be without a board, or without a schematic.
      if (!/No such file|cannot find/i.test(String(e))) problem(leaf(file), e);
      return null;
    }
    try {
      const origin = made.of(root);
      return Object.assign(readDesign(root, leaf(file), undefined, undefined, origin) as unknown as Raw, { file, path: file, title: "Board", depth: 0, pageNumber: "", origin });
    } catch (e) {
      problem(leaf(file), e);
      return null;
    }
  };

  const sheets: Raw[] = [], rests: string[] = [];
  const sheetAt = async (file: string, at: string) => readDesign(await files.tree(file), leaf(file), rules, at) as unknown as Raw;
  /** `above` are the ids and names of the sheets down to this one, and `inside` their files. */
  const readSheet = async (file: string, title: string, above: { path: string; names: string }, inside: string[], page?: string): Promise<string | undefined> => {
    if (sheets.length >= MOST_SHEETS || inside.includes(file)) return;
    let doc: Raw, at: string;
    try {
      const root = await files.tree(file);
      at = above.path || `/${val(root as never, "uuid")}`;
      const before = made.sheets.get(at);
      doc = before?.doc.file === file && before.turn === files.turn(file) ? before.doc : await sheetAt(file, at);
    } catch (e) {
      if (inside.length || !/No such file|cannot find/i.test(String(e))) problem(leaf(file), e);
      return;
    }
    Object.assign(doc, { file, path: at, title, depth: inside.length });
    sheets.push(doc);
    const number = page ?? (inside.length ? undefined : doc.pages.get("")) ?? String(sheets.length);
    Object.assign(doc, { pageNumber: number });
    const fields = { "#": number, SHEETPATH: above.names, SHEETNAME: inside.length ? title : "", FILENAME: doc.name };
    Object.assign(doc.fields, fields);
    rests.push(JSON.stringify(fields));
    const first = sheets[0]!, pageOf = (b: Block) => b.page ?? first.pages.get(b.uuid);
    for (const block of ((doc.blocks ?? []) as Block[]).slice().sort((a, b) => byPage(pageOf(a), pageOf(b)))) {
      const name = expand(block.file).replace(/^\$\{KIPRJMOD\}\//, folder);
      const next = { path: `${at}/${block.uuid}`, names: `${above.names}${block.title}/` };
      block.target = await readSheet(resolve(folderOf(file), name), block.title, next, [...inside, file], pageOf(block));
    }
    return at;
  };
  /** KiCad 10 can have more than one sheet at the top. */
  const tops: { filename?: string; name?: string }[] = config.schematic?.top_level_sheets ?? [];
  const readSheets = async () => {
    const list = tops.filter((t) => t.filename);
    if (!list.length) list.push({ filename: `${name}.kicad_sch` });
    const found = await Promise.all(list.map(async (top) => {
      const file = resolve(folder, top.filename!);
      const own = await (async () => all(get(await files.tree(file) as never, "sheet_instances"), "path").find((p: unknown[]) => p[1] === "/"))().catch(() => null);
      return { file, title: top.name || name, page: own && val(own, "page") };
    }));
    found.sort((a, b) => byPage(a.page ?? undefined, b.page ?? undefined));
    // With more than one, KiCad has their names in front of those of their nets.
    for (const { file, title } of found) await readSheet(file, title, { path: "", names: found.length > 1 ? `/${title}/` : "/" }, []);
  };

  const [board] = await Promise.all([readBoard(), readSheets()]);

  // The border and the title block, KiCad's own or the project's.
  let border = drawingSheet(), drawn = "";
  const own = async (named: string | undefined): Promise<string> => (named ? text(resolve(folder, expand(named).replace(/^\$\{KIPRJMOD\}\//, folder))) : "");
  const onSheets: string | undefined = config.schematic?.page_layout_descr_file, onBoard: string | undefined = config.pcbnew?.page_layout_descr_file;
  if (onSheets && sheets.length) {
    try {
      drawn = await own(onSheets);
      border = drawingSheet(drawn);
    } catch (e) {
      problem(leaf(onSheets), e);
    }
  }
  const fill = (doc: Raw) => {
    const filled = (s: string) => expand(expand(s, doc.fields), doc.fields);
    for (const i of doc.fresh!.items) if (i.str) i.str = i.room === undefined ? filled(i.str) : wrap(i, filled(i.str));
    for (const p of doc.fresh!.parts) {
      if (p.value) p.value = filled(p.value);
      for (const field of p.properties) field[1] = filled(field[1]);
    }
    return filled;
  };
  /** "{slash}" and the like in names of nets. Whether there were any. */
  const decode = ({ fresh }: Raw) => {
    const coded = [...new Set([...fresh!.items, ...fresh!.parts.flatMap((p) => p.pads)])].filter((i) => i.net?.includes("{"));
    for (const i of coded) i.net = decodeName(i.net);
    return coded.length > 0;
  };
  if (board) {
    if (decode(board)) finish(board);
    const filled = fill(board);
    delete board.fresh;
    Object.assign(board.fields, { "#": "1", "##": "1", SHEETPATH: "", SHEETNAME: "" });
    let around = border;
    if (onBoard !== onSheets || !sheets.length) around = await own(onBoard).then((t) => (t ? drawingSheet(t) : drawingSheet()), () => drawingSheet());
    board.items.push(...(frame(around, board.paper as never, filled, true, board.problems) as never[]));
    board.layers.push(DRAWING_SHEET);
  }
  const symbols = new Map<string, Set<string>>();
  for (const s of sheets) for (const p of s.parts) symbols.set(p.ref, (symbols.get(p.ref) ?? new Set()).add(p.symbolId!));
  // What a sheet gets from the others and from the board.
  const placed = new Map(board?.parts.map((p) => [p.ref, [p.symbolId, ...p.pads.map((i) => `${i.num} ${i.net}`)].join("\n")])), nets = board?.nets.join("\n");
  for (const [n, sheet] of sheets.entries()) {
    const rest = JSON.stringify([sheets.length, drawn, nets, rests[n], sheet.parts.map((p) => [p.ref, [...symbols.get(p.ref)!], placed.get(p.ref)])]);
    let s = sheet;
    if (!s.fresh) {
      if (made.sheets.get(s.path)?.rest === rest) continue;
      const { file, path, title, depth, pageNumber, fields, blocks } = s;
      s = sheets[n] = Object.assign(await sheetAt(file, path), { file, path, title, depth, pageNumber });
      Object.assign(s.fields, { ...fields });
      s.blocks?.forEach((b, i) => blocks?.[i]?.target && (b.target = blocks[i].target));
    }
    s.fields["##"] = String(sheets.length);
    decode(s);
    s.items.push(...(frame(border, s.page as never, fill(s), s.pageNumber === "1", s.problems) as never[]));
    if (board) linkNets(s, board, symbols);
    else finish(s);
    delete s.fresh;
    made.sheets.set(s.path, { doc: s, turn: files.turn(s.file), rest });
  }
  for (const at of made.sheets.keys()) if (!sheets.some((s) => s.path === at)) made.sheets.delete(at);
  for (const doc of board ? [board, ...sheets] : sheets) for (const p of new Set(doc.problems)) if (!problems.includes(`${doc.name}: ${p}`)) problems.push(`${doc.name}: ${p}`);
  if (!board && !sheets.length && !problems.length) problems.push(`There is no board or schematic next to ${leaf(path)}.`);
  return { name, board, sheets, problems, rules };
}
