import { useEffect, useRef, useState } from 'preact/hooks';
import { type Area, api, soon } from './api';
import { dims, overlap, type Rect } from './model';
import { Num } from './parts';

type Edges = { l?: boolean; t?: boolean; r?: boolean; b?: boolean };
type Line = { x: number } | { y: number };
type Dock = 'middle' | 'left' | 'right' | 'top' | 'bottom';
/** An area lined up with a wall, or a cross for the middle. */
const DOCK: Record<Dock, string> = { middle: 'M12 3v5M12 16v5M3 12h5M16 12h5M9.500 9.500h5v5h-5z', left: 'M4 4v16M8.500 8h11v8h-11z', right: 'M20 4v16M4.500 8h11v8h-11z', top: 'M4 4h16M8 8.500h8v11H8z', bottom: 'M4 20h16M8 4.500h8v11H8z' };
const px = (n: number) => `${n}px`;
const LEAST = 64, NEAR = 12;

/** Pulls a value to the closest line within reach. */
const pull = (v: number, to: number[], reach: number) => { let best = v, d = reach + 1; for (const t of to) if (Math.abs(t - v) < d) { d = Math.abs(t - v); best = t; } return best; };

/** The size an area gets when one of its sides or corners is pulled to a spot and it keeps its shape. The other side stays put. */
export function scaled(a: Rect, g: Edges, x: number, y: number, shape: number, room: { x0: number; y0: number; x1: number; y1: number }): Rect {
  const ax = g.l ? a.x + a.w : g.r ? a.x : a.x + a.w / 2, ay = g.t ? a.y + a.h : g.b ? a.y : a.y + a.h / 2;
  const across = g.l ? ax - x : g.r ? x - ax : 0, down = g.t ? ay - y : g.b ? y - ay : 0;
  const wide = g.l ? ax - room.x0 : g.r ? room.x1 - ax : 2 * Math.min(ax - room.x0, room.x1 - ax), high = g.t ? ay - room.y0 : g.b ? room.y1 - ay : 2 * Math.min(ay - room.y0, room.y1 - ay);
  const width = Math.max(Math.min(Math.max(across, down * shape), wide, high * shape), LEAST, LEAST * shape), w = Math.round(width), h = Math.round(width / shape);
  return { x: g.l ? ax - w : g.r ? ax : Math.round(ax - w / 2), y: g.t ? ay - h : g.b ? ay : Math.round(ay - h / 2), w, h };
}
const NAMED: [number, number][] = [[32, 9], [21, 9], [16, 9], [4, 3]];
/** Is this area one of the shapes with a name, give or take a rounded pixel? */
const named = (r: Rect) => NAMED.find(([w, h]) => Math.abs(r.w - (r.h * w) / h) <= 1.5 || Math.abs(r.h - (r.w * h) / w) <= 1);

/**
 * One of these covers each screen. They all show the same area, in real pixels of the whole desktop; every window only
 * turns that into its own scale. So an area can cross from one screen to the next.
 */
