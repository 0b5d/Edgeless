/** What the layout editor does to zones. Everything here is in whole pixels, counted from the corner of the screen. */
export type Rect = { x: number; y: number; w: number; h: number };
export type Zone = { x: number; y: number; w: number; h: number; lock?: [number, number] };
export type Side = 'l' | 't' | 'r' | 'b';
export type Edges = Partial<Record<Side, boolean>>;
export type Size = { w: number; h: number };

export const LEAST = 60;
/** Edges this close belong together. */
const MEET = 1;
const meets = (a: number, b: number) => Math.abs(a - b) <= MEET;
export const right = (r: Rect) => r.x + r.w;
export const bottom = (r: Rect) => r.y + r.h;
export const area = (r: Rect) => r.w * r.h;
export const overlap = (a: Rect, b: Rect) => Math.max(0, Math.min(right(a), right(b)) - Math.max(a.x, b.x)) * Math.max(0, Math.min(bottom(a), bottom(b)) - Math.max(a.y, b.y));
export const inside = (a: Rect, b: Rect) => a.x >= b.x - MEET && a.y >= b.y - MEET && right(a) <= right(b) + MEET && bottom(a) <= bottom(b) + MEET;
export const same = (a: Rect, b: Rect) => a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;
const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), Math.max(lo, hi));
const get = (r: Rect, s: Side) => (s === 'l' ? r.x : s === 't' ? r.y : s === 'r' ? right(r) : bottom(r));
/** Moves one side and leaves the opposite one where it is. */
const set = (r: Rect, s: Side, v: number): Rect => (s === 'l' ? { ...r, x: v, w: right(r) - v } : s === 't' ? { ...r, y: v, h: bottom(r) - v } : s === 'r' ? { ...r, w: v - r.x } : { ...r, h: v - r.y });

/** The zones in pixels. Edges are rounded, not sizes, so neighbors always meet. The same as `Layout::plain`. */
export const plain = (zones: Zone[], { w, h }: Size): Rect[] => zones.map((z) => {
  const x = Math.round(z.x * w), y = Math.round(z.y * h);
  return { x, y, w: Math.max(1, Math.round((z.x + z.w) * w) - x), h: Math.max(1, Math.round((z.y + z.h) * h) - y) };
});
/** With spacing. The same as `Layout::on`: only sides that touch something move in. */
export function spaced(all: Rect[], gap: number, rim: number, { w, h }: Size): Rect[] {
  if (gap <= 0 && rim <= 0) return all;
  const near = Math.floor(gap / 2), far = gap - near;
  return all.map((z, i) => {
    const beside = (f: (o: Rect) => boolean) => all.some((o, j) => j !== i && f(o));
    const rows = (o: Rect) => o.y < bottom(z) - MEET && z.y < bottom(o) - MEET, cols = (o: Rect) => o.x < right(z) - MEET && z.x < right(o) - MEET;
    const l = meets(z.x, 0) ? rim : beside((o) => meets(right(o), z.x) && rows(o)) ? far : 0, r = meets(right(z), w) ? rim : beside((o) => meets(o.x, right(z)) && rows(o)) ? near : 0;
    const t = meets(z.y, 0) ? rim : beside((o) => meets(bottom(o), z.y) && cols(o)) ? far : 0, b = meets(bottom(z), h) ? rim : beside((o) => meets(o.y, bottom(z)) && cols(o)) ? near : 0;
    return { x: z.x + l, y: z.y + t, w: Math.max(32, z.w - l - r), h: Math.max(32, z.h - t - b) };
  });
}
/** Back to parts of the screen. Sides that didn't move keep their exact value, so a third stays a third. */
export function parts(was: Zone[], from: (number | null)[], now: Rect[], size: Size): Zone[] {
  const old = plain(was, size);
  return now.map((r, i) => {
    const j = from[i], z = j === null ? null : was[j], o = j === null ? null : old[j];
    // A side that lies exactly on another zone's old side takes that value too.
    const at = (v: number, horizontal: boolean) => {
      const full = horizontal ? size.w : size.h;
      if (v <= 0) return 0;
      if (v >= full) return 1;
      const mine = z && o ? (horizontal ? [[o.x, z.x], [right(o), z.x + z.w]] : [[o.y, z.y], [bottom(o), z.y + z.h]]) : [];
      const others = was.flatMap((q, n) => (horizontal ? [[old[n].x, q.x], [right(old[n]), q.x + q.w]] : [[old[n].y, q.y], [bottom(old[n]), q.y + q.h]]));
      return [...mine, ...others].find(([p]) => p === v)?.[1] ?? v / full;
    };
    const x = at(r.x, true), y = at(r.y, false);
    return { x, y, w: at(right(r), true) - x, h: at(bottom(r), false) - y, ...(z?.lock ? { lock: z.lock } : {}) };
  });
}

