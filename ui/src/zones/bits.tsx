import { useEffect, useState } from 'preact/hooks';
import { api } from '../api';
import { AppIcon, Choice } from '../parts';
import type { Zone } from './geometry';
import type { Look, Paint, Settings } from './model';

/** A small picture of a layout, in the right proportions. */
export function Mini({ zones, w, h, room, hot, pick, tall = 44 }: { zones: Zone[]; w: number; h: number; room: number; hot?: number | null; pick?: (i: number) => void; tall?: number }) {
  const k = Math.min(room / w, tall / h), pc = (v: number) => `${v * 100}%`;
  const order = zones.map((z, i) => ({ z, i })).sort((a, b) => b.z.w * b.z.h - a.z.w * a.z.h);
  return <span class="mini" style={{ width: `${Math.round(w * k)}px`, height: `${Math.round(h * k)}px` }}>{order.map(({ z, i }) => {
    const s = { left: pc(z.x), top: pc(z.y), width: pc(z.w), height: pc(z.h) };
    return pick ? <button key={i} style={s} aria-pressed={hot === i} aria-label={`Zone ${i + 1}`} onClick={() => pick(i)}>{i + 1}</button> : <i key={i} style={s} class={hot === i ? 'lit' : ''} />;
  })}</span>;
}
export const Slider = ({ label, unit = 'px', value, min, max, step = 1, set }: { label: string; unit?: string; value: number; min: number; max: number; step?: number; set: (n: number) => void }) => (
  <label class="zslider"><span>{label}<b>{value} {unit}</b></span><input type="range" min={min} max={Math.max(max, value)} step={step} value={value} style={{ '--at': `${((value - min) / (Math.max(max, value) - min)) * 100}%` }} onInput={(e) => set(Number(e.currentTarget.value))} /></label>
);
/** Icons of programs, asked for once each. */
const icons = new Map<string, string | null>();
export function ProgIcon({ exe, path, name }: { exe: string; path: string; name: string }) {
  const [, turn] = useState(0);
  useEffect(() => { if (!path || icons.has(path)) return; icons.set(path, null); api.icon(path).catch(() => null).then((i) => { icons.set(path, i); turn((n) => n + 1); }); }, [path]);
  return <AppIcon app={{ exe, path, name, icon: icons.get(path) ?? null }} name={name} />;
}

const PAINTS: [Paint, string][] = [['app', 'Like the app'], ['accent', 'Accent'], ['dark', 'Dark'], ['light', 'Light'], ['custom', 'My own']];
export const paintOf = (l: Look) => ({ app: '#5b6770', accent: 'var(--accent)', dark: '#1c2429', light: '#f2f5f7', custom: l.color })[l.paint];
/** The color of the slim title bar over a borderless window. */
export const Paints = ({ look, set }: { look: Look; set: (l: Partial<Look>, tag?: string) => void }) => <div class="row"><Choice label="Color of the slim title bar" value={look.paint} set={(paint) => set({ paint })} options={PAINTS} />{look.paint === 'custom' && <input type="color" aria-label="Color" value={look.color} onInput={(e) => set({ color: e.currentTarget.value }, 'color')} />}</div>;
/** The top edge of a zone, with how far the title bar reaches out for the mouse. */
export const Reach = ({ range, color }: { range: number; color: string }) => <div class="zreach" aria-hidden="true"><div class="znear" style={{ height: `${Math.min(range, 74)}px` }} /><div class="zstrip" style={{ background: color }}><i /><i /><i /></div><svg viewBox="0 0 12 18" width="12" height="18" style={{ top: `${Math.min(range, 74) - 2}px` }}><path d="M1 1v13l3.200-3 2.200 5 2-.9-2.200-4.900H11z" fill="#fff" stroke="#14171a" /></svg></div>;

/** A window over three zones, with what decides where it goes. */
export const Picking = ({ pick, tie }: { pick: Settings['pick']; tie?: Settings['tie'] }) => {
  if (tie) { const hot = tie === 'largest' ? 0 : tie === 'smallest' ? 2 : 1; const z = [[2, 2, 316, 86], [70, 14, 150, 62], [186, 30, 84, 34]]; return <svg viewBox="0 0 320 90" class="zdraw" aria-hidden="true"><rect x="1" y="1" width="318" height="88" rx="5" class="scr" />{z.map(([x, y, w, h], i) => <rect key={i} x={x} y={y} width={w} height={h} rx="4" class={i === hot ? 'zz hot' : 'zz'} />)}<circle cx="198" cy="46" r="5" class="dot" /></svg>; }
  const hot = { center: 1, overlap: 0, mouse: 2 }[pick], z = [[2, 100], [102, 116], [218, 100]];
  return <svg viewBox="0 0 320 90" class="zdraw" aria-hidden="true"><rect x="1" y="1" width="318" height="88" rx="5" class="scr" />{z.map(([x, w], i) => <rect key={i} x={x} y="2" width={w} height="86" rx="4" class={i === hot ? 'zz hot' : 'zz'} />)}
    <rect x="14" y="20" width="200" height="52" rx="4" class="win" /><path d="M14 29v-5a4 4 0 014-4h192a4 4 0 014 4v5z" class="cap" />
    {pick === 'center' && <circle cx="114" cy="50" r="5" class="dot" />}{pick === 'overlap' && <path d="M14 29h88v43H18a4 4 0 01-4-4z" class="most" />}{pick === 'mouse' && <path d="M262 38v13l3.200-3 2.200 5 2-.9-2.200-4.900h4.800z" class="ptr" />}</svg>;
};
