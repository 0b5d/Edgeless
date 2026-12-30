import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import { api, soon } from '../api';
import { Board } from './Board';
import { useColors } from '../colors';
import { type Config, follow } from '../model';
import type { Draw, Status } from './model';
import { Docks, Numbers, Shapes, Steps, Tools, useHistory, useZones } from './Tools';

/** The zones at their real size, over whatever is on the screen. */
export function DrawPage({ first, draw, status }: { first: Config; draw: Draw; status: Status }) {
  const [zoning, setZoning] = useState(first.zones), busy = useRef<Promise<unknown>>(Promise.resolve());
  // The rest of the settings can't change while this is open.
  const all = useRef(first);
  const keep = (zones: Config['zones']) => { setZoning(zones); const next = (all.current = zones === first.zones ? first : follow(all.current, zones, status)); busy.current = busy.current.then(() => api.save(next)).catch(() => {}); };
  const { store, undo, redo } = useHistory(zoning, keep);
  useColors(first.settings);
  const [, again] = useState(0), [off, setOff] = useState({ x: 0, y: 0 });
  const panel = useRef<HTMLDivElement>(null);
  // It gets taller when a zone is chosen, and never leaves the screen.
  useLayoutEffect(() => { const b = panel.current?.getBoundingClientRect(); if (!b) return; const y = b.top < 0 ? -b.top : b.bottom > innerHeight ? innerHeight - b.bottom : 0; if (Math.abs(y) >= 1) setOff((o) => ({ ...o, y: o.y + y })); });
  /** The panel can be pushed out of the way. */
  const push = (e: PointerEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest('button')) return;
    const el = e.currentTarget as HTMLElement, box = el.parentElement!.getBoundingClientRect(), x0 = e.clientX, y0 = e.clientY;
    el.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => setOff({ x: off.x + Math.min(Math.max(m.clientX - x0, -box.left), innerWidth - box.right), y: off.y + Math.min(Math.max(m.clientY - y0, -box.top), innerHeight - box.bottom) });
    const up = () => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', up); };
    el.addEventListener('pointermove', move); el.addEventListener('pointerup', up); el.addEventListener('pointercancel', up);
  };
  const layout = zoning.layouts.find((l) => l.id === draw.layout), size = { w: draw.area.w, h: draw.area.h }, k = 1 / (devicePixelRatio || 1);
  const z = useZones(zoning, layout, size, store);
  const leave = async (ok: boolean) => { if (!ok) keep(first.zones); await busy.current; api.drawDone(); };
  useEffect(() => { soon(() => api.drawShow()); const f = () => again((n) => n + 1); addEventListener('resize', f); return () => removeEventListener('resize', f); }, []);
  useEffect(() => {
    const f = (e: KeyboardEvent) => { if (e.target instanceof HTMLInputElement) return; if (e.key === 'Escape') leave(false); if (e.key === 'Enter' && !(e.target as HTMLElement)?.closest?.('.zn, button')) leave(true); };
    addEventListener('keydown', f); return () => removeEventListener('keydown', f);
  });
  if (!layout) return null;
  return <div class="drawpage">
    <div class="zspot" style={{ left: `${(draw.area.x - draw.full.x) * k}px`, top: `${(draw.area.y - draw.full.y) * k}px` }}>
      <Board size={size} k={k} reach={10} zones={layout.zones} gap={layout.gap} rim={layout.rim} pick={z.pick} setPick={z.setPick} edit={z.edit} inside={(i, r) => <>{r.w * k > 40 && <span class="big">{i + 1}</span>}{zoning.settings.sizes && r.w * k > 100 && <span class="size">{r.w} × {r.h}</span>}</>} />
    </div>
    <div class="zfloat" ref={panel} style={{ translate: `${off.x}px ${off.y}px` }}>
      <div class="top" title="Drag to move this out of the way" onPointerDown={push}><b>{layout.name}</b><span class="mute">{z.pick.length ? 'Drag to move it, or pull a side. Ctrl keeps its shape, Alt leaves its neighbors where they are.' : 'Click a zone to change it, or drag over an empty spot to draw a new one.'}</span><button class="plain" onClick={() => leave(false)}>Cancel</button><button class="main" onClick={() => leave(true)}>Done</button></div>
      {z.one >= 0 && <div class="mid"><Numbers layout={layout} z={z} size={size} /><Shapes layout={layout} z={z} cols={8} /><Docks z={z} /></div>}
      <div class="row"><Tools z={z} /><span class="grow" /><Steps undo={undo} redo={redo} /></div>
    </div>
  </div>;
}
