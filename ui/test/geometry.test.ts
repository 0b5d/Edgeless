import test from 'node:test'; import assert from 'node:assert/strict';
import * as g from '../src/zones/geometry.ts';
const S = { w: 5120, h: 1440 };
const cine = [{ x: 0, y: 0, w: 840, h: 1440 }, { x: 840, y: 0, w: 3440, h: 1440 }, { x: 4280, y: 0, w: 840, h: 1440 }];
const stack = [{ x: 0, y: 0, w: 3440, h: 1440 }, { x: 3440, y: 0, w: 1680, h: 720 }, { x: 3440, y: 720, w: 1680, h: 720 }];
const four = [{ x: 0, y: 0, w: 2560, h: 720 }, { x: 2560, y: 0, w: 2560, h: 720 }, { x: 0, y: 720, w: 2560, h: 720 }, { x: 2560, y: 720, w: 2560, h: 720 }];
const full = (r: g.Rect[]) => r.reduce((a, b) => a + g.area(b), 0) === S.w * S.h;
test('a divider takes both sides along', () => { const r = g.slide(cine, 1, 'l', 1000, S, true); assert.deepEqual([r[0].w, r[1].x, r[1].w, r[2].x], [1000, 1000, 3280, 4280]); assert(full(r)); });
test('also when several zones share it', () => { for (const [i, s] of [[0, 'r'], [1, 'l'], [2, 'l']] as const) { const r = g.slide(stack, i, s, 3000, S, true); assert(full(r)); assert.deepEqual(r.map((x) => x.x), [0, 3000, 3000]); } });
test('but not across a crossing', () => { const r = g.slide(four, 0, 'r', 3000, S, true); assert.deepEqual([r[0].w, r[1].x, r[2].w, r[3].x], [3000, 3000, 2560, 2560]); });
test('alone with Alt', () => { const r = g.slide(cine, 1, 'l', 1000, S, false); assert.deepEqual([r[0].w, r[1].x], [840, 1000]); });
test('stops before a neighbor is gone', () => { assert.equal(g.slide(cine, 1, 'l', -500, S, true)[0].w, g.LEAST); assert.equal(g.slide(cine, 1, 'l', 99999, S, true)[1].w, g.LEAST); assert.equal(g.slide(cine, 0, 'l', -40, S, true)[0].x, 0); });
test('thirds stay exact', () => {
  const z = [0, 1, 2].map((i) => ({ x: i / 3, y: 0, w: 1 / 3, h: 1 })), p = g.plain(z, S), r = g.slide(p, 0, 'r', 1500, S, true), q = g.parts(z, [0, 1, 2], r, S);
  assert.equal(q[2].x, z[2].x); assert(Math.abs(q[1].x + q[1].w - 2 / 3) < 1e-12); assert.deepEqual(g.plain(q, S), r);
  assert.deepEqual(g.parts(z, [0, 1, 2], p, S).map((a) => a.x), z.map((a) => a.x));
});
test('shapes: neighbors fill up', () => {
  let r = g.shaped(cine, 1, 16 / 9, S); assert.deepEqual(r[1], { x: 1280, y: 0, w: 2560, h: 1440 }); assert(full(r));
  r = g.shaped(cine, 0, 4 / 3, S); assert.deepEqual(r[0], { x: 0, y: 0, w: 1920, h: 1440 }); assert(full(r));
  r = g.shaped(cine, 1, 43 / 18, S); assert.deepEqual(r, cine);
  r = g.shaped([{ x: 100, y: 100, w: 500, h: 900 }], 0, 16 / 9, S); assert.deepEqual([r[0].w, r[0].h], [1600, 900]);
  const up = { w: 1440, h: 3440 }, two = [{ x: 0, y: 0, w: 1440, h: 1720 }, { x: 0, y: 1720, w: 1440, h: 1720 }]; r = g.shaped(two, 0, 16 / 9, up); assert.deepEqual([r[0].h, r[1].y, r[1].h], [810, 810, 2630]);
  r = g.shaped([{ x: 0, y: 0, w: 1440, h: 3440 }], 0, 16 / 9, up); assert.deepEqual([r[0].w, r[0].h], [1440, 810]);
});
test('pulling with the shape kept', () => { const a = { x: 100, y: 100, w: 1600, h: 900 }; const r = g.scaled(a, { r: true, b: true }, 2020, 1100, 16 / 9, S); assert.deepEqual(r, { x: 100, y: 100, w: 1920, h: 1080 }); const t = g.scaled(a, { l: true, t: true }, -9999, -9999, 16 / 9, S); assert.equal(g.right(t), 1700); assert.equal(g.bottom(t), 1000); assert(t.x >= 0 && t.y >= 0 && Math.abs(t.w / t.h - 16 / 9) < 0.01); });
test('split, merge, remove, add', () => {
  const s = g.split(cine, 1, false)!; assert.deepEqual(s.from, [0, 1, null, 2]); assert(full(s.rects)); assert.equal(s.rects[2].x, 2560);
  const d = g.split(s.rects, 0, true)!; assert(full(d.rects));
  const m = g.merge(s.rects, [2, 1])!; assert.deepEqual(m.rects, cine); assert.deepEqual(m.from, [0, 1, 3]); assert.deepEqual(m.pick, [1]);
  const o = g.merge(cine, [0, 2])!; assert.equal(o.rects.length, 1); assert.deepEqual(o.rects[0], { x: 0, y: 0, w: 5120, h: 1440 });
  assert.equal(g.remove([cine[0]], [0]), null); assert.deepEqual(g.remove(cine, [0])!.from, [1, 2]);
  let a = g.add([], S); for (let i = 0; i < 20; i++) { a = g.add(a.rects, S); for (const r of a.rects) assert(r.x >= 0 && r.y >= 0 && g.right(r) <= S.w && g.bottom(r) <= S.h); }
});
test('moving lines up', () => { const l = g.lines(cine, [], S); const a = { x: 900, y: 200, w: 800, h: 600 }; assert.equal(g.moved(a, -45, 0, l, 60, 10, S).x, 840); assert.equal(g.moved(a, 1263, 0, l, 60, 10, S).x, 2160); assert.equal(g.moved(a, 303, 0, l, 5, 10, S).x, 1200); assert.equal(g.moved(a, 99999, 0, l, 5, 10, S).x, 4320); });
test('spacing like the engine', () => { assert.deepEqual(g.spaced(cine, 10, 20, S), [{ x: 20, y: 20, w: 815, h: 1400 }, { x: 845, y: 20, w: 3430, h: 1400 }, { x: 4285, y: 20, w: 815, h: 1400 }]); });
test('names', () => { assert.equal(g.named({ w: 3440, h: 1440 }), '21:9'); assert.equal(g.named({ w: 2560, h: 1080 }), '21:9'); assert.equal(g.named({ w: 2560, h: 1440 }), '16:9'); assert.equal(g.named({ w: 5120, h: 1440 }), '32:9'); assert.equal(g.named({ w: 1000, h: 777 }), null); });
