import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { listen } from '@tauri-apps/api/event';
import type { Config, Match, Offer, Program, Rect, Screen, Settings, Snapshot, Status } from './model';
import { mock } from './mock';

export type Found = { version: string; notes: string[] };
export type Cover = { url: string; thumb: string; game: string; by: string };
export type Art = { online: boolean; hasKey: boolean; items: Record<string, { by: string; data: string | null }> };
export type Area = { rect: Rect | null; screens: Screen[]; others: Rect[]; name: string };

/** After the next picture is drawn. A window that isn't shown yet may not draw at all, so it doesn't wait long for that. */
export const soon = (f: () => void) => { let done = false; const go = () => { if (!done) { done = true; f(); } }; requestAnimationFrame(go); setTimeout(go, 40); };

const real = '__TAURI_INTERNALS__' in window;
const call = <T,>(cmd: string, args?: Record<string, unknown>): Promise<T> => (real ? invoke<T>(cmd, args) : (mock.call(cmd, args) as Promise<T>));
const on = <T,>(name: string, f: (t: T) => void) => { if (real) listen<T>(name, (e) => f(e.payload)); else mock.on(name, f as (x: unknown) => void); };
export const api = {
  /** Which of our windows this is. */
  label: real ? getCurrentWindow().label : mock.label,
  accent: () => call<string[]>('accent'),
  art: () => call<Art>('art'),
  artFind: (id: string) => call<string | null>('art_find', { id }),
  artPut: (id: string, by: string, picture: string | null) => call<void>('art_put', { id, by, picture }),
  artSearch: (term: string) => call<{ covers: Cover[]; trouble: string | null }>('art_search', { term }),
  artFetch: (url: string) => call<string>('art_fetch', { url }),
  artFile: () => call<string | null>('art_file'),
  artSettings: (s: { online?: boolean; key?: string }) => call<void>('art_settings', { online: null, key: null, ...s }),
  artKeyPage: () => call<void>('art_key_page'),
  minimize: () => (real ? getCurrentWindow().minimize() : void mock.log.push('minimize')),
  maximize: () => (real ? getCurrentWindow().toggleMaximize() : void mock.log.push('maximize')),
  drag: () => (real ? getCurrentWindow().startDragging() : void mock.log.push('drag')),
  close: () => call<void>('close_window'),
  snapshot: () => call<Snapshot>('snapshot'),
  save: (config: Config) => call<Config>('save', { config }),
  makeProfile: (from: { window?: number; program?: Program }) => call<string>('make_profile', { window: null, program: null, ...from }),
  act: (what: 'apply' | 'restore', to: { window?: number; profile?: string }) => call<void>('act', { what, window: null, profile: null, ...to }),
  icon: (path: string) => call<string | null>('icon', { path }),
  browse: () => call<Program | null>('browse'),
  tryMatch: (matching: Match) => call<{ trouble: string | null; windows: number[] }>('try_match', { matching }),
  pickArea: (rect: Rect | null, name: string) => call<void>('pick_area', { rect, name }),
  onPicked: (f: (r: Rect | null) => void) => on('area-picked', f),
  areaStart: () => call<[Area, number] | null>('area_start'),
  areaShow: () => call<void>('area_show'),
  areaMove: (rect: Rect | null) => call<void>('area_move', { rect }),
  onArea: (f: (m: [string, Rect | null]) => void) => on('area', f),
  areaDone: (rect: Rect | null) => call<void>('area_done', { rect }),
  offerStart: () => call<[Offer, Settings] | null>('offer_start'),
  offerShow: () => call<void>('offer_show'),
  offerAnswer: (what: 'go' | 'set' | 'never' | 'close') => call<void>('offer_answer', { what }),
  backups: () => call<{ file: string; profiles: number }[]>('backups'),
  restore: (file: string) => call<Config>('restore', { file }),
  exportFile: (profile?: string) => call<boolean>('export_file', { profile: profile ?? null }),
  importFile: () => call<{ config: Config; whole: boolean; count: number } | null>('import_file'),
  autostart: (on: boolean) => call<boolean>('set_autostart', { on }),
  restartAdmin: () => call<boolean>('restart_admin'),
  updateCheck: () => call<Found | null>('update_check'),
  updatePending: () => call<Found | null>('update_pending'),
  updateDismiss: (what: 'later' | 'skip' | 'never') => call<void>('update_dismiss', { what }),
  onUpdate: (f: (u: Found | null) => void) => on('update', f),
  updateInstall: () => call<void>('update_install'),
  ready: () => call<void>('ready'),
  onStatus: (f: (s: Status) => void) => on('status', f),
  onConfig: (f: (c: Config) => void) => on('config', f),
  onGoto: (f: (id: string) => void) => on('goto', f),
  onSay: (f: (t: string) => void) => on('say', f),
};
