// A drawing in the window: pan, zoom and click.
import type { Theme } from "./colours.ts";
import { Scene, type View } from "./scene.ts";
import type { Box, Doc, Point, Selection } from "./types.ts";

export interface Look {
  hidden: ReadonlySet<string>;
  selection: Selection | null;
  theme: Theme;
}

/** The picture that was drawn last is larger than the window, so that moving mostly means shifting it. */
const MARGIN = 1.5;
/** Pixels that the pointer may move in a click. */
const STILL = 4;

export class Pane {
  doc: Doc | null = null;
  /** Its scale is in points of the screen for each millimetre. */
  view: View = { x: 0, y: 0, scale: 1, flipped: false };
  onClick: (at: Point, tolerance: number, double: boolean) => void = () => {};
  onMove: (at: Point | null) => void = () => {};

  private canvas: HTMLCanvasElement;
  private scene: Scene | null = null;
  /** Those that were shown before, as long as their documents are open: a large board takes half a second to put together. */
  private scenes = new WeakMap<Doc, Scene>();
  private look: Look = { hidden: new Set(), selection: null, theme: "dark" };
  private picture = document.createElement("canvas");
  private pictureOf: { view: View; look: Look; scene: Scene; pixel: number } | null = null;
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
    this.scene = doc && (this.scenes.get(doc) ?? this.make(doc));
    this.doc = doc;
    if (!keep) this.fit();
    this.draw();
  }

  private make(doc: Doc): Scene {
    const scene = new Scene(doc, () => {
      this.pictureOf = null;
      this.draw();
    });
    this.scenes.set(doc, scene);
    return scene;
  }

  set(look: Look): void {
    this.look = look;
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
      of && !(sharp && Math.abs(zoomed - 1) > 1e-9) && of.scene === scene && of.look === look && of.pixel === pixel && of.view.flipped === view.flipped &&
      zoomed > 0.6 && zoomed < 1.8 && covered(of.view, picture.width, width, of.view.x, view.x) && covered(of.view, picture.height, height, of.view.y, view.y);
    if (!usable) {
      const w = Math.round(width * MARGIN), h = Math.round(height * MARGIN);
      if (picture.width !== w || picture.height !== h) {
        picture.width = w;
        picture.height = h;
      }
      scene.paint(picture.getContext("2d")!, w, h, pixel, view, look.hidden, look.selection, look.theme);
      of = this.pictureOf = { view, look, scene, pixel };
    }
    const scale = view.scale / of!.view.scale, across = view.flipped ? -view.scale : view.scale;
    const w = picture.width * scale, h = picture.height * scale;
    ctx.drawImage(picture, Math.round((width - w) / 2 - (view.x - of!.view.x) * across), Math.round((height - h) / 2 - (view.y - of!.view.y) * view.scale), w, h);
    clearTimeout(this.sharpen);
    if (Math.abs(scale - 1) > 1e-9) this.sharpen = window.setTimeout(() => this.paint(true), 120);
  }

  /** From a place in the window to one in the drawing. */
  private place(e: { clientX: number; clientY: number }): Point {
    const box = this.canvas.getBoundingClientRect(), { x, y, scale, flipped } = this.view;
    return [x + ((e.clientX - box.left - box.width / 2) / scale) * (flipped ? -1 : 1), y + (e.clientY - box.top - box.height / 2) / scale];
  }

  private pan(right: number, down: number): void {
    const { scale, flipped } = this.view;
    this.fitted = false;
    this.move({ ...this.view, x: this.view.x + (flipped ? -right : right) / scale, y: this.view.y + down / scale });
  }

  private listen(): void {
    const { canvas } = this;
    let from: { x: number; y: number } | null = null, moved = false;
    canvas.addEventListener("pointerdown", (e) => {
      if (e.button > 1) return;
      from = { x: e.clientX, y: e.clientY };
      moved = false;
      canvas.setPointerCapture(e.pointerId);
    });
    canvas.addEventListener("pointermove", (e) => {
      if (this.doc) this.onMove(this.place(e));
      if (!from || (!moved && Math.hypot(e.clientX - from.x, e.clientY - from.y) < STILL)) return;
      moved = true;
      canvas.classList.add("moving");
      this.pan(from.x - e.clientX, from.y - e.clientY);
      from = { x: e.clientX, y: e.clientY };
    });
    const end = (e: PointerEvent) => {
      if (from && !moved && e.type === "pointerup" && e.button === 0 && this.doc) this.onClick(this.place(e), STILL / this.view.scale, false);
      from = null;
      canvas.classList.remove("moving");
    };
    canvas.addEventListener("pointerup", end);
    canvas.addEventListener("pointercancel", end);
    canvas.addEventListener("pointerleave", () => this.onMove(null));
    canvas.addEventListener("dblclick", (e) => this.doc && this.onClick(this.place(e), STILL / this.view.scale, true));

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
