import { moved, type Paint, spot, type Status as ZoneStatus, type Zoning } from './zones/model';
export type Rect = { x: number; y: number; w: number; h: number };
export type Screen = { id: string; number: number; primary: boolean; rect: Rect; work: Rect };
export type Program = { exe: string; name: string; path: string; icon: string | null };
export type By = 'exe' | 'title' | 'titlePattern' | 'pathPattern';
export type Match = { by: By; text: string };
export type Size = { kind: 'current' } | { kind: 'screen'; id: string } | { kind: 'area'; rect: Rect } | { kind: 'saved'; id: string } | { kind: 'zone'; layout: string; zone: number; screen: string };
export type SavedArea = { id: string; name: string; rect: Rect };
export type Fit = 'fill' | 'aspect' | 'client';
export type Offsets = { left: number; top: number; right: number; bottom: number };
export type Profile = {
  id: string; name: string; enabled: boolean; matching: Match; app: Program | null; game: boolean; mode: 'modify' | 'clone'; size: Size; fit: Fit; keepFrame: boolean; offsets: Offsets; crop: Offsets; cropGap: boolean;
  onTop: boolean; maximize: boolean; removeMenu: boolean; hideTaskbar: boolean; taskbarBack: boolean; mute: boolean; delay: number; keepCursor: boolean; hideCursor: boolean; reverse: boolean; redraw: boolean; nudge: boolean; titleBar: boolean; inZones: boolean; barLook: { paint: Paint; color: string; range: number };
};
export type Hotkey = { on: boolean; ctrl: boolean; alt: boolean; shift: boolean; win: boolean; vk: number; name: string };
export type Settings = { theme: string; colors: string; auto: boolean; offer: boolean; ignored: Program[]; hotkey: Hotkey; openInTray: boolean; closeToTray: boolean; pinned: boolean; runAsAdmin: boolean; startFrom: string; hideSteamNote: boolean; autoUpdate: boolean; tellUpdates: boolean; skipVersion: string; seenVersion: string };
export type Config = { zones: Zoning;  profiles: Profile[]; areas: SavedArea[]; settings: Settings };
export type Trouble = 'admin' | 'busy' | 'fights' | 'noScreen' | 'failed';
export type Open = { id: number; title: string; exe: string; path: string; profile: string | null; on: boolean; game: boolean; released: boolean; waiting: boolean; trouble: Trouble | null; rect: Rect; client: [number, number]; moved: Size | null };
export type Status = { windows: Open[]; screens: Screen[]; hotkeyOk: boolean; front: number; looked: boolean };
export type Snapshot = { zones: ZoneStatus; config: Config; status: Status; autostart: boolean; admin: boolean; steam: boolean; version: string; goto: string | null };
export type Offer = { id: number; app: Program };

export const dims = (r: { w: number; h: number }) => `${r.w} × ${r.h}`;
export const screenName = (s: Screen, all: Screen[]) => (all.length === 1 ? 'Whole screen' : `Screen ${s.number}`);
/** What the shortcut is until the user changes it, the same as in `core/src/model.rs`. */
export const usualKeys = { ctrl: true, alt: true, shift: false, win: false, vk: 66, name: 'B' };
export const keyText = (k: Hotkey) => [k.ctrl && 'Ctrl', k.win && 'Win', k.alt && 'Alt', k.shift && 'Shift', k.name].filter(Boolean).join(' + ');

