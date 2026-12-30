// The game's map picture. It sits in the page as a few canvases of different
// size and is moved and scaled by the graphics card, so dragging and zooming
// never has to redraw it.

import { shortOfMemory } from "../health";
import { packUrl } from "../transport";
import type { Level } from "../types";

export interface Picture { id: string; src: string; /** The file itself, to make the copies again. */ file: Blob; /** Width of the file in pixels; the biggest copy may be smaller. */ size: number; copies: HTMLCanvasElement[] }

export const pictureSource = (l: Level) => l.image_url ?? l.image ?? "";

/** Gamma exponent of the map picture: 1 in the middle of the slider, i.e. the game's own picture. */
export const gammaOf = (light: number) => 1 + (0.5 - light) * 0.8;
/** CSS filter for the slider's position: none in the middle, the picture exactly as the game draws it. */
export const toneOf = (light: number) => (Math.abs(light - 0.5) < 0.01 ? "" : `url(#ntl-map-tone) brightness(${(1 + (light - 0.5) * 0.5).toFixed(3)})`);

function toCanvas(bitmap: ImageBitmap): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  canvas.getContext("bitmaprenderer")!.transferFromImageBitmap(bitmap);
  return canvas;
}

/**
 * Loads the picture and smaller copies of it for zoomed-out views. Decoding
 * happens off the main thread. `before`: the same picture, when its copies were
 * lost with the graphics.
 */
export async function loadPicture(l: Level, before?: Picture | null): Promise<Picture | null> {
  const src = pictureSource(l);
  if (!src) return null;
  const file = before?.src === src ? before.file : await (await fetch(l.image_url ?? packUrl(`levels/${src}`))).blob();
  const full = await createImageBitmap(file);
  const size = full.width;
  const copies: HTMLCanvasElement[] = [];
  if (size > 2048 && shortOfMemory()) full.close(); // the biggest copy takes more room than all others together
  else copies.push(toCanvas(full));
  for (let half = size >> 1; copies.length < 3 && half >= 512; half >>= 1) {
    copies.push(toCanvas(await createImageBitmap(file, { resizeWidth: half, resizeHeight: half, resizeQuality: "high" })));
  }
  return { id: l.id, src, file, size, copies };
}

/** One small copy of the picture, for the mini map. */
export async function loadSmallPicture(l: Level, width: number): Promise<ImageBitmap | null> {
  const src = pictureSource(l);
  if (!src) return null;
  const file = await (await fetch(l.image_url ?? packUrl(`levels/${src}`))).blob();
  return createImageBitmap(file, { resizeWidth: width, resizeHeight: width, resizeQuality: "high" });
}

/**
 * Puts the picture where the map is now (window pixels) and shows the copy that
 * fits this zoom best: never shrunk to less than half, so fine lines stay clean.
 */
export function placePicture(picture: Picture, left: number, top: number, width: number, dpr: number) {
  let best = 0;
  while (best + 1 < picture.copies.length && (width * dpr) / picture.copies[best].width < 0.5) best++;
  picture.copies.forEach((canvas, i) => {
    canvas.style.visibility = i === best ? "visible" : "hidden";
    if (i === best) canvas.style.transform = `translate(${left}px, ${top}px) scale(${width / canvas.width})`;
  });
}
