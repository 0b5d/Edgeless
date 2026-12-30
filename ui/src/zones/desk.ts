import { bottom, type Rect, right, type Size } from './geometry';
import type { Screen } from './model';

/** Widths under a screen and heights beside it, like on a drawing. Only where zones don't overlap along that side. */
export function lengths(all: Rect[], size: Size, down: boolean): { at: number; len: number }[] {
  const a = (r: Rect) => (down ? r.y : r.x), l = (r: Rect) => (down ? r.h : r.w), far = (r: Rect) => (down ? right(r) >= size.w - 1 : bottom(r) >= size.h - 1);
  const on = all.filter(far).sort((p, q) => a(p) - a(q));
  return on.every((r, i) => !i || a(r) >= a(on[i - 1]) + l(on[i - 1]) - 1) ? on.map((r) => ({ at: a(r), len: l(r) })) : [];
}

export type Placed = { s: Screen; x: number; y: number };
/** The screens as they stand on the desk, with some room between them for labels and measurements. */
export function arrange(screens: Screen[], width: number, height: number, only: string | null, together: boolean) {
  const list = only ? screens.filter((s) => s.id === only) : screens;
  const across = (a: Screen, b: Screen) => Math.min(right(a.full), right(b.full)) - Math.max(a.full.x, b.full.x) > 0, beside = (a: Screen, b: Screen) => Math.min(bottom(a.full), bottom(b.full)) - Math.max(a.full.y, b.full.y) > 0;
  /** How many screens stand before this one, one after the other. */
  const level = (s: Screen, before: (o: Screen, s: Screen) => boolean): number => Math.max(0, ...list.filter((o) => o !== s && before(o, s)).map((o) => 1 + level(o, before)));
  const cols = new Map(list.map((s) => [s.id, together ? 0 : level(s, (o, q) => right(o.full) <= q.full.x + 1 && beside(o, q))]));
  const rows = new Map(list.map((s) => [s.id, together ? 0 : level(s, (o, q) => bottom(o.full) <= q.full.y + 1 && across(o, q))]));
  const GX = 18, GY = 78, x0 = Math.min(...list.map((s) => s.full.x)), y0 = Math.min(...list.map((s) => s.full.y));
  const W = Math.max(...list.map((s) => right(s.full))) - x0, H = Math.max(...list.map((s) => bottom(s.full))) - y0, mc = Math.max(...cols.values()), mr = Math.max(...rows.values());
  const k = Math.max(0.02, Math.min((width - mc * GX) / W, (height - mr * GY) / H));
  const wide = W * k + mc * GX, high = H * k + mr * GY;
  return { k, wide, high, x0, y0, placed: list.map((s): Placed => ({ s, x: (s.full.x - x0) * k + cols.get(s.id)! * GX, y: (s.full.y - y0) * k + rows.get(s.id)! * GY })) };
}
