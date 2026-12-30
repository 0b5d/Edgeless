import { useEffect, useRef, useState } from 'preact/hooks';
import { Icon, Num } from '../parts';
import type { Edit } from './Board';
import { add, type Change, dock, type Dock, LEAST, merge, parts, plain, type Rect, remove, SHAPES, shaped, type Size, split } from './geometry';
import { type Layout, numbered, rehome, type Zoning } from './model';

export type Store = (next: Zoning, tag?: string) => void;
/** Undo and redo. Changes with the same tag shortly after each other, such as from a slider, are undone together. */
export function useHistory(now: Zoning, keep: (z: Zoning) => void) {
  const past = useRef<Zoning[]>([]), ahead = useRef<Zoning[]>([]), last = useRef<{ tag?: string; at: number }>({ at: 0 }), cur = useRef(now);
  cur.current = now;
  const put = (z: Zoning) => { cur.current = z; keep(z); };
  const store: Store = (made, tag) => { const next = numbered(made); const t = Date.now(); if (!(tag && tag === last.current.tag && t - last.current.at < 1200)) past.current = [...past.current.slice(-99), cur.current]; last.current = { tag, at: t }; ahead.current = []; put(next); };
  const step = (from: typeof past, to: typeof past) => { const z = from.current.at(-1); if (!z) return; from.current = from.current.slice(0, -1); to.current = [...to.current, cur.current]; last.current = { at: 0 }; put({ ...z, on: cur.current.on }); };
  return { store, undo: past.current.length ? () => step(past, ahead) : undefined, redo: ahead.current.length ? () => step(ahead, past) : undefined };
}
/** Puts a change to the zones of one layout into the settings. */
export function changed(c: Zoning, id: string, size: Size, ch: Change): Zoning {
  return { ...c, layouts: c.layouts.map((l) => (l.id === id ? { ...l, zones: parts(l.zones, ch.from, ch.rects, size) } : l)), apps: rehome(c.apps, id, ch.from) };
}
const setLock = (c: Zoning, id: string, i: number, lock?: [number, number]): Zoning => ({ ...c, layouts: c.layouts.map((l) => (l.id === id ? { ...l, zones: l.zones.map((z, j) => { if (i !== j) return z; const { lock: _, ...rest } = z; return lock ? { ...rest, lock } : rest; }) } : l)) });
export const lockOf = (l: Layout, i: number) => { const k = l.zones[i]?.lock; return k ? (SHAPES.find(([, [a, b]]) => a === k[0] && b === k[1])?.[0] ?? `${k[0]}:${k[1]}`) : null; };
/** Gives a zone a shape and keeps it that way. */
export function reshape(c: Zoning, l: Layout, i: number, size: Size, shape: [number, number] | null): Zoning {
  if (!shape) return setLock(c, l.id, i);
  const all = plain(l.zones, size), rects = shaped(all, i, shape[0] / shape[1], size);
  return setLock(changed(c, l.id, size, { rects, from: all.map((_, n) => n), pick: [i] }), l.id, i, shape);
}

/** Everything that can be done to zones, shared by the drafting table and the screen itself. */
export function useZones(config: Zoning, layout: Layout | undefined, size: Size, store: Store) {
  const [pick, setPick] = useState<number[]>([]);
  useEffect(() => setPick([]), [layout?.id]);
  const n = layout?.zones.length ?? 0, good = pick.filter((i) => i < n), one = good.length === 1 ? good[0] : -1;
  const rects = layout ? plain(layout.zones, size) : [];
  const edit: Edit = (ch, tag) => { if (!layout) return; store(changed(config, layout.id, size, ch), tag); setPick(ch.pick); };
  const run = (c: Change | null) => c && edit(c);
  const put = (i: number, r: Rect, tag?: string) => edit({ rects: rects.map((o, j) => (i === j ? r : o)), from: rects.map((_, j) => j), pick: [i] }, tag);
  return {
    pick: good, setPick, one, rects, edit, put,
    splitTo: (down: boolean) => { const i = one >= 0 ? one : n === 1 ? 0 : -1; if (i >= 0) run(split(rects, i, down)); },
    canSplit: (down: boolean) => { const r = rects[one >= 0 ? one : n === 1 ? 0 : -1]; return !!r && (down ? r.h : r.w) >= LEAST * 2; },
    merge: () => run(merge(rects, good)), remove: () => run(remove(rects, good)), canRemove: good.length > 0 && good.length < n, add: () => run(add(rects, size)),
    dock: (to: Dock) => one >= 0 && put(one, dock(rects[one], to, size)),
    shape: (s: [number, number] | null) => layout && one >= 0 && store(reshape(config, layout, one, size, s)),
  };
}
export type Zones = ReturnType<typeof useZones>;

