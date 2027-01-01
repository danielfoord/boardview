// Reads a project: its board, and its schematic with every sheet as often as it is used.
import { wrap } from "./boxes.ts";
import { linkNets, readDesign } from "./kiviewer/kicad.js";
import { finish } from "./kiviewer/model.js";
import { leaf, stem } from "./kiviewer/project-files.js";
import { drawingRules } from "./kiviewer/schematic.js";
import { parse, val } from "./kiviewer/sexpr.js";
import { decodeName } from "./kiviewer/stroke-font.js";
import { drawingSheet, frame } from "./kiviewer/worksheet.js";
import type { Block, Doc } from "./types.ts";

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

/** The files of a project as they were read, with the edits since. Each is read and taken apart once. */
export class Files {
  private texts = new Map<string, Promise<string>>();
  private trees = new Map<string, Promise<unknown[]>>();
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
type Raw = Doc & { fields: Fields; pages: Map<string, string> };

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

export async function openProject(path: string, from: Read | Files): Promise<Project> {
  path = slashes(path);
  const files = from instanceof Files ? from : new Files(from), text = (file: string) => files.text(file);
  const problems: string[] = [], folder = folderOf(path), name = stem(leaf(path));
  const problem = (what: string, e: unknown) => problems.push(`${what}: ${e instanceof Error ? e.message : String(e)}`);

  let config: Record<string, any> = {};
  try {
    config = JSON.parse((await text(path)).replace(/^\uFEFF/, ""));
  } catch (e) {
    // It only has settings. A link can be to a board alone.
    if (!/No such file|cannot find/i.test(String(e))) problem(leaf(path), e);
  }
  const variables: Fields = { PROJECTNAME: name };
  for (const [key, value] of Object.entries(config.text_variables ?? {})) if (typeof value === "string") variables[key] = value;
  const expand = (s: string, fields: Fields = {}): string => s.replace(/\$\{([^}]+)\}/g, (all, key) => fields[key] ?? variables[key] ?? all);
  const rules = drawingRules(config);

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
      return Object.assign(readDesign(root, leaf(file)) as unknown as Raw, { file, path: file, title: "Board", depth: 0, pageNumber: "" });
    } catch (e) {
      problem(leaf(file), e);
      return null;
    }
  };

  const sheets: Raw[] = [];
  /** `above` are the ids and names of the sheets down to this one, and `inside` their files. */
  const readSheet = async (file: string, title: string, above: { path: string; names: string }, inside: string[], page?: string): Promise<string | undefined> => {
    if (sheets.length >= MOST_SHEETS || inside.includes(file)) return;
    let doc: Raw, at: string;
    try {
      const root = await files.tree(file);
      at = above.path || `/${val(root as never, "uuid")}`;
      doc = readDesign(root, leaf(file), rules, at) as unknown as Raw;
    } catch (e) {
      if (inside.length || !/No such file|cannot find/i.test(String(e))) problem(leaf(file), e);
      return;
    }
    Object.assign(doc, { file, path: at, title, depth: inside.length });
    sheets.push(doc);
    const number = page ?? (inside.length ? undefined : doc.pages.get("")) ?? String(sheets.length);
    Object.assign(doc, { pageNumber: number });
    Object.assign(doc.fields, { "#": number, SHEETPATH: above.names, SHEETNAME: inside.length ? title : "", FILENAME: doc.name });
    const first = sheets[0]!;
    for (const block of (doc.blocks ?? []) as Block[]) {
      const name = expand(block.file).replace(/^\$\{KIPRJMOD\}\//, folder);
      const next = { path: `${at}/${block.uuid}`, names: `${above.names}${block.title}/` };
      block.target = await readSheet(resolve(folderOf(file), name), block.title, next, [...inside, file], block.page ?? first.pages.get(block.uuid));
    }
    return at;
  };
  /** KiCad 10 can have more than one sheet at the top. */
  const tops: { filename?: string; name?: string }[] = config.schematic?.top_level_sheets ?? [];
  const readSheets = async () => {
    const list = tops.filter((t) => t.filename);
    if (!list.length) list.push({ filename: `${name}.kicad_sch` });
    for (const top of list) await readSheet(resolve(folder, top.filename!), top.name || name, { path: "", names: "/" }, []);
  };

  const [board] = await Promise.all([readBoard(), readSheets()]);

  // The border and the title block, KiCad's own or the project's.
  let border = drawingSheet();
  const own: string | undefined = config.schematic?.page_layout_descr_file;
  if (own && sheets.length) {
    try {
      border = drawingSheet(await text(resolve(folder, expand(own).replace(/^\$\{KIPRJMOD\}\//, folder))));
    } catch (e) {
      problem(leaf(own), e);
    }
  }
  const fill = (doc: Raw) => {
    const filled = (s: string) => expand(expand(s, doc.fields), doc.fields);
    for (const i of doc.items) if (i.str) i.str = i.room === undefined ? filled(i.str) : wrap(i, filled(i.str));
    for (const p of doc.parts) {
      if (p.value) p.value = filled(p.value);
      for (const field of p.properties) field[1] = filled(field[1]);
    }
    return filled;
  };
  // "{slash}" and the like in names of nets.
  for (const doc of board ? [board, ...sheets] : sheets) {
    for (const i of new Set([...doc.items, ...doc.parts.flatMap((p) => p.pads)])) if (i.net?.includes("{")) i.net = decodeName(i.net);
    if (doc === board) finish(doc);
  }
  if (board) fill(board);
  const symbols = new Map<string, Set<string>>();
  for (const s of sheets) for (const p of s.parts) symbols.set(p.ref, (symbols.get(p.ref) ?? new Set()).add(p.symbolId!));
  for (const s of sheets) {
    s.fields["##"] = String(sheets.length);
    s.items.push(...(frame(border, s.page as never, fill(s), s.pageNumber === "1", s.problems) as never[]));
    if (board) linkNets(s, board, symbols);
    else finish(s);
  }
  for (const doc of board ? [board, ...sheets] : sheets) for (const p of new Set(doc.problems)) if (!problems.includes(`${doc.name}: ${p}`)) problems.push(`${doc.name}: ${p}`);
  if (!board && !sheets.length && !problems.length) problems.push(`There is no board or schematic next to ${leaf(path)}.`);
  return { name, board, sheets, problems, rules };
}
