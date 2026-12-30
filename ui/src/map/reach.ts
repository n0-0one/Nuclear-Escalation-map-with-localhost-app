// Weapon reach is drawn as one outline per side, however many circles overlap.
// The outline is worked out once in map coordinates, so it only has to be
// calculated again when a site is destroyed or moves, not when the map does.

export interface Circle { x: number; z: number; r: number }
/** Part of a circle, from one angle to another (radians, anticlockwise from east). */
export type Arc = [number, number];

const TURN = Math.PI * 2;

/** For each circle, the arcs that lie outside every other circle. */
export function outline(circles: Circle[]): Arc[][] {
  return circles.map((a, i) => {
    const covered: Arc[] = [];
    for (let j = 0; j < circles.length; j++) {
      if (j === i) continue;
      const b = circles[j];
      const dx = b.x - a.x, dz = b.z - a.z, d = Math.hypot(dx, dz);
      if (d >= a.r + b.r) continue;
      if (d <= b.r - a.r + 1e-6) {
        // all of it is inside the other one; of two equal circles the first is kept
        if (a.r < b.r - 1e-6 || j < i) return [];
        continue;
      }
      if (d <= a.r - b.r) continue;
      const middle = Math.atan2(dz, dx);
      const half = Math.acos(Math.min(1, Math.max(-1, (a.r * a.r + d * d - b.r * b.r) / (2 * a.r * d))));
      const from = (((middle - half) % TURN) + TURN) % TURN, to = from + half * 2;
      if (to <= TURN) covered.push([from, to]);
      else covered.push([from, TURN], [0, to - TURN]);
    }
    if (!covered.length) return [[0, TURN]];
    covered.sort((p, q) => p[0] - q[0]);
    const free: Arc[] = [];
    let end = 0;
    for (const [from, to] of covered) {
      if (from > end + 1e-9) free.push([end, from]);
      end = Math.max(end, to);
    }
    if (end < TURN - 1e-9) free.push([end, TURN]);
    // an arc that runs through east was cut in two there: join it again
    if (free.length > 1 && free[0][0] === 0 && free[free.length - 1][1] === TURN) {
      const last = free.pop()!;
      free[0] = [last[0], TURN + free[0][1]];
    }
    return free;
  });
}