export const Steps = ({ undo, redo }: { undo?: () => void; redo?: () => void }) => <><button class="icon" aria-label="Undo" title="Undo (Ctrl + Z)" disabled={!undo} onClick={undo}><Icon name="undo" /></button><button class="icon" aria-label="Redo" title="Redo (Ctrl + Y)" disabled={!redo} onClick={redo}><Icon name="redo" /></button></>;
export function Tools({ z }: { z: Zones }) {
  return <div class="ztools">
    <button class="plain" title="Two zones side by side" disabled={!z.canSplit(false)} onClick={() => z.splitTo(false)}><Icon name="cols" />Split across</button>
    <button class="plain" title="One zone above the other" disabled={!z.canSplit(true)} onClick={() => z.splitTo(true)}><Icon name="rows" />Split down</button>
    <button class="plain" disabled={z.pick.length < 2} title="Choose two or more zones with Shift + click first" onClick={z.merge}><Icon name="merge" />Merge</button>
    <button class="plain" onClick={z.add}><Icon name="newzone" />Add zone</button>
    <button class="plain" disabled={!z.canRemove} onClick={z.remove}><Icon name="trash" />Delete</button>
  </div>;
}
export function Shapes({ layout, z, cols }: { layout: Layout; z: Zones; cols?: number }) {
  const now = lockOf(layout, z.one);
  return <div class="shapes" role="radiogroup" aria-label="Shape" style={{ gridTemplateColumns: `repeat(${cols ?? 4}, minmax(0, 1fr))` }}>
    <button role="radio" aria-checked={!now} onClick={() => z.shape(null)}>Free</button>
    {SHAPES.map(([name, s]) => <button key={name} role="radio" aria-checked={now === name} onClick={() => z.shape(s)}>{name}</button>)}
  </div>;
}
const DOCKS: [Dock, string][] = [['middle', 'Center'], ['left', 'Left edge'], ['right', 'Right edge'], ['top', 'Top edge'], ['bottom', 'Bottom edge'], ['fill', 'Fill the screen']];
export const Docks = ({ z }: { z: Zones }) => <div class="zdocks">{DOCKS.map(([d, name]) => <button key={d} aria-label={name} title={name} onClick={() => z.dock(d)}><Icon name={d} /></button>)}</div>;
/** Where a zone is and how big. With a shape kept, width and height follow each other. */
export function Numbers({ layout, z, size }: { layout: Layout; z: Zones; size: Size }) {
  const r = z.rects[z.one], lock = layout.zones[z.one]?.lock;
  if (!r) return null;
  const sized = (w: number, h: number) => { const W = Math.min(w, size.w), H = Math.min(h, size.h); z.put(z.one, { x: Math.min(r.x, size.w - W), y: Math.min(r.y, size.h - H), w: W, h: H }, 'num'); };
  const wide = (w: number) => { if (!lock) return sized(w, r.h); const k = lock[0] / lock[1], W = Math.min(w, Math.floor(size.h * k)); sized(W, Math.round(W / k)); };
  const high = (h: number) => { if (!lock) return sized(r.w, h); const k = lock[0] / lock[1], H = Math.min(h, Math.floor(size.w / k)); sized(Math.round(H * k), H); };
  return <div class="znums">
    <Num label="Left" value={r.x} max={size.w - r.w} set={(x) => z.put(z.one, { ...r, x }, 'num')} /><Num label="Top" value={r.y} max={size.h - r.h} set={(y) => z.put(z.one, { ...r, y }, 'num')} />
    <Num label="Width" value={r.w} min={LEAST} max={size.w} set={wide} /><Num label="Height" value={r.h} min={LEAST} max={size.h} set={high} />
  </div>;
}

