import { overlap, plain, type Rect, spaced, type Zone } from './geometry';
export type { Rect, Zone };
export type Layout = { id: string; name: string; w: number; h: number; zones: Zone[]; gap: number; rim: number; key: number; across: boolean; hidden?: boolean };
export type Mode = 'default' | 'borderless' | 'alone';
export type Paint = 'app' | 'accent' | 'dark' | 'light' | 'custom';
export type Look = { mode: Mode; bar: boolean; paint: Paint; color: string };
export type Profile = Look & { exe: string; name: string; path: string; range?: number; homes: Record<string, number> };
/** Lets you choose another zone for the borderless app in front. */
export type Swap = { on: boolean; ctrl: boolean; alt: boolean; shift: boolean; win: boolean; vk: number; name: string };
export const usualSwap = { ctrl: true, alt: false, shift: false, win: true, vk: 4, name: 'Middle click' };
export type Keys = { on: boolean; ctrl: boolean; alt: boolean; shift: boolean; win: boolean };
export type Triggers = { button: boolean; doubleClick: boolean; winUp: boolean; top: boolean; opened: boolean; other: boolean };
export type Button = 'left' | 'middle' | 'right' | 'back' | 'forward';
export type Settings = {
  triggers: Triggers; zoneClick: { on: boolean; button: Button }; shiftDrag: boolean; shiftFull: boolean; pick: 'center' | 'overlap' | 'mouse'; tie: 'closest' | 'smallest' | 'largest'; again: 'restore' | 'fill' | 'stay'; follow: 'home' | 'nearest' | 'nothing'; reopen: 'listed' | 'all' | 'never';
  flash: boolean; sizes: boolean; range: number; delay: number; base: Look; square: boolean; squareBare: boolean; calm: boolean; keys: Keys; swap: Swap; undoOnQuit: boolean;
};
/** What the user makes and chooses here. It's a part of everything Edgeless keeps. */
export type Zoning = { on: boolean; layouts: Layout[]; screens: Record<string, string>; asOne: boolean; across: string; apps: Profile[]; settings: Settings };
/** A screen as this part of the Windows side knows it, by the monitor's own id and name. */
export type Screen = { id: string; name: string; full: Rect; work: Rect; primary: boolean; scale: number };
export type Open = { id: number; title: string; exe: string; path: string; zone: number | null; layout: string | null };
export type Program = { exe: string; name: string; path: string };
export type Status = { screens: Screen[]; desk: Rect; ready: Layout[]; windows: Open[]; looked: boolean; last: Program | null; refused: string[]; keysTaken: number[]; swapTaken: boolean; fancyZones: boolean; zonesApp: boolean };
export type Found = { layout: Layout; have: boolean };
export type Draw = { layout: string; area: Rect; full: Rect; name: string };

/** Made for a screen of about this shape? The same as `Layout::suits`. */
export const suits = (l: Layout, s: { w: number; h: number }) => Math.abs(Math.log(l.w / l.h / (s.w / s.h))) < 0.15;
export const keyName = (k: Keys, n?: number | string) => [k.win && 'Win', k.ctrl && 'Ctrl', k.alt && 'Alt', k.shift && 'Shift', n].filter(Boolean).join(' + ');
/** Such as "16:9", or a plain number for unusual shapes. */
export const ratio = (w: number, h: number) => {
  const r = Math.max(w, h) / Math.min(w, h), known = ([[32 / 9, 32, 9], [43 / 18, 21, 9], [64 / 27, 21, 9], [21 / 9, 21, 9], [16 / 9, 16, 9], [16 / 10, 16, 10], [3 / 2, 3, 2], [4 / 3, 4, 3], [5 / 4, 5, 4], [1, 1, 1]] as const).find(([v]) => Math.abs(v - r) < 0.012);
  return known ? (w >= h ? `${known[1]}:${known[2]}` : `${known[2]}:${known[1]}`) : `${(w / h).toFixed(2)}:1`;
};
const free = (used: (s: string) => boolean, first: string, next: (n: number) => string) => { if (!used(first)) return first; let n = 2; while (used(next(n))) n++; return next(n); };
export const freeName = (c: Zoning, like: string) => free((s) => c.layouts.some((l) => l.name === s), like, (n) => `${like} ${n}`);
export const newId = () => 'l' + Date.now().toString(36) + Math.floor(Math.random() * 1296).toString(36);
/** The layouts a screen can choose from. */
export const layoutsFor = (c: Zoning, s: { w: number; h: number }) => c.layouts.filter((l) => !l.hidden && (c.asOne ? l.across : !l.across && suits(l, s)));
/** Shortcut numbers follow the order of the list. The same as `Config::number`. */
export const numbered = (c: Zoning): Zoning => ({ ...c, layouts: c.layouts.map((l, i, all) => { const n = l.hidden ? 0 : 1 + all.slice(0, i).filter((o) => !o.hidden && o.across === l.across && (l.across || suits(o, l))).length, key = n > 9 ? 0 : n; return key === l.key ? l : { ...l, key }; }) });
/** After zones were added or taken away, apps still belong to the same ones. `from[i]` is what zone i used to be. */
export const rehome = (apps: Profile[], layout: string, from: (number | null)[]): Profile[] => apps.map((a) => {
  if (!(layout in a.homes)) return a;
  const to = from.indexOf(a.homes[layout]), { [layout]: _, ...rest } = a.homes;
  return { ...a, homes: to < 0 ? rest : { ...rest, [layout]: to } };
});

/** A zone in pixels, where it is on the desk. The same as `Config::spot`. */
export function spot(z: Zoning, status: Status, at: { layout: string; zone: number; screen: string }): Rect | undefined {
  const l = z.layouts.find((x) => x.id === at.layout), area = l?.across ? status.desk : status.screens.find((s) => s.id === at.screen)?.work, r = l && area && spaced(plain(l.zones, area), l.gap, l.rim, area)[at.zone];
  return r && { ...r, x: r.x + area.x, y: r.y + area.y };
}
/** Which zone it is after a layout was changed: the one that's still there, or else what covers most of it. */
export function moved(was: Layout, now: Layout | undefined, i: number): number | null {
  const a = was.zones[i];
  if (!now || !a) return null;
  if (now.zones.length === was.zones.length) return i;
  const same = now.zones.findIndex((b) => (['x', 'y', 'w', 'h'] as const).every((k) => Math.abs(a[k] - b[k]) < 1e-6));
  if (same >= 0) return same;
  const best = now.zones.map((b, n) => [overlap(a, b), n]).sort((p, q) => q[0] - p[0])[0];
  // Only a part of it that nothing else had before, such as one half after splitting it.
  return best && best[0] > 0 && !was.zones.some((b, n) => n !== i && (['x', 'y', 'w', 'h'] as const).every((k) => Math.abs(b[k] - now.zones[best[1]][k]) < 1e-6)) ? best[1] : null;
}
