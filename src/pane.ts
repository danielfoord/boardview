// A drawing in the window: pan and zoom. What else the pointer does is the tool's.
import { type Look, Scene, type Stale, type View } from "./scene.ts";
import type { Box, Doc, Piece, Point } from "./types.ts";

/** Where the pointer is in a drawing, and what is held down with it. */
export interface Pointer {
  at: Point;
  /** How far beside a thing still counts as on it. */
  tolerance: number;
  /** From how far it is drawn to a pad, a pin or an end. */
  reach: number;
  shift: boolean;
  /** ⌘ or Ctrl. */
  free: boolean;
}

/** What a drag does from where it began. */
export interface Drag {
  move: (p: Pointer) => void;
  end: (p: Pointer) => void;
  cancel: () => void;
}

/** What the pointer does in a drawing. */
export interface Tool {
  click: (p: Pointer, double: boolean) => void;
  hover?: (p: Pointer | null) => void;
  /** Null if the drawing is to move instead. */
  drag?: (from: Pointer) => Drag | null;
  /** Goes back by one step. Whether there was one. */
  cancel?: () => boolean;
  /** Draws over the drawing, in millimetres. `pixel` is how long a point of the screen is. */
  paint?: (ctx: CanvasRenderingContext2D, pixel: number) => void;
}

/** The picture that was drawn last is larger than the window, so that moving mostly means shifting it. */
const MARGIN = 1.5;
/** Pixels that the pointer may move in a click. */
const STILL = 4;
const REACH = 10;

export class Pane {
  doc: Doc | null = null;
  /** Its scale is in points of the screen for each millimetre. */
  view: View = { x: 0, y: 0, scale: 1, flipped: false };
  tool: Tool = { click: () => {} };
  /** Where the pointer is, if it is over the drawing. */
  over: Pointer | null = null;
  /** The drawing moves with the pointer, whatever the tool is. */
  static hand = false;

