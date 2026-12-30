// The slow breath of light under an alert. These are plain page elements with a
// CSS animation, which the browser runs on its own: the map is not redrawn for it.

export interface Glow { x: number; y: number; /** Radius in window pixels. */ r: number; tone: "amber" | "red"; strong: boolean }

/** Shows exactly these glows, reusing the elements that are already there. */
export function placeGlows(host: HTMLElement, glows: Glow[]) {
  while (host.childElementCount > glows.length) host.lastElementChild!.remove();
  while (host.childElementCount < glows.length) {
    const outer = document.createElement("div");
    outer.append(document.createElement("i"));
    host.append(outer);
  }
  glows.forEach((glow, i) => {
    const element = host.children[i] as HTMLElement;
    element.className = `glow ${glow.tone} ${glow.strong ? "strong" : ""}`;
    // big on screen = fainter, so a close-up is not drowned in colour
    element.style.opacity = String(Math.min(1, 70 / glow.r));
    // the element is 200 px wide and reaches 1.6 times as far as the ring
    element.style.transform = `translate(${glow.x}px, ${glow.y}px) scale(${(glow.r * 1.6) / 100})`;
  });
}
