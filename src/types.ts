// What the reading code of KiViewer gives, as far as the app uses it. Lengths are in millimetres.
export type Point = [number, number];

export interface Box {
  /** The middle. */
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Item {
  layer: string;
  x: number;
  y: number;
  /** A line or an area. */
  points?: Point[];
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
  /** Text. */
  str?: string;
  size?: number;
  pen?: number;
  angle?: number;
  mirror?: boolean;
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
  /** The copper layer of a pad that is on one side only. */
  side?: string;
}

export interface Part extends Box {
  ref: string;
  value?: string;
  footprint?: string;
  /** Where it is in the schematic: the ids of the sheets and the symbol. */
  symbolId?: string;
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
  schematic: boolean;
  /** Of a board its file, and of a sheet the ids of the sheets down to it. */
  path: string;
  title: string;
  page: { w: number; h: number } | null;
  pageNumber: string;
  depth: number;
  items: Item[];
  parts: Part[];
  blocks?: Block[];
  box: Box;
  layers: string[];
  copper: string[];
  nets: string[];
  /** Names that the user gave to layers. */
  names?: Record<string, string>;
}

export type Selection = { type: "ref" | "net" | "sheet"; key: string; /** Found together with it, for a link that names more than one. */ also?: Selection[] };