  private canvas: HTMLCanvasElement;
  private scene: Scene | null = null;
  /** Those that were shown before, as long as their documents are open: a large board takes half a second to put together. */
  private scenes = new WeakMap<object, Scene>();
  private look: Look = { hidden: new Set(), selection: [], dim: true, theme: "dark", grid: null };
  private stopDrag: () => boolean = () => false;
  private picture = document.createElement("canvas");
  private pictureOf: { view: View; scene: Scene; pixel: number } | null = null;
  /** Where the picture is no longer right. */
  private stale: Stale = null;
  /** The whole drawing is shown, also after the window changes its size. */
  private fitted = true;
  private frame = 0;
  private sharpen = 0;

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    new ResizeObserver(() => {
      if (this.fitted) this.fit();
      this.draw();
    }).observe(canvas);
    this.listen();
  }

  /** With `keep`, the view stays as it is: for a file that was saved again. */
  show(doc: Doc | null, keep = false): void {
    const before = this.scene, scene = (this.scene = doc && (this.scenes.get(doc.origin ?? doc) ?? this.make(doc)));
    if (scene !== before) this.stale = null;
    if (doc && scene && scene.doc !== doc) this.spoil(scene.become(doc));
    this.doc = doc;
    if (!keep) this.fit();
    this.draw();
  }

  private make(doc: Doc): Scene {
    const scene = new Scene(doc, () => {
      this.stale = null;
      this.draw();
    });
    this.scenes.set(doc.origin ?? doc, scene);
    return scene;
  }

  private spoil(where: Stale): void {
    this.stale = this.stale && where && [...this.stale, ...where];
  }

  /** Takes things out of the picture while they are somewhere else. */
  take(pieces: ReadonlySet<Piece>): void {
    if (this.scene) this.spoil(this.scene.take(pieces));
    this.draw();
  }

  set(look: Look): void {
    const where = this.scene ? this.scene.between(this.look, look) : null;
    this.look = look;
    this.spoil(where);
    this.draw();
  }

  flip(flipped: boolean): void {
    this.view = { ...this.view, flipped };
    this.draw();
  }

  get isFitted(): boolean {
    return this.fitted;
  }

  restore(view: View): void {
    this.fitted = false;
    this.move({ ...view, flipped: this.view.flipped });
  }

  private get fitScale(): number {
    const { clientWidth: w, clientHeight: h } = this.canvas, box = this.doc?.box;
    return box && w && h ? Math.min(w / box.w, h / box.h) * 0.94 : 1;
  }

  fit(): void {
    if (!this.doc) return;
    const { x, y } = this.doc.box;
    this.move({ ...this.view, x, y, scale: this.fitScale });
    this.fitted = true;
  }

  zoom(by: number, at?: Point): void {
    const { x, y, scale } = this.view, least = this.fitScale / 4;
    const next = Math.max(least, Math.min(Math.max(400, least), scale * by)), [ax, ay] = at ?? [x, y];
    this.fitted = false;
    this.move({ ...this.view, x: ax + ((x - ax) * scale) / next, y: ay + ((y - ay) * scale) / next, scale: next });
  }

  /** Moves only as far as needed to have the box in view, and large enough to see. */
  reveal(box: Box): void {
    const { clientWidth: w, clientHeight: h } = this.canvas;
    if (!w || !h) return;
    let { x, y, scale } = this.view;
    const size = Math.max(box.w, box.h) * scale, room = 0.8 * Math.min(w / box.w, h / box.h);
    // A symbol has to be larger than a part on the board: there is text to read.
    const [least, good] = this.doc?.schematic ? [36, 110] : [16, 70];
    if (size < least) scale = Math.min(good / Math.max(box.w, box.h), 40, room);
    if (scale > room) scale = room;
    const [right, down] = [w / 2 / scale - box.w / 2 - 20 / scale, h / 2 / scale - box.h / 2 - 20 / scale];
    if (scale !== this.view.scale || Math.abs(box.x - x) > right || Math.abs(box.y - y) > down) [x, y] = [box.x, box.y];
    if (x === this.view.x && y === this.view.y && scale === this.view.scale) return;
    this.fitted = false;
    this.move({ ...this.view, x, y, scale });
  }

  private move(view: View): void {
    this.view = view;
    this.draw();
  }

  draw(): void {
    this.frame ||= requestAnimationFrame(() => {
      this.frame = 0;
      this.paint();
    });
  }

  private paint(sharp = false): void {
    const { canvas, scene, look } = this, pixel = devicePixelRatio || 1;
    const width = Math.round(canvas.clientWidth * pixel), height = Math.round(canvas.clientHeight * pixel);
    if (!width || !height) return;
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    const ctx = canvas.getContext("2d")!;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    if (!scene) return ctx.clearRect(0, 0, width, height);
    const view = { ...this.view, scale: this.view.scale * pixel };
    const { picture } = this;
    let of = this.pictureOf;
    const zoomed = of ? view.scale / of.view.scale : 0;
    const covered = (of_: View, size: number, shown: number, from: number, to: number) => Math.abs(from - to) * of_.scale + shown / zoomed / 2 <= size / 2;
    const usable =
      of && !(sharp && Math.abs(zoomed - 1) > 1e-9) && this.stale && of.scene === scene && of.pixel === pixel && of.view.flipped === view.flipped &&
      zoomed > 0.6 && zoomed < 1.8 && covered(of.view, picture.width, width, of.view.x, view.x) && covered(of.view, picture.height, height, of.view.y, view.y);
    if (!usable) {
      const w = Math.round(width * MARGIN), h = Math.round(height * MARGIN);
      if (picture.width !== w || picture.height !== h) {
        picture.width = w;
        picture.height = h;
      }
      scene.paint(picture.getContext("2d")!, w, h, pixel, view, look);
      of = this.pictureOf = { view, scene, pixel };
    } else if (this.stale!.length) scene.paint(picture.getContext("2d")!, picture.width, picture.height, pixel, of!.view, look, this.stale);
    this.stale = [];
    const scale = view.scale / of!.view.scale, across = view.flipped ? -view.scale : view.scale;
    const w = picture.width * scale, h = picture.height * scale;
    ctx.drawImage(picture, Math.round((width - w) / 2 - (view.x - of!.view.x) * across), Math.round((height - h) / 2 - (view.y - of!.view.y) * view.scale), w, h);
    if (this.tool.paint) {
      ctx.setTransform(across, 0, 0, view.scale, width / 2 - view.x * across, height / 2 - view.y * view.scale);
      this.tool.paint(ctx, pixel / view.scale);
    }
    clearTimeout(this.sharpen);
    if (Math.abs(scale - 1) > 1e-9) this.sharpen = window.setTimeout(() => this.paint(true), 120);
  }

  /** From a place in the window to one in the drawing. */
  private place(e: { clientX: number; clientY: number }): Point {
    const box = this.canvas.getBoundingClientRect(), { x, y, scale, flipped } = this.view;
    return [x + ((e.clientX - box.left - box.width / 2) / scale) * (flipped ? -1 : 1), y + (e.clientY - box.top - box.height / 2) / scale];
  }

  private pointer(e: PointerEvent | MouseEvent): Pointer {
    return { at: this.place(e), tolerance: this.tolerance, reach: REACH / this.view.scale, shift: e.shiftKey, free: e.metaKey || e.ctrlKey };
  }

  get tolerance(): number {
    return STILL / this.view.scale;
  }

  /** Ends a drag as if it hadn't begun. Whether there was one. */
  cancel(): boolean {
    return this.stopDrag();
  }

  /** Moves as far as needed to have a point in view. */
  follow([x, y]: Point): void {
    const { scale } = this.view, right = this.canvas.clientWidth / 2 / scale - 20 / scale, down = this.canvas.clientHeight / 2 / scale - 20 / scale;
    const to = (at: number, room: number, now: number) => (room > 0 ? Math.max(at - room, Math.min(at + room, now)) : at);
    const next = { ...this.view, x: to(x, right, this.view.x), y: to(y, down, this.view.y) };
    if (next.x === this.view.x && next.y === this.view.y) return;
    this.fitted = false;
    this.move(next);
  }

  private pan(right: number, down: number): void {
    const { scale, flipped } = this.view;
    this.fitted = false;
    this.move({ ...this.view, x: this.view.x + (flipped ? -right : right) / scale, y: this.view.y + down / scale });
  }

  private listen(): void {
    const { canvas } = this;
    let from: { x: number; y: number; start: Pointer; hand: boolean } | null = null, moved = false, drag: Drag | null = null;
    canvas.addEventListener("pointerdown", (e) => {
      if (e.button > 2 || from) return;
      from = { x: e.clientX, y: e.clientY, start: this.pointer(e), hand: e.button > 0 || Pane.hand || e.pointerType === "touch" };
      moved = false;
      canvas.setPointerCapture(e.pointerId);
    });
    canvas.addEventListener("pointermove", (e) => {
      if (!this.doc) return;
      const now = (this.over = this.pointer(e));
      if (!drag) this.tool.hover?.(now);
      if (!from || (!moved && Math.hypot(e.clientX - from.x, e.clientY - from.y) < STILL)) return;
      if (!moved) {
        moved = true;
        drag = from.hand ? null : (this.tool.drag?.(from.start) ?? null);
        canvas.classList.toggle("moving", !drag);
      }
      if (drag) return drag.move(now);
      this.pan(from.x - e.clientX, from.y - e.clientY);
      [from.x, from.y] = [e.clientX, e.clientY];
    });
    const end = (e: PointerEvent) => {
      const [was, dragged] = [from, drag];
      from = drag = null;
      canvas.classList.remove("moving");
      if (!was || !this.doc) return;
      if (dragged) dragged[e.type === "pointerup" ? "end" : "cancel"](this.pointer(e));
      else if (!moved && e.type === "pointerup" && e.button === 0 && !was.hand) this.tool.click(this.pointer(e), false);
    };
    this.stopDrag = () => {
      const dragged = drag;
      if (!dragged) return false;
      from = drag = null;
      dragged.cancel();
      return true;
    };
    canvas.addEventListener("pointerup", end);
    canvas.addEventListener("pointercancel", end);
    canvas.addEventListener("pointerleave", () => {
      this.over = null;
      this.tool.hover?.(null);
    });
    canvas.addEventListener("dblclick", (e) => this.doc && e.button === 0 && this.tool.click(this.pointer(e), true));
    // The right button moves the drawing.
    canvas.addEventListener("contextmenu", (e) => e.preventDefault());

    // Two fingers pan and a pinch zooms. The wheel of a mouse zooms: it turns in steps of 120, and fingers start slowly.
    let last = 0, wheel = false;
    canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      if (e.timeStamp - last > 200) {
        const step = (e as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY ?? 0;
        wheel = e.deltaX === 0 && step !== 0 && step % 120 === 0;
      }
      last = e.timeStamp;
      const unit = e.deltaMode === 1 ? 16 : 1;
      if (e.ctrlKey || e.metaKey) this.zoom(Math.exp(-e.deltaY * unit * 0.01), this.place(e));
      else if (wheel) this.zoom(Math.exp(-Math.sign(e.deltaY) * Math.min(Math.abs(e.deltaY * unit), 60) * 0.004), this.place(e));
      else this.pan(e.deltaX * unit, e.deltaY * unit);
    }, { passive: false });
    // The app's window on macOS tells of a pinch in its own way.
    let before = 1;
    canvas.addEventListener("gesturestart", (e) => {
      e.preventDefault();
      before = 1;
    });
    canvas.addEventListener("gesturechange", (e) => {
      e.preventDefault();
      const g = e as Event & { scale: number; clientX: number; clientY: number };
      this.zoom(g.scale / before, this.place(g));
      before = g.scale;
    });
  }
}
