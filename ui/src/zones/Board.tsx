import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';
import { add, area, bottom, type Change, type Edges, LEAST, lines, linked, moved, plain, pull, type Rect, remove, right, same, scaled, type Side, type Size, slide, spaced, type Zone } from './geometry';

type Hit = { on: number; edges: Edges } | { on: number } | null;
const cursorOf = (g: Edges) => ((g.l && g.t) || (g.r && g.b) ? 'nwse-resize' : (g.r && g.t) || (g.l && g.b) ? 'nesw-resize' : g.l || g.r ? 'ew-resize' : 'ns-resize');
const px = (n: number) => `${n}px`;
/** `tag`: changes with the same one shortly after each other are undone together. */
export type Edit = (c: Change, tag?: string) => void;

/**
 * A screen with its zones, to push around. Used small on the drafting table and life-size on the screen itself.
 * `k`: how many pixels of this window one pixel of the screen takes.
 */
export function Board({ size, k, zones, gap, rim, pick, setPick, edit, inside, live, reach = 5 }: {
  size: Size; k: number; zones: Zone[]; gap: number; rim: number; pick: number[]; setPick: (p: number[]) => void; edit: Edit; inside: (i: number, r: Rect) => ComponentChildren; live?: (r: Rect[] | null) => void; reach?: number;
}) {
  const real = plain(zones, size);
  const [pulled, setPulled] = useState<{ rects: Rect[]; guides: { x: number[]; y: number[] }; fresh?: Rect } | null>(null);
  const [cursor, setCursor] = useState('default');
  const box = useRef<HTMLDivElement>(null);
  const rects = pulled?.rects ?? real, seen = spaced(rects, gap, rim, size);
  const one = pick.length === 1 ? pick[0] : -1;
  const show = (p: typeof pulled) => { setPulled(p); live?.(p ? (p.fresh ? [...p.rects, p.fresh] : p.rects) : null); };

  const point = (e: PointerEvent | MouseEvent) => { const b = box.current!.getBoundingClientRect(); return { x: (e.clientX - b.left) / k, y: (e.clientY - b.top) / k }; };
  /** What's at a spot: a side or corner of a zone, a zone, or nothing. */
  const hit = (p: { x: number; y: number }): Hit => {
    const edges = (r: Rect, d: number): Edges | null => {
      const near = d / k, dx = Math.min(near, r.w / 4), dy = Math.min(near, r.h / 4);
      if (p.x < r.x - near || p.x > right(r) + near || p.y < r.y - near || p.y > bottom(r) + near) return null;
      const g: Edges = {};
      if (p.x <= r.x + dx) g.l = true; else if (p.x >= right(r) - dx) g.r = true;
      if (p.y <= r.y + dy) g.t = true; else if (p.y >= bottom(r) - dy) g.b = true;
      return g.l || g.r || g.t || g.b ? g : null;
    };
    // The chosen one first, and with more reach, then small ones before the big ones they lie on.
    if (one >= 0 && rects[one]) { const g = edges(rects[one], 9); if (g) return { on: one, edges: g }; }
    const order = rects.map((_, i) => i).sort((a, b) => area(rects[a]) - area(rects[b]));
    const has = (r: Rect) => p.x >= r.x && p.x < right(r) && p.y >= r.y && p.y < bottom(r);
    const top = order.find((i) => has(rects[i]));
    if (top !== undefined) { const g = edges(rects[top], 6); return g ? { on: top, edges: g } : { on: top }; }
    for (const i of order) { const g = edges(rects[i], 6); if (g) return { on: i, edges: g }; }
    return null;
  };

  const down = (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const el = box.current!;
    el.dataset.mouse = ''; el.focus({ preventScroll: true });
    const p0 = point(e), h = hit(p0), g = h && 'edges' in h ? h.edges : null, all = real;
    if (h && !g && e.shiftKey) { setPick(pick.includes(h.on) ? pick.filter((i) => i !== h.on) : [...pick, h.on]); return; }
    if (h) { if (!(pick.length === 1 && pick[0] === h.on)) setPick([h.on]); } else setPick([]);
    el.setPointerCapture(e.pointerId);
    let any = false, last: PointerEvent = e, out: Rect[] | null = null, fresh: Rect | undefined;
    const move = (ev: PointerEvent, ctrl = ev.ctrlKey, alt = ev.altKey) => {
      last = ev;
      if (!any && Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < 4) return;
      any = true;
      const p = point(ev), pullBy = alt ? -1 : reach / k, step = alt || k > 0.3 ? 1 : 10;
      const guides = { x: [] as number[], y: [] as number[] };
      const note = (r: Rect, l: ReturnType<typeof lines>, s: Edges) => { if (alt) return; for (const v of [s.l && r.x, s.r && right(r)]) if (typeof v === 'number' && v > 0 && v < size.w && l.x.some((x) => Math.round(x) === v)) guides.x.push(v); for (const v of [s.t && r.y, s.b && bottom(r)]) if (typeof v === 'number' && v > 0 && v < size.h && l.y.some((y) => Math.round(y) === v)) guides.y.push(v); };
      if (!h) {
        const l = lines(all, [], size), at = (q: { x: number; y: number }) => ({ x: Math.min(Math.max(pull(q.x, l.x, pullBy, step), 0), size.w), y: Math.min(Math.max(pull(q.y, l.y, pullBy, step), 0), size.h) });
        const a = at(p0), b = at(p);
        fresh = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) };
        note(fresh, l, { l: true, r: true, t: true, b: true });
        return show({ rects: all, guides, fresh });
      }
      const a = all[h.on];
      let next = all;
      if (g) {
        const lock = zones[h.on].lock, keep = ctrl || !!lock, sides = (['l', 'r', 't', 'b'] as Side[]).filter((s) => g[s]);
        const group = keep ? [h.on] : [...new Set(sides.flatMap((s) => (alt ? [h.on] : linked(all, h.on, s).map(([i]) => i))))];
        const l = lines(all, group, size), x = pull(p.x, l.x, pullBy, step), y = pull(p.y, l.y, pullBy, step);
        if (keep) { next = all.slice(); next[h.on] = scaled(a, g, x, y, lock ? lock[0] / lock[1] : a.w / a.h, size); } else for (const s of sides) next = slide(next, h.on, s, s === 'l' || s === 'r' ? x : y, size, !alt);
        note(next[h.on], l, g);
      } else {
        const l = lines(all, [h.on], size), r = moved(a, p.x - p0.x, p.y - p0.y, l, pullBy, step, size);
        next = all.slice(); next[h.on] = r;
        note(r, l, { l: true, r: true, t: true, b: true });
      }
      out = next;
      show({ rects: next, guides });
    };
    const onMove = (ev: PointerEvent) => move(ev);
    // Pressing or letting go of Ctrl or Alt halfway counts at once.
    const key = (q: KeyboardEvent) => {
      if (q.key === 'Escape') { q.stopPropagation(); return end(false); }
      if (any && !q.repeat && (q.key === 'Control' || q.key === 'Alt')) { q.preventDefault(); move(last, q.ctrlKey, q.altKey); }
    };
    const end = (good: boolean) => {
      removeEventListener('keydown', key, true); removeEventListener('keyup', key, true);
      el.removeEventListener('pointermove', onMove); el.removeEventListener('pointerup', ok); el.removeEventListener('pointercancel', no);
      show(null);
      if (!good || !any) return;
      if (!h) { if (fresh && fresh.w >= LEAST && fresh.h >= LEAST) edit(add(all, size, fresh)); return; }
      if (out && out.some((r, i) => !same(r, all[i]))) edit({ rects: out, from: all.map((_, i) => i), pick: [h.on] });
    };
    const ok = () => end(true), no = () => end(false);
    addEventListener('keydown', key, true); addEventListener('keyup', key, true);
    el.addEventListener('pointermove', onMove); el.addEventListener('pointerup', ok); el.addEventListener('pointercancel', no);
  };
  const hover = (e: PointerEvent) => { if (pulled) return; const h = hit(point(e)); setCursor(h ? ('edges' in h ? cursorOf(h.edges) : 'move') : 'crosshair'); };

  const keys = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && pick.length) { e.stopPropagation(); return setPick([]); }
    if (e.key === 'Delete' && pick.length) { const c = remove(real, pick); if (c) edit(c); return; }
    if (e.key === 'a' && e.ctrlKey) { e.preventDefault(); return setPick(real.map((_, i) => i)); }
    const d = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
    if (!d || !pick.length) return;
    e.preventDefault();
    const n = e.shiftKey ? 10 : 1, [x, y] = [d[0] * n, d[1] * n];
    let next = real.slice();
    if (e.ctrlKey && one >= 0) { const r = real[one]; next = x ? slide(next, one, right(r) >= size.w && r.x > 0 ? 'l' : 'r', (right(r) >= size.w && r.x > 0 ? r.x : right(r)) + x, size, !e.altKey) : slide(next, one, bottom(r) >= size.h && r.y > 0 ? 't' : 'b', (bottom(r) >= size.h && r.y > 0 ? r.y : bottom(r)) + y, size, !e.altKey); }
    else for (const i of pick) next[i] = { ...next[i], x: Math.min(Math.max(next[i].x + x, 0), size.w - next[i].w), y: Math.min(Math.max(next[i].y + y, 0), size.h - next[i].h) };
    if (next.some((r, i) => !same(r, real[i]))) edit({ rects: next, from: real.map((_, i) => i), pick }, 'arrows');
  };
  useEffect(() => { setPulled(null); live?.(null); }, [size.w, size.h]);

  const css = (r: Rect): Record<string, string> => ({ left: px(r.x * k), top: px(r.y * k), width: px(r.w * k), height: px(r.h * k) });
  const order = seen.map((_, i) => i).sort((a, b) => area(rects[b]) - area(rects[a]));
  return (
    <div ref={box} class={'zboard' + (pulled ? ' busy' : '')} tabIndex={0} role="group" aria-label="Zones. Arrow keys move the chosen one, with Ctrl they change its size." style={{ width: px(size.w * k), height: px(size.h * k), cursor }} onPointerDown={down} onPointerMove={hover} onKeyDown={keys} onBlur={() => { delete box.current?.dataset.mouse; }}>
      {order.map((i) => (
        <div key={i} class={'zn' + (pick.includes(i) ? ' on' : '')} style={{ ...css(seen[i]), zIndex: pick.includes(i) ? 2 : 1 }} role="button" tabIndex={0} aria-pressed={pick.includes(i)} aria-label={`Zone ${i + 1}`} onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setPick([i]); } }}>{inside(i, rects[i])}</div>
      ))}
      {pulled?.fresh && <div class="zn fresh" style={css(pulled.fresh)}><span class="big">{rects.length + 1}</span><span class="size">{pulled.fresh.w} × {pulled.fresh.h}</span></div>}
      {pulled?.guides.x.map((x) => <i key={'x' + x} class="zguide" style={{ left: px(x * k - 0.5), top: '0', width: '1px', height: '100%' }} />)}
      {pulled?.guides.y.map((y) => <i key={'y' + y} class="zguide" style={{ top: px(y * k - 0.5), left: '0', height: '1px', width: '100%' }} />)}
      {one >= 0 && seen[one] && !pulled && (['lt', 't', 'rt', 'r', 'rb', 'b', 'lb', 'l'] as const).map((c) => { const r = seen[one], x = c.includes('l') ? r.x : c.includes('r') ? right(r) : r.x + r.w / 2, y = c.includes('t') ? r.y : c.includes('b') ? bottom(r) : r.y + r.h / 2; return <i key={c} class="zgrip" style={{ left: px(Math.min(Math.max(x * k, 4), size.w * k - 4)), top: px(Math.min(Math.max(y * k, 4), size.h * k - 4)) }} />; })}
    </div>
  );
}