const ACROSS: Record<Side, Side> = { l: 'r', r: 'l', t: 'b', b: 't' };
/** Every side that lies on the same line without a break, so a divider moves in one piece. The one that's asked for comes first. */
export function linked(all: Rect[], i: number, side: Side): [number, Side][] {
  const flat = side === 'l' || side === 'r', at = get(all[i], side), found: [number, Side][] = [[i, side]];
  const span = (r: Rect): [number, number] => (flat ? [r.y, bottom(r)] : [r.x, right(r)]);
  for (let n = 0; n < found.length; n++) {
    const [j, s] = found[n], [a, b] = span(all[j]);
    all.forEach((o, k) => {
      // Only zones on the other side of the line count as neighbors. Those on this side come along through them.
      const t = ACROSS[s];
      if (found.some(([q]) => q === k) || !meets(get(o, t), at)) return;
      const [c, d] = span(o);
      if (Math.min(b, d) - Math.max(a, c) > MEET) found.push([k, t]);
    });
  }
  return found;
}
/** Moves a side, and with `together` whatever shares it. Nobody gets smaller than the least size. */
export function slide(all: Rect[], i: number, side: Side, to: number, size: Size, together: boolean): Rect[] {
  const group = together ? linked(all, i, side) : [[i, side] as [number, Side]];
  let lo = 0, hi = side === 'l' || side === 'r' ? size.w : size.h;
  for (const [j, s] of group) { const o = get(all[j], ACROSS[s]); if (s === 'r' || s === 'b') lo = Math.max(lo, o + LEAST); else hi = Math.min(hi, o - LEAST); }
  if (lo > hi) return all;
  const v = Math.round(clamp(to, lo, hi)), next = all.slice();
  for (const [j, s] of group) next[j] = set(next[j], s, v);
  return next;
}
/** Does anyone share a side of this zone that isn't the edge of the screen? */
export const tiled = (all: Rect[], i: number) => (['l', 'r', 't', 'b'] as Side[]).some((s) => linked(all, i, s).length > 1);

