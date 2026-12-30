import { test } from "node:test";
import assert from "node:assert/strict";
import { outline, type Circle } from "../src/map/reach.ts";

const TURN = Math.PI * 2;
const length = (arcs: [number, number][]) => arcs.reduce((sum, [from, to]) => sum + to - from, 0);

test("a circle on its own is drawn whole", () => {
  assert.deepEqual(outline([{ x: 0, z: 0, r: 5 }, { x: 100, z: 0, r: 5 }]), [[[0, TURN]], [[0, TURN]]]);
});

test("a circle inside another one is not drawn, and of two equal ones exactly one is", () => {
  assert.deepEqual(outline([{ x: 0, z: 0, r: 10 }, { x: 1, z: 1, r: 2 }]), [[[0, TURN]], []]);
  assert.deepEqual(outline([{ x: 3, z: 3, r: 10 }, { x: 3, z: 3, r: 10 }]), [[[0, TURN]], []]);
});

test("two equal circles one radius apart each lose a third", () => {
  const [a, b] = outline([{ x: 0, z: 0, r: 1 }, { x: 1, z: 0, r: 1 }]);
  assert.ok(Math.abs(length(a) - (TURN * 2) / 3) < 1e-9);
  assert.ok(Math.abs(length(b) - (TURN * 2) / 3) < 1e-9);
  assert.equal(b.length, 1, "the arc through east is one piece");
});

test("random crowds: every drawn point is outside all other circles, every hidden one inside some", () => {
  let seed = 7;
  const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  for (let round = 0; round < 40; round++) {
    const circles: Circle[] = Array.from({ length: 25 }, () => ({ x: random() * 100, z: random() * 100, r: 3 + random() * 20 }));
    outline(circles).forEach((arcs, i) => {
      const a = circles[i];
      for (let step = 0; step < 90; step++) {
        const angle = (step / 90) * TURN;
        const x = a.x + Math.cos(angle) * a.r, z = a.z + Math.sin(angle) * a.r;
        const margin = Math.min(...circles.map((b, j) => (j === i ? Infinity : Math.hypot(b.x - x, b.z - z) - b.r)));
        if (Math.abs(margin) < 1e-6) continue;
        const drawn = arcs.some(([from, to]) => (angle >= from && angle <= to) || (angle + TURN >= from && angle + TURN <= to));
        assert.equal(drawn, margin > 0);
      }
    });
  }
});