export function Overlay({ area, me }: { area: Area; me: number }) {
  const { screens, others } = area, mine = screens[me].rect, k = devicePixelRatio || 1;
  const [rect, setRect] = useState<Rect | null>(area.rect);
  const [lines, setLines] = useState<Line[]>([]);
  const [, again] = useState(0);
  const [drawing, setDrawing] = useState(false);
  const [busy, setBusy] = useState(false);
  /** Ctrl is held while pulling. */
  const [keeping, setKeeping] = useState(false);
  const now = useRef(rect), due = useRef(0);
  const put = (r: Rect | null) => { now.current = r; setRect(r); if (!due.current) due.current = requestAnimationFrame(() => { due.current = 0; api.areaMove(now.current); }); };
  useEffect(() => { api.onArea(([from, r]) => { if (from !== api.label) { now.current = r; setRect(r); } }); soon(() => api.areaShow());
    const size = () => again((n) => n + 1);
    addEventListener('resize', size);
    return () => removeEventListener('resize', size);
  }, []);

  // Edges and middles of the screens, and edges of the windows that are open.
  const xs = [...screens.flatMap((s) => [s.rect.x, s.rect.x + s.rect.w, s.rect.x + s.rect.w / 2]), ...others.flatMap((o) => [o.x, o.x + o.w])];
  const ys = [...screens.flatMap((s) => [s.rect.y, s.rect.y + s.rect.h, s.rect.y + s.rect.h / 2]), ...others.flatMap((o) => [o.y, o.y + o.h])];
  const bounds = { x0: Math.min(...screens.map((s) => s.rect.x)), y0: Math.min(...screens.map((s) => s.rect.y)), x1: Math.max(...screens.map((s) => s.rect.x + s.rect.w)), y1: Math.max(...screens.map((s) => s.rect.y + s.rect.h)) };
  const point = (e: PointerEvent) => ({ x: Math.round(mine.x + e.clientX * k), y: Math.round(mine.y + e.clientY * k) });

  const drag = (e: PointerEvent, how: 'new' | 'move' | Edges) => {
    if (e.button !== 0) return;
    e.preventDefault(); e.stopPropagation();
    (document.activeElement as HTMLElement | null)?.blur();
    const p0 = point(e), start = now.current;
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    let any = false;
    const own = start && named(start), shape = own ? own[0] / own[1] : start ? start.w / start.h : 1;
    // Growing with its shape kept, it stays on the screens it's on.
    const on = start ? screens.filter((q) => overlap(q.rect, start) > 0).map((q) => q.rect) : [], near = on.length ? { x0: Math.min(...on.map((q) => q.x)), y0: Math.min(...on.map((q) => q.y)), x1: Math.max(...on.map((q) => q.x + q.w)), y1: Math.max(...on.map((q) => q.y + q.h)) } : bounds;
    let last: PointerEvent | null = null;
    const move = (ev: PointerEvent, ctrl = ev.ctrlKey) => {
      last = ev;
      const p = point(ev), free = ev.altKey, reach = free ? -1 : NEAR * k;
      if (!any && Math.hypot(p.x - p0.x, p.y - p0.y) < 4) return;
      any = true;
      setBusy(true);
      if (how === 'new') setDrawing(true);
      const guides: Line[] = [];
      const sx = (v: number) => Math.round(pull(v, xs, reach)), sy = (v: number) => Math.round(pull(v, ys, reach));
      if (how === 'move' && start) {
        let x = start.x + p.x - p0.x, y = start.y + p.y - p0.y;
        const l = sx(x), r = sx(x + start.w), t = sy(y), b = sy(y + start.h), cx = sx(x + start.w / 2), cy = sy(y + start.h / 2);
        // Whichever edge, or the middle, is closest to a line wins.
        const best = (v: number, c: [number, number][]) => c.filter(([to, at]) => to !== Math.round(at)).sort((a, z) => Math.abs(a[0] - a[1]) - Math.abs(z[0] - z[1]))[0] ?? c.find(([to, at]) => to === Math.round(at) && (xs.includes(to) || ys.includes(to)) && v === v);
        const bx = best(x, [[l, x], [r, x + start.w], [cx, x + start.w / 2]]), by = best(y, [[t, y], [b, y + start.h], [cy, y + start.h / 2]]);
        if (bx) x += bx[0] - bx[1]; if (by) y += by[0] - by[1];
        x = Math.round(Math.min(Math.max(x, bounds.x0), Math.max(bounds.x0, bounds.x1 - start.w))); y = Math.round(Math.min(Math.max(y, bounds.y0), Math.max(bounds.y0, bounds.y1 - start.h)));
        if (!free) { for (const v of [x, x + start.w]) if (xs.includes(v)) guides.push({ x: v }); for (const v of [y, y + start.h]) if (ys.includes(v)) guides.push({ y: v }); }
        put({ ...start, x, y });
      } else if (ctrl && start && how !== 'new') {
        setKeeping(true);
        const g = how as Edges, r = scaled(start, g, sx(p.x), sy(p.y), shape, near);
        if (!free) { for (const v of [g.l && r.x, g.r && r.x + r.w]) if (typeof v === 'number' && xs.includes(v)) guides.push({ x: v }); for (const v of [g.t && r.y, g.b && r.y + r.h]) if (typeof v === 'number' && ys.includes(v)) guides.push({ y: v }); }
        put(r);
      } else {
        setKeeping(false);
        const from = how === 'new' || !start ? { x: sx(p0.x), y: sy(p0.y), w: 0, h: 0 } : start;
        let x0 = from.x, y0 = from.y, x1 = from.x + from.w, y1 = from.y + from.h;
        const px = Math.min(Math.max(sx(p.x), bounds.x0), bounds.x1), py = Math.min(Math.max(sy(p.y), bounds.y0), bounds.y1);
        if (how === 'new') { x0 = Math.min(from.x, px); x1 = Math.max(from.x, px); y0 = Math.min(from.y, py); y1 = Math.max(from.y, py); }
        else {
          const g = how as Edges;
          if (g.l) x0 = Math.min(px, x1 - LEAST); if (g.r) x1 = Math.max(px, x0 + LEAST);
          if (g.t) y0 = Math.min(py, y1 - LEAST); if (g.b) y1 = Math.max(py, y0 + LEAST);
        }
        if (!free) { if (xs.includes(px)) guides.push({ x: px }); if (ys.includes(py)) guides.push({ y: py }); }
        put({ x: x0, y: y0, w: Math.max(LEAST, x1 - x0), h: Math.max(LEAST, y1 - y0) });
      }
      setLines(guides);
    };
    const moved = (ev: PointerEvent) => move(ev);
    // Pressing or letting go of Ctrl halfway counts at once, without moving the mouse.
    const key = (k: KeyboardEvent) => { if (k.key === 'Control' && last && any && !k.repeat) move(last, k.type === 'keydown'); };
    addEventListener('keydown', key); addEventListener('keyup', key);
    const up = () => { removeEventListener('keydown', key); removeEventListener('keyup', key); setKeeping(false); el.removeEventListener('pointermove', moved); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', up); setLines([]); setDrawing(false); setBusy(false); };
    el.addEventListener('pointermove', moved); el.addEventListener('pointerup', up); el.addEventListener('pointercancel', up);
  };

  useEffect(() => {
    const f = (e: KeyboardEvent) => {
      if (e.key === 'Escape') return void api.areaDone(null);
      if (e.target instanceof HTMLInputElement) return;
      if (e.key === 'Enter') return void (now.current && api.areaDone(now.current));
      const d = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key], r = now.current;
      if (!d || !r) return;
      e.preventDefault();
      const n = e.shiftKey ? 10 : 1, [x, y] = [d[0] * n, d[1] * n];
      put(e.ctrlKey ? { ...r, w: Math.max(LEAST, r.w + x), h: Math.max(LEAST, r.h + y) } : { ...r, x: r.x + x, y: r.y + y });
    };
    addEventListener('keydown', f);
    return () => removeEventListener('keydown', f);
  }, []);

  /** The biggest area of a shape in the middle of this screen, or a part of the screen. */
  const shape = (w: number, h: number) => { const f = Math.min(mine.w / w, mine.h / h), W = Math.round(w * f), H = Math.round(h * f); put({ x: mine.x + Math.round((mine.w - W) / 2), y: mine.y + Math.round((mine.h - H) / 2), w: W, h: H }); };
  const part = (x: number, w: number) => put({ x: mine.x + Math.round(mine.w * x), y: mine.y, w: Math.round(mine.w * w), h: mine.h });
  const ratio = mine.w / mine.h;
  const presets: [string, () => void][] = [
    ['Whole screen', () => part(0, 1)],
    ...([[32, 9], [21, 9], [16, 9], [4, 3]] as const).filter(([w, h]) => w / h < ratio - 0.05).map(([w, h]): [string, () => void] => [`${w}:${h}`, () => shape(w, h)]),
    ...(ratio < 1 ? [['16:9', () => shape(16, 9)] as [string, () => void]] : [['Left half', () => part(0, 0.5)], ['Right half', () => part(0.5, 0.5)]] as [string, () => void][]),
  ];
  /** Is any of the area on this screen? The edge it shares with the next screen doesn't count. */
  const touches = !!rect && overlap(rect, mine) > 0;
  /** Where a side of this screen, or its middle, would put the area. From another screen it comes along in one piece, smaller if it has to be. */
  const docked = (to: Dock): Rect => {
    let { x, y, w, h } = rect!;
    const f = Math.min(1, mine.w / w, mine.h / h);
    if (f < 1) { w = Math.round(w * f); h = Math.round(h * f); }
    const cx = mine.x + Math.round((mine.w - w) / 2), cy = mine.y + Math.round((mine.h - h) / 2);
    x = touches ? Math.min(Math.max(x, mine.x), mine.x + mine.w - w) : cx; y = touches ? Math.min(Math.max(y, mine.y), mine.y + mine.h - h) : cy;
    if (to === 'middle') { x = cx; y = cy; }
    if (to === 'left') x = mine.x; if (to === 'right') x = mine.x + mine.w - w;
    if (to === 'top') y = mine.y; if (to === 'bottom') y = mine.y + mine.h - h;
    return { x, y, w, h };
  };
  const is = (to: Dock) => { const d = docked(to), r = rect!; return d.x === r.x && d.y === r.y && d.w === r.w && d.h === r.h; };
  // Only sides there's room to move to. On another screen that depends on how big the area would be there.
  const fits = rect && docked('middle');
  const docks: [Dock, string][] = !rect || !fits ? [] : [['middle', touches ? 'Center it on this screen' : 'Move it to this screen'], ...(fits.w < mine.w ? [['left', 'Left side'], ['right', 'Right side']] as [Dock, string][] : []), ...(fits.h < mine.h ? [['top', 'Top'], ['bottom', 'Bottom']] as [Dock, string][] : [])];
  const css = (r: Rect) => ({ left: (r.x - mine.x) / k, top: (r.y - mine.y) / k, width: r.w / k, height: r.h / k });
  const s = rect && css(rect), W = mine.w / k, H = mine.h / k;
  // The buttons sit on the screen that has the middle of the area, wherever they cover least of it.
  const mid = rect ? { x: rect.x + rect.w / 2, y: rect.y + rect.h / 2 } : { x: mine.x + 1, y: mine.y + 1 };
  const home = screens.findIndex((q) => mid.x >= q.rect.x && mid.x < q.rect.x + q.rect.w && mid.y >= q.rect.y && mid.y < q.rect.y + q.rect.h);
  const here = rect ? (home < 0 ? screens[me].primary : home === me) : screens[me].primary;
  const above = !!s && s.top > 220 && H - (s.top + s.height) < 130;
  const HANDLES: [Edges, string, string, string][] = [
    [{ l: true, t: true }, '0%', '0%', 'nwse-resize'], [{ t: true }, '50%', '0%', 'ns-resize'], [{ r: true, t: true }, '100%', '0%', 'nesw-resize'], [{ r: true }, '100%', '50%', 'ew-resize'],
    [{ r: true, b: true }, '100%', '100%', 'nwse-resize'], [{ b: true }, '50%', '100%', 'ns-resize'], [{ l: true, b: true }, '0%', '100%', 'nesw-resize'], [{ l: true }, '0%', '50%', 'ew-resize'],
  ];
  /** A handle belongs to the screen it's really on. */
  const mineToo = (x: string, y: string) => { const X = rect!.x + (parseFloat(x) / 100) * rect!.w, Y = rect!.y + (parseFloat(y) / 100) * rect!.h; return X >= mine.x && X <= mine.x + mine.w && Y >= mine.y && Y <= mine.y + mine.h; };
  /** Handles on the very edge of the screen are moved in, so they can be grabbed. */
  const inset = (pos: string, at: number, len: number, max: number) => { const v = at + (parseFloat(pos) / 100) * len; return Math.min(Math.max(v, 9), max - 9) - at - 7; };
  return (
    <div class="over" onPointerDown={(e) => drag(e, 'new')} onContextMenu={(e) => { e.preventDefault(); api.areaDone(null); }}>
      <svg class="dim" aria-hidden="true"><path fill="rgb(10 14 18 / .6)" fill-rule="evenodd" d={`M0 0H${W}V${H}H0z` + (s ? `M${s.left} ${s.top}h${s.width}v${s.height}h${-s.width}z` : '')} />{s && <rect x={s.left} y={s.top} width={s.width} height={s.height} fill="rgb(255 255 255 / .012)" />}</svg>
      {lines.map((l, i) => ('x' in l ? <div key={i} class="guide" style={{ left: px(Math.min((l.x - mine.x) / k, W - 2)), top: '0', width: '2px', height: '100%' }} /> : <div key={i} class="guide" style={{ top: px(Math.min((l.y - mine.y) / k, H - 2)), left: '0', height: '2px', width: '100%' }} />))}
      {rect && s && touches && (
        <div class="sel" style={{ left: px(s.left), top: px(s.top), width: px(s.width), height: px(s.height) }} onPointerDown={(e) => drag(e, 'move')}>
          {here && <div class="size" style={!busy && Math.abs(s.left + s.width / 2 - W / 2) < 190 && Math.abs(s.top + s.height / 2 - H / 2) < 110 ? { top: px(H / 2 - s.top + 82) } : undefined}><b>{dims(rect)}</b><small>{keeping ? (named(rect) ? `Keeping ${named(rect)!.join(':')}` : 'Keeping its shape') : `Left ${rect.x}, top ${rect.y}`}</small></div>}
          {!drawing && HANDLES.filter(([, x, y]) => mineToo(x, y)).map(([g, x, y, c], i) => <i key={i} style={{ left: px(inset(x, s.left, s.width, W)), top: px(inset(y, s.top, s.height, H)), cursor: c }} onPointerDown={(e) => drag(e, g)} />)}
        </div>
      )}
      {!busy && docks.map(([to, name]) => <button key={to} class={`dock ${to}`} aria-label={name} title={name} aria-pressed={is(to)} onPointerDown={(e) => e.stopPropagation()} onClick={() => put(docked(to))}><svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true"><path d={DOCK[to]} fill="none" stroke="currentColor" stroke-width="1.800" stroke-linecap="round" stroke-linejoin="round" /></svg>{to === 'middle' && !touches && <span>Move it here</span>}</button>)}
      {here && !drawing && (
        <div class={'tray' + (above ? ' up' : '')} style={above ? { top: '24px' } : { bottom: '28px' }} onPointerDown={(e) => e.stopPropagation()} onContextMenu={(e) => e.stopPropagation()}>
          <p>{rect ? <>Drag to move {area.name ? <b>{area.name}</b> : 'it'}, or pull an edge. Hold <b>Ctrl</b> while pulling to keep its shape. Arrow keys move it by one pixel.</> : <>Drag across the screen to draw the area for {area.name ? <b>{area.name}</b> : 'your game'}.</>}</p>
          {presets.map(([n, f]) => <button key={n} class="plain" aria-pressed={n.includes(':') ? !!rect && named(rect)?.join(':') === n : undefined} onClick={f}>{n}</button>)}
          {rect && <><span class="sep" /><Num label="Width" min={LEAST} value={rect.w} set={(w) => put({ ...rect, w })} /><Num label="Height" min={LEAST} value={rect.h} set={(h) => put({ ...rect, h })} /></>}
          <span class="sep" />
          <button class="plain" onClick={() => api.areaDone(null)}>Cancel</button>
          <button class="main" disabled={!rect} onClick={() => rect && api.areaDone(rect)}>Use this area</button>
        </div>
      )}
    </div>
  );
}