/** A side or corner pulled to a spot while the shape stays the same. The other side stays put. */
export function scaled(a: Rect, g: Edges, x: number, y: number, shape: number, size: Size): Rect {
  const ax = g.l ? right(a) : g.r ? a.x : a.x + a.w / 2, ay = g.t ? bottom(a) : g.b ? a.y : a.y + a.h / 2;
  const across = g.l ? ax - x : g.r ? x - ax : 0, down = g.t ? ay - y : g.b ? y - ay : 0;
  const wide = g.l ? ax : g.r ? size.w - ax : 2 * Math.min(ax, size.w - ax), high = g.t ? ay : g.b ? size.h - ay : 2 * Math.min(ay, size.h - ay);
  // On a corner, whichever way it's pulled most decides.
  const aim = !(g.l || g.r) ? down * shape : !(g.t || g.b) ? across : Math.abs(across - a.w) > Math.abs(down * shape - a.w) ? across : down * shape;
  const width = Math.max(Math.min(aim, wide, high * shape), LEAST, LEAST * shape), w = Math.round(width), h = Math.round(width / shape);
  return { x: Math.round(g.l ? ax - w : g.r ? ax : ax - w / 2), y: Math.round(g.t ? ay - h : g.b ? ay : ay - h / 2), w, h };
}
/** Gives a zone a shape around its own middle. As tall as it is now if there's room, and in a row of zones the neighbors make room or fill up. */
export function shaped(all: Rect[], i: number, shape: number, size: Size): Rect[] {
  const a = all[i];
  let h = a.h, w = Math.round(h * shape);
  const row = linked(all, i, 'l').length > 1 || linked(all, i, 'r').length > 1, stack = linked(all, i, 't').length > 1 || linked(all, i, 'b').length > 1;
  // In a stack it's the width that's given.
  if ((stack && !row) || w > size.w) { w = Math.min(a.w, size.w); h = Math.round(w / shape); }
  if (h > size.h) { h = size.h; w = Math.round(h * shape); }
  let next = all;
  const cx = a.x + a.w / 2, cy = a.y + a.h / 2;
  const go = (lo: Side, hi: Side, len: number, mid: number, full: number) => {
    const wallLo = meets(get(a, lo), 0), wallHi = meets(get(a, hi), full);
    // Against one wall, only the free side moves.
    const from = wallLo && !wallHi ? 0 : wallHi && !wallLo ? full - len : clamp(Math.round(mid - len / 2), 0, full - len);
    if (from < get(next[i], hi)) { next = slide(next, i, lo, from, size, true); next = slide(next, i, hi, from + len, size, true); } else { next = slide(next, i, hi, from + len, size, true); next = slide(next, i, lo, from, size, true); }
  };
  if (w !== a.w) go('l', 'r', w, cx, size.w);
  if (h !== a.h) go('t', 'b', h, cy, size.h);
  const got = next[i];
  if (Math.abs(got.w - w) <= 1 && Math.abs(got.h - h) <= 1) return next;
  // The neighbors can't make that much room, so it just goes over them.
  const own = all.slice();
  own[i] = { x: clamp(Math.round(cx - w / 2), 0, size.w - w), y: clamp(Math.round(cy - h / 2), 0, size.h - h), w, h };
  return own;
}

/** Zones after a change, and which one each used to be (null for a new one). */
export type Change = { rects: Rect[]; from: (number | null)[]; pick: number[] };
const keep = (all: Rect[]) => all.map((_, i): number | null => i);
export const split = (all: Rect[], i: number, down: boolean): Change | null => {
  const a = all[i];
  if ((down ? a.h : a.w) < LEAST * 2) return null;
  const half = Math.round((down ? a.h : a.w) / 2);
  const one = down ? { ...a, h: half } : { ...a, w: half }, two = down ? { ...a, y: a.y + half, h: a.h - half } : { ...a, x: a.x + half, w: a.w - half };
  return { rects: [...all.slice(0, i), one, two, ...all.slice(i + 1)], from: [...keep(all).slice(0, i + 1), null, ...keep(all).slice(i + 1)], pick: [i] };
};
/** One zone around all the chosen ones. Zones that end up completely underneath go too. */
export function merge(all: Rect[], chosen: number[]): Change | null {
  if (chosen.length < 2) return null;
  const c = chosen.map((i) => all[i]), x = Math.min(...c.map((r) => r.x)), y = Math.min(...c.map((r) => r.y));
  const box = { x, y, w: Math.max(...c.map(right)) - x, h: Math.max(...c.map(bottom)) - y }, first = Math.min(...chosen);
  const from = all.map((_, i) => i).filter((i) => i === first || (!chosen.includes(i) && !inside(all[i], box)));
  return { rects: from.map((i) => (i === first ? box : all[i])), from, pick: [from.indexOf(first)] };
}
export function remove(all: Rect[], chosen: number[]): Change | null {
  const from = all.map((_, i) => i).filter((i) => !chosen.includes(i));
  return from.length ? { rects: from.map((i) => all[i]), from, pick: [] } : null;
}
export function add(all: Rect[], size: Size, at?: Rect): Change {
  let r = at;
  if (!r) {
    const w = Math.round(Math.min(size.w * 0.4, (size.h * 0.7 * 16) / 9)), h = Math.round(Math.min(size.h * 0.7, (w * 9) / 16));
    r = { x: Math.round((size.w - w) / 2), y: Math.round((size.h - h) / 2), w, h };
    const step = Math.round(Math.min(size.w, size.h) * 0.04);
    for (let n = 0; n < 12 && all.some((o) => Math.abs(o.x - r!.x) < step && Math.abs(o.y - r!.y) < step); n++) r = { ...r, x: clamp(r.x + step, 0, size.w - w), y: clamp(r.y + step, 0, size.h - h) };
  }
  return { rects: [...all, r], from: [...keep(all), null], pick: [all.length] };
}