/** The same sum as `geometry::target` on the Windows side, for the preview. */
export function target(a: Rect, o: Offsets, fit: Fit, [cw, ch]: [number, number]): Rect {
  const x = a.x + o.left, y = a.y + o.top, w = Math.max(64, a.x + a.w + o.right - x), h = Math.max(64, a.y + a.h + o.bottom - y);
  if (fit === 'fill' || cw <= 0 || ch <= 0) return { x, y, w, h };
  const k = fit === 'client' ? 1 : Math.min(w / cw, h / ch), W = Math.round(cw * k), H = Math.round(ch * k);
  return { x: x + Math.trunc((w - W) / 2), y: y + Math.trunc((h - H) / 2), w: Math.max(64, W), h: Math.max(64, H) };
}
export const overlap = (a: Rect, b: Rect) => Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)) * Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));
export const screenOf = (screens: Screen[], r?: Rect) => (r && [...screens].filter((s) => overlap(s.rect, r) > 0).sort((a, b) => overlap(b.rect, r) - overlap(a.rect, r))[0]) || screens.find((s) => s.primary) || screens[0];
/** A profile with its saved area or zone filled in. */
export const settle = (p: Profile, areas: SavedArea[], zones: Zoning, status: ZoneStatus): Profile => { const { size } = p; if (size.kind === 'zone') { const rect = spot(zones, status, size); return { ...p, size: rect ? { kind: 'area', rect } : { kind: 'screen', id: '' } }; } if (size.kind !== 'saved') return p; const a = areas.find((x) => x.id === size.id); return { ...p, size: a ? { kind: 'area', rect: a.rect } : { kind: 'current' } }; };
export const usedBy = (id: string, profiles: Profile[]) => profiles.filter((p) => p.size.kind === 'saved' && p.size.id === id);
/** A name for an area, from where it sits on its screen. */
export function areaName(r: Rect, screens: Screen[], taken: string[]) {
  const s = screenOf(screens, r)?.rect, near = (a: number, b: number) => Math.abs(a - b) <= 2;
  const where = !s ? 'Area' : near(r.w, s.w) ? (near(r.h, s.h) ? 'Whole screen' : near(r.y, s.y) ? 'Top' : near(r.y + r.h, s.y + s.h) ? 'Bottom' : 'Middle') : near(r.x, s.x) ? 'Left' : near(r.x + r.w, s.x + s.w) ? 'Right' : near(r.x + r.w / 2, s.x + s.w / 2) ? 'Middle' : 'Area';
  let name = where; for (let n = 2; taken.includes(name); n++) name = `${where} ${n}`;
  return name;
}
/** Where the picture ends up: `geometry::target_cropped`. Cropping never makes it bigger than the uncropped one. */
export function shown(p: Profile, area: Rect, [w, h]: [number, number]): Rect {
  const frame = target(area, p.offsets, p.fit, [w, h]), { crop } = p;
  if (p.mode !== 'clone' || w <= 0 || h <= 0 || !Object.values(crop).some(Boolean)) return frame;
  const side = (len: number, a: number, b: number) => { const least = Math.min(64, len), at = Math.min(a, len - least); return [at, Math.max(least, len - at - b)]; };
  const [l, cw] = side(w, crop.left, crop.right), [t, ch] = side(h, crop.top, crop.bottom);
  if (p.cropGap) { const X = (v: number) => frame.x + Math.round((v * frame.w) / w), Y = (v: number) => frame.y + Math.round((v * frame.h) / h); return { x: X(l), y: Y(t), w: X(l + cw) - X(l), h: Y(t + ch) - Y(t) }; }
  return p.fit === 'fill' ? frame : target(frame, { left: 0, top: 0, right: 0, bottom: 0 }, p.fit, [cw, ch]);
}
/** The area a profile asks for, or nothing if its screen isn't there. */
export function areaOf(p: Profile, screens: Screen[], win?: Open): Rect | undefined {
  const { size } = p;
  if (size.kind === 'area') return screens.some((s) => overlap(s.rect, size.rect) > 0) ? size.rect : undefined;
  if (size.kind === 'screen') return screens.find((s) => s.id === size.id)?.rect;
  return screenOf(screens, win?.rect)?.rect;
}
/** Profiles that use a zone keep it when its layout is changed. If it's gone, they keep the same spot for themselves. */
export function follow(c: Config, zones: Zoning, status: ZoneStatus): Config {
  const profiles = c.profiles.map((p): Profile => {
    if (p.size.kind !== 'zone') return p;
    const at = p.size, was = c.zones.layouts.find((l) => l.id === at.layout), now = zones.layouts.find((l) => l.id === at.layout);
    if (!was || was === now) return p;
    const zone = moved(was, now, at.zone);
    if (zone !== null) return zone === at.zone ? p : { ...p, size: { ...at, zone } };
    const rect = spot(c.zones, status, at);
    return { ...p, size: rect ? { kind: 'area', rect } : { kind: 'current' } };
  });
  return { ...c, zones, profiles };
}
export const sizeLine = (p: Profile, screens: Screen[], areas: SavedArea[], zones: Zoning) => {
  const { size } = p;
  if (size.kind === 'zone') { const l = zones.layouts.find((x) => x.id === size.layout); return l ? `${l.name}, zone ${size.zone + 1}` : 'Whole screen'; }
  if (size.kind === 'saved') return areas.find((a) => a.id === size.id)?.name ?? 'Whole screen';
  if (size.kind === 'area') return dims(size.rect);
  if (size.kind === 'screen') { const s = screens.find((x) => x.id === size.id); return s ? screenName(s, screens) : 'Screen not connected'; }
  return 'Whole screen';
};
