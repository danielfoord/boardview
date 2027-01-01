// What the reading code of KiViewer gives, as far as the app uses it. Lengths are in millimetres.
export type Point = [number, number];

export interface Box {
  /** The middle. */
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A picture that is stored in the file. */
export interface Picture {
  bytes: Uint8Array<ArrayBuffer>;
  type: "image/png" | "image/jpeg" | "image/gif";
  width: number;
  height: number;
  /** Pixels for each inch. */
  ppi: number;
}

/** What is directly inside a file, such as a footprint, a track or a wire, and what is drawn of it. */
export interface Piece {
  /** KiCad's own. Without one it goes by its place in the file. */
  id: string;
  /** KiCad's name for it: "footprint", "segment", "wire". */
  kind: string;
  /** By itself, or with its group. */
  locked: boolean;
  /** Where KiCad says it is, and how far it is turned, in degrees against the clock. */
  at?: Point;
  angle?: number;
  /** Of a symbol. The angle is then counted with the clock. */
  mirrored?: boolean;
  items: Item[];
  /** Of a part its reference. */
  ref?: string;
  /** The ids of all that are in the same group. */
  group?: string[];
}

export interface Item {
  /** None for the border of the sheet. */
  from?: Piece;
  layer: string;
  x: number;
  y: number;
  /** A line or an area. */
  points?: Point[];
  /** A curve, of which the points between the ends aren't corners, and what it goes around. */
  smooth?: boolean;
  centre?: Point;
  /** On a sheet, where a wire joins it. */
  joint?: Point;
  width?: number;
  fill?: boolean;
  /** Filled, without an outline. */
  solid?: boolean;
  /** The inside of a symbol. */
  body?: boolean;
  dash?: number[];
  ink?: string;
  zone?: boolean;
  track?: boolean;
  busEntry?: boolean;
  noConnect?: boolean;
  dim?: boolean;
  /** A part's reference, and whether this is the text that says it. */
  ref?: string;
  reference?: boolean;
  net?: string;
  /** A picture around x, y. */
  picture?: Picture;
  wide?: number;
  high?: number;
  /** Text. Its height, and its width if that is another. */
  str?: string;
  size?: number;
  pen?: number;
  angle?: number;
  mirror?: boolean;
  italic?: boolean;
  align?: string;
  valign?: string;
  /** Longer lines go on in the next one. */
  room?: number;
  knockout?: boolean;
  /** A pad or via. Its hole is at x, y, and its copper `shift` away from there. */
  num?: string;
  w?: number;
  h?: number;
  shift?: Point;
  round?: boolean;
  radius?: number;
  /** The copper of a pad that is not a rectangle or a circle, around x, y. */
  shapes?: Point[][];
  hole?: number;
  slot?: number;
  npth?: boolean;
  /** The copper layer of a pad that is on one side only, or that has another shape on each. */
  side?: string;
}

export interface Part extends Box {
  ref: string;
  value?: string;
  footprint?: string;
  /** Where it is in the schematic: the ids of the sheets and the symbol. */
  symbolId?: string;
  /** Its own id in its file. A sheet that is used twice has two parts with the same one. */
  uuid?: string;
  /** Of one on a sheet: its symbol with the library, which unit it is, and all that the symbol has with what it calls them. */
  symbol?: string;
  unit?: number;
  units?: [unit: number, name: string][];
  pads: Item[];
  properties: [name: string, value: string][];
  side: string;
}

/** A sheet as it is drawn on the one above it. Here x and y are the top left corner. */
export interface Block {
  x: number;
  y: number;
  w: number;
  h: number;
  uuid: string;
  file: string;
  title: string;
  page?: string;
  /** The `path` of the document that it opens. */
  target?: string;
}

export interface Doc {
  name: string;
  /** Where it is. A sheet that is used twice is two documents with the same file. */
  file: string;
  schematic: boolean;
  /** Of a board its file, and of a sheet the ids of the sheets down to it. */
  path: string;
  title: string;
  /** Of a board only as long as there is nothing on it. */
  page: { w: number; h: number } | null;
  pageNumber: string;
  depth: number;
  items: Item[];
  /** By their ids, in the order of the file. */
  pieces: Map<string, Piece>;
  parts: Part[];
  blocks?: Block[];
  box: Box;
  layers: string[];
  copper: string[];
  nets: string[];
  /** Names that the user gave to layers. */
  names?: Record<string, string>;
  /** Where the grid of a board begins. */
  grid?: Point;
  /** A part of a library by itself. A footprint has board all around it. */
  alone?: boolean;
  /** What could not be shown. */
  problems: string[];
  /** A board has the same one after an edit. Pieces that the edit didn't touch are the same objects then. */
  origin?: object;
}

/** A part by its reference, a net by its name, or any other piece by its id. */
export interface Selected {
  type: "ref" | "net" | "item";
  key: string;
  /** Of a part the one symbol or footprint that was clicked. Others of the same part are not meant. */
  id?: string;
}
export type Selection = readonly Selected[];