export type Dock = 'middle' | 'left' | 'right' | 'top' | 'bottom' | 'fill';
export function dock(r: Rect, to: Dock, { w, h }: Size): Rect {
  if (to === 'fill') return { x: 0, y: 0, w, h };
  const x = to === 'left' ? 0 : to === 'right' ? w - r.w : to === 'middle' ? Math.round((w - r.w) / 2) : r.x;
  const y = to === 'top' ? 0 : to === 'bottom' ? h - r.h : to === 'middle' ? Math.round((h - r.h) / 2) : r.y;
  return { ...r, x, y };
}

export type Lines = { x: number[]; y: number[] };
/** What a zone lines up with: the screen's edges and middle, and the sides and middles of other zones. */
export const lines = (all: Rect[], skip: number[], { w, h }: Size): Lines => {
  const o = all.filter((_, i) => !skip.includes(i));
  return { x: [0, w, w / 2, ...o.flatMap((r) => [r.x, right(r)])], y: [0, h, h / 2, ...o.flatMap((r) => [r.y, bottom(r)])] };
};
/** Pulls a value to the closest line within reach, or else to a round number. */
export const pull = (v: number, to: number[], reach: number, step = 1) => {
  let best = Math.round(v / step) * step, d = reach + 0.001;
  for (const t of to) if (Math.abs(t - v) < d) { d = Math.abs(t - v); best = t; }
  return Math.round(best);
};
/** Moves a zone, with whichever side or middle is closest to a line on that line. */
export function moved(a: Rect, dx: number, dy: number, l: Lines, reach: number, step: number, size: Size): Rect {
  const one = (at: number, len: number, to: number[], full: number) => {
    const tries = [at, at + len, at + len / 2].map((v) => { const p = pull(v, to, reach); return [to.some((t) => Math.round(t) === p) ? Math.abs(p - v) : Infinity, p - v]; }).sort((p, q) => p[0] - q[0]);
    return clamp(Math.round(tries[0][0] <= reach ? at + tries[0][1] : Math.round(at / step) * step), 0, full - len);
  };
  return { ...a, x: one(a.x + dx, a.w, l.x, size.w), y: one(a.y + dy, a.h, l.y, size.h) };
}

/** Shapes with a name. What's sold as 21:9 is really 43:18, 3440 by 1440. */
export const SHAPES: [string, [number, number]][] = [['32:9', [32, 9]], ['21:9', [43, 18]], ['16:9', [16, 9]], ['16:10', [16, 10]], ['4:3', [4, 3]], ['1:1', [1, 1]], ['9:16', [9, 16]]];
export const named = (r: Size) => SHAPES.find(([, [a, b]]) => Math.abs(r.w - (r.h * a) / b) <= 1.5 || Math.abs(r.h - (r.w * b) / a) <= 1)?.[0] ?? (r.w / r.h > 2.329 && r.w / r.h < 2.392 ? '21:9' : null);
