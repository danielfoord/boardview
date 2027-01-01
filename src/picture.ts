// Pictures that are stored in the files. Only what is in the file itself is shown: nothing is fetched.
import type { Picture } from "./types.ts";

/** Larger ones aren't shown: a small file can hold a picture that fills the memory. */
const MOST_BYTES = 32 * 1024 * 1024;
const MOST_PIXELS = 40_000_000;

/** The size of a picture in the file, and what it says about its resolution. */
function look(b: Uint8Array): Omit<Picture, "bytes"> | null {
  const view = new DataView(b.buffer, b.byteOffset, b.byteLength);
  if (b.length > 33 && view.getUint32(0) === 0x89504e47 && view.getUint32(4) === 0x0d0a1a0a) {
    let ppi = 300;
    // The parts of a PNG: their length, name, contents and a checksum. The resolution comes before the picture.
    for (let at = 8; at + 12 <= b.length; at += 12 + view.getUint32(at)) {
      const name = view.getUint32(at + 4);
      if (name === 0x49444154) break; // IDAT
      if (name !== 0x70485973 || at + 17 > b.length || b[at + 16] !== 1) continue; // pHYs, for each metre
      const cm = Math.floor(view.getUint32(at + 8) / 100);
      if (cm > 1) ppi = Math.round(cm * 2.54);
    }
    return { type: "image/png", width: view.getUint32(16), height: view.getUint32(20), ppi };
  }
  if (b.length > 4 && b[0] === 0xff && b[1] === 0xd8) {
    let ppi = 300;
    for (let at = 2; at + 9 < b.length && b[at] === 0xff; at += 2 + view.getUint16(at + 2)) {
      const mark = b[at + 1]!;
      if (mark === 0xe0 && at + 14 < b.length && view.getUint32(at + 4) === 0x4a464946) {
        const across = view.getUint16(at + 12);
        // For each centimetre, or for each inch. KiCad takes it for inches too where the file doesn't say.
        if (across > 1) ppi = b[at + 11] === 2 ? Math.round(across * 2.54) : across;
      }
      // The start of the picture, of whatever kind. C4, C8 and CC are tables.
      if (mark >= 0xc0 && mark <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(mark)) return { type: "image/jpeg", width: view.getUint16(at + 7), height: view.getUint16(at + 5), ppi };
    }
  }
  // GIF87a or GIF89a. It says nothing of its resolution.
  if (b.length > 13 && view.getUint32(0) === 0x47494638 && b[5] === 0x61) return { type: "image/gif", width: view.getUint16(6, true), height: view.getUint16(8, true), ppi: 300 };
  return null;
}

/** From the text in the file: base64, or pairs of digits in older ones. Fails with a reason to tell. */
export function readPicture(data: string[], hex = false): Picture {
  const text = data.join("").replace(/\s+/g, "");
  if (text.length > MOST_BYTES * (hex ? 2 : 4 / 3)) throw new Error("a picture is too large to show");
  let bytes: Uint8Array<ArrayBuffer>;
  try {
    bytes = hex ? Uint8Array.from(text.match(/../g) ?? [], (h) => parseInt(h, 16)) : Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
  } catch {
    throw new Error("a picture is damaged");
  }
  const seen = look(bytes);
  if (!seen?.width || !seen.height) throw new Error("a picture is not PNG, JPEG or GIF, or damaged");
  if (seen.width * seen.height > MOST_PIXELS) throw new Error("a picture is too large to show");
  return { bytes, ...seen };
}

const ready = new WeakMap<Picture, ImageBitmap | null>();
/** The picture to draw, once it is there. The first time it is asked for, it is unpacked, and `then` says when. */
export function unpacked(picture: Picture, then: () => void): ImageBitmap | null {
  const bitmap = ready.get(picture);
  if (bitmap !== undefined) return bitmap;
  ready.set(picture, null);
  createImageBitmap(new Blob([picture.bytes], { type: picture.type })).then(
    (made) => {
      ready.set(picture, made);
      then();
    },
    () => {}, // damaged: its place stays empty
  );
  return null;
}
