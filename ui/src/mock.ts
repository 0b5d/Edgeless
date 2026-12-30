/** Stands in for the Windows side when the interface is opened in a normal browser. */
import { rehome, type Layout, type Open as ZoneOpen, type Status as ZoneStatus, type Zoning } from './zones/model';
import type { Config, Open, Profile, Program, Rect, Screen, Status } from './model';
const q = new URLSearchParams(location.search);
const svg = (w: number, h: number, x: string) => 'data:image/svg+xml;utf8,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${x}</svg>`);
const icon = (c: string, t: string) => svg(48, 48, `<rect x="3" y="3" width="42" height="42" rx="9" fill="${c}"/><text x="24" y="33" font-size="24" font-family="sans-serif" fill="white" text-anchor="middle">${t}</text>`);
const cover = (a: string, b: string, t = '') => svg(600, 900, `<rect width="600" height="900" fill="${a}"/><circle cx="410" cy="240" r="110" fill="${b}"/><path d="M0 620L180 420 330 600 460 470 600 640V900H0z" fill="${b}" opacity=".45"/><text x="40" y="840" font-size="60" font-family="sans-serif" fill="#fff">${t}</text>`);
const app = (exe: string, name: string, c: string): Program => ({ exe, name, path: `C:\\Games\\${name}\\${exe}`, icon: icon(c, name[0]) });
const base: Omit<Profile, 'id' | 'name' | 'matching' | 'app'> = { enabled: true, game: true, mode: 'modify', size: { kind: 'current' }, fit: 'fill', keepFrame: false, offsets: { left: 0, top: 0, right: 0, bottom: 0 }, crop: { left: 0, top: 0, right: 0, bottom: 0 }, cropGap: false, onTop: false, maximize: false, removeMenu: false, hideTaskbar: false, taskbarBack: true, mute: false, delay: 0, keepCursor: false, hideCursor: false, reverse: false, redraw: false, nudge: false, titleBar: false, inZones: false, barLook: { paint: 'app', color: '#10252f', range: 10 } };
const prof = (id: string, a: Program, more: Partial<Profile> = {}): Profile => ({ ...base, id, name: a.name, app: a, matching: { by: 'exe', text: a.exe }, ...more });
const middle: Rect = { x: 1280, y: 0, w: 2560, h: 1440 };
const screens: Screen[] = [
  { id: '\\\\.\\DISPLAY1', number: 1, primary: true, rect: { x: 0, y: 0, w: 3840, h: 1440 }, work: { x: 0, y: 0, w: 3840, h: 1392 } },
  { id: '\\\\.\\DISPLAY2', number: 2, primary: false, rect: { x: 3840, y: 0, w: 1920, h: 1080 }, work: { x: 3840, y: 0, w: 1920, h: 1040 } },
];
const apps = { quest: app('paperquest.exe', 'Paper Quest', '#7a4a9c'), ff: app('ffres.exe', 'Castle Story', '#31508f'), hook: app('skyracer.exe', 'Skyracer', '#b5822a'), long: app('islandfarm.exe', 'Island Farm (Demo)', '#2d7d46'), note: app('notepad.exe', 'Notepad', '#2f9bd6'), zen: app('browser.exe', 'Web Browser', '#e0573c') };
const lay = (id: string, name: string, w: number, h: number, key: number, z: [number, number, number, number][], gap = 0): Layout => ({ id, name, w, h, gap, rim: gap, key, across: false, zones: z.map(([x, y, a, b]) => ({ x: x / w, y: y / h, w: a / w, h: b / h })) });
const plainLook = { mode: 'default', bar: true, paint: 'app', color: '#10252f' } as const;
const zoning: Zoning = {
  on: !q.has('off'), asOne: false, across: '', screens: { wide: 'wide', side: 'full' },
  layouts: [lay('thirds', 'Three splits', 3840, 1440, 1, [[0, 0, 1280, 1440], [1280, 0, 1280, 1440], [2560, 0, 1280, 1440]]), lay('wide', '16:9 center', 3840, 1440, 2, [[0, 0, 640, 1440], [640, 0, 2560, 1440], [3200, 0, 640, 1440]]), lay('stack', 'Main and stack', 3840, 1440, 3, [[0, 0, 2560, 1440], [2560, 0, 1280, 720], [2560, 720, 1280, 720]]), lay('float', 'Floating 16:9', 3840, 1440, 4, [[0, 0, 960, 1440], [960, 180, 1920, 1080], [2880, 0, 960, 1440]]),
    lay('full', 'Whole screen', 1920, 1080, 1, [[0, 0, 1920, 1080]]), lay('halves', 'Halves', 1920, 1080, 2, [[0, 0, 960, 1080], [960, 0, 960, 1080]])],
  apps: q.has('noapps') ? [] : [{ ...plainLook, exe: 'browser.exe', name: 'Web Browser', path: apps.zen.path, homes: { wide: 1 } }, { ...plainLook, mode: 'borderless', exe: 'music.exe', name: 'Music Player', path: 'C:\\Apps\\music.exe', range: 18, homes: { wide: 2 } }],
  settings: { triggers: { button: true, doubleClick: true, winUp: true, top: true, opened: true, other: true }, zoneClick: { on: false, button: 'middle' }, shiftDrag: true, shiftFull: true, pick: 'center', tie: 'closest', again: 'restore', follow: 'home', reopen: 'listed', flash: true, sizes: true, range: 10, delay: 150, base: { ...plainLook }, square: false, squareBare: false, calm: true, keys: { on: true, ctrl: true, alt: true, shift: false, win: false }, swap: { on: true, ctrl: true, alt: false, shift: false, win: true, vk: 4, name: 'Middle click' }, undoOnQuit: false },
};
const zwin = (id: number, a: Program, title: string, zone: number | null): ZoneOpen => ({ id, title, exe: a.exe, path: a.path, zone, layout: zone === null ? null : 'wide' });
const zones: ZoneStatus = {
  screens: [{ id: 'wide', name: 'Ultrawide', full: screens[0].rect, work: screens[0].work, primary: true, scale: 1 }, { id: 'side', name: 'Side screen', full: q.has('portrait') ? { x: 3840, y: -300, w: 1080, h: 1920 } : screens[1].rect, work: q.has('portrait') ? { x: 3840, y: -300, w: 1080, h: 1920 } : screens[1].work, primary: false, scale: 1 }].slice(0, q.has('one') ? 1 : 2), desk: { x: 0, y: 0, w: 5760, h: 1392 }, ready: structuredClone(zoning.layouts),
  windows: q.has('looking') ? [] : [zwin(5, apps.zen, 'News - Web Browser', 1), zwin(4, apps.note, 'notes.txt - Notepad', 0), zwin(9, app('files.exe', 'Files', '#d99a1c'), 'Pictures', null)], last: null, looked: !q.has('looking'), refused: [], keysTaken: q.has('taken') ? [3] : [], swapTaken: q.has('taken'), fancyZones: q.has('fancy'), zonesApp: q.has('zonesapp'),
};
let config: Config = {
  zones: zoning,
  profiles: q.has('empty') ? [] : [prof('a', apps.quest), prof('b', apps.ff, { size: { kind: 'screen', id: q.has('gone') ? 'x' : screens[0].id } }), prof('c', apps.hook, { size: q.has('saved') ? { kind: 'saved', id: 'm' } : { kind: 'area', rect: middle }, ...(q.has('clone') ? { mode: 'clone' } : {}) }), prof('d', apps.long, { size: { kind: 'area', rect: { x: 0, y: 0, w: 1920, h: 1440 } }, fit: 'aspect' }), prof('e', apps.note, { game: false, enabled: false, size: { kind: 'area', rect: { x: 3840, y: 0, w: 1280, h: 1440 } } })],
  areas: q.has('saved') ? [{ id: 'm', name: 'Middle', rect: middle }, { id: 'l', name: 'Left side', rect: { x: 0, y: 0, w: 2560, h: 1440 } }, ...(q.has('tall') ? [{ id: 't', name: 'Tall top', rect: { x: 3840, y: 0, w: 1440, h: 1080 } }, { id: 'x', name: 'Across', rect: { x: 4000, y: 0, w: 2000, h: 1000 } }, { id: 'f', name: 'Fifth', rect: { x: 3840, y: 360, w: 1280, h: 720 } }] : [])] : [],
  settings: { theme: q.get('theme') ?? 'light', colors: q.has('neutral') ? 'neutral' : 'windows', auto: true, offer: true, ignored: q.has('ignored') ? [apps.zen] : [], hotkey: { on: true, ctrl: true, alt: true, shift: false, win: false, vk: 66, name: 'B' }, openInTray: false, closeToTray: true, pinned: false, autoUpdate: false, tellUpdates: true, skipVersion: '', seenVersion: q.has('updated') ? '' : '1.11.0', runAsAdmin: false, startFrom: '', hideSteamNote: false },
};
const win = (id: number, a: Program, title: string, profile: string | null, more: Partial<Open> = {}): Open => ({ id, title, exe: a.exe, path: a.path, profile, on: false, game: false, released: false, waiting: false, trouble: null, rect: { x: 300, y: 200, w: 1296, h: 759 }, client: [1280, 720], moved: null, ...more });
const newer = app('robotgarden.exe', 'Robot Garden', '#3e7c8a');
const status: Status = { screens, hotkeyOk: !q.has('nokey'), looked: !q.has('looking'), front: 0, windows: q.has('empty') ? [win(5, apps.zen, 'News — Web Browser', null)] : [
  win(1, apps.hook, 'Skyracer - FPS: 60.00', 'c', { on: !q.get('trouble') || q.get('trouble') === 'fights', game: true, trouble: (q.get('trouble') as never) ?? null }), win(2, apps.quest, 'Paper Quest', 'a', { game: true, released: true }), win(3, newer, 'Robot Garden', null, { game: true }), win(4, apps.note, 'notes.txt - Notepad', 'e'), win(5, apps.zen, 'News — Web Browser', null)] };
const art = { online: !q.has('offline'), hasKey: q.has('key'), items: {} as Record<string, { by: string; data: string | null }> };
const ears: Record<string, ((x: unknown) => void)[]> = {};
const tell = (name: string, x: unknown) => ears[name]?.forEach((f) => f(x));
const chan = 'BroadcastChannel' in window ? new BroadcastChannel('edgeless-mock') : null;
chan?.addEventListener('message', (e) => tell(e.data[0], e.data[1]));
const found = { version: '1.11.0', notes: ['A first change that came with it.', 'And a second one.'] };
export const mock = {
  label: q.get('view') ?? 'main', log: [] as unknown[], tell, get config() { return config; }, status,
  on: (n: string, f: (x: unknown) => void) => { (ears[n] ??= []).push(f); },
  async call(cmd: string, a: Record<string, any> = {}): Promise<unknown> {
    mock.log.push([cmd, structuredClone(a)]);
    switch (cmd) {
      case 'snapshot': return structuredClone({ config, zones, status, autostart: false, admin: q.has('admin'), steam: !q.has('nosteam'), version: '1.11.0', goto: q.get('goto') });
      case 'save': config = structuredClone(a.config); return config;
      case 'update_check': if (q.has('nowifi')) throw 'Couldn’t reach the update site. Check your internet connection.'; return q.has('update') ? found : null;
      case 'update_pending': return q.has('update') ? found : null;
      case 'update_dismiss': tell('update', null); return null;
      case 'update_install': return null;
      case 'accent': return ['#a9c7db', '#8bb3cd', '#5f93b5', '#3a6480', '#2d4f66', '#213b4d', '#152733'];
      case 'art': return structuredClone(art);
      case 'art_find': await new Promise((r) => setTimeout(r, 80)); return ({ a: cover('#3b2350', '#e0a13a', 'PAPER'), b: cover('#12264f', '#8fb7e8', 'CASTLE') } as Record<string, string>)[a.id] ?? null;
      case 'art_put': art.items[a.id] = { by: a.by, data: a.picture }; return;
      case 'art_search': return { covers: [1, 2, 3, 4, 5].map((n) => ({ url: 'u' + n, thumb: cover('#23404f', '#e0a13a', 'ART ' + n), game: a.term, by: n < 3 ? '' : 'someone' })), trouble: null };
      case 'art_fetch': return cover('#23404f', '#e0a13a', a.url);
      case 'art_file': return cover('#5a2323', '#f0dcae', 'MINE');
      case 'art_settings': if (a.key !== null) art.hasKey = !!a.key; if (a.online !== null) art.online = a.online; return;
      case 'icon': return Object.values(apps).concat(newer).find((x) => x.path === a.path)?.icon ?? null;
      case 'browse': return app('chosen.exe', 'Chosen App', '#884422');
      case 'make_profile': {
        const w = status.windows.find((x) => x.id === a.window), p = a.program ?? Object.values(apps).concat(newer).find((x) => x.exe === w?.exe);
        const id = 'n' + config.profiles.length;
        config = { ...config, profiles: [...config.profiles, prof(id, p, { game: !!w?.game })] };
        if (w) { w.profile = id; w.released = true; }
        tell('config', structuredClone(config)); tell('status', structuredClone(status));
        return id;
      }
      case 'act': for (const w of status.windows) if (w.id === a.window || (a.profile && w.profile === a.profile)) { w.on = a.what === 'apply'; w.released = !w.on; w.moved = null; } tell('status', structuredClone(status)); return;
      case 'try_match': try { const m = a.matching, r = m.by.endsWith('Pattern') ? new RegExp(m.text, 'i') : null; if (r && !m.text) throw new Error('Type a pattern first'); return { trouble: null, windows: status.windows.filter((w) => (m.by === 'exe' ? w.exe === m.text.toLowerCase() : m.by === 'title' ? w.title.toLowerCase() === m.text.toLowerCase() : r!.test(m.by === 'titlePattern' ? w.title : w.path))).map((w) => w.id) }; } catch (e) { return { trouble: String(e), windows: [] }; }
      case 'pick_area': setTimeout(() => tell('area-picked', { x: 1000, y: 0, w: 3120, h: 1440 }), 100); return;
      case 'area_start': {
        // One screen the size of this browser window, or two next to each other.
        const w = Math.round(innerWidth * devicePixelRatio), h = Math.round(innerHeight * devicePixelRatio), n = Number(mock.label.split('-')[1]);
        const two = [0, 1].map((i) => ({ id: 's' + i, number: i + 1, primary: i === 0, rect: { x: i * w, y: 0, w, h }, work: { x: i * w, y: 0, w, h } }));
        return [{ rect: q.has('blank') ? null : { x: Math.round(w / 4), y: Math.round(h / 8), w: Math.round(w / 2), h: Math.round(h / 2) }, screens: q.has('one') ? two.slice(0, 1) : two, others: [{ x: 0, y: 0, w: 333, h }], name: 'Skyracer' }, n];
      }
      case 'area_move': chan?.postMessage(['area', ['other', a.rect]]); return;
      case 'offer_start': return [{ id: 3, app: newer }, structuredClone(config.settings)];
      case 'backups': return [{ file: '2026-12-28 13-02-10.json', profiles: 5 }, { file: '2026-12-27 21-40-12.json', profiles: 4 }];
      case 'restore': return config;
      case 'export_file': return true;
      case 'import_file': return { config, whole: false, count: 1 };
      case 'set_autostart': return a.on;
      case 'to_zone': for (const w of status.windows) if (w.profile === a.profile) { w.on = true; w.released = false; w.moved = { kind: 'zone', layout: a.layout, zone: a.zone, screen: a.screen }; } tell('status', structuredClone(status)); return;
      case 'zone_act': if (a.what === 'closeZones') { zones.zonesApp = false; tell('zones', structuredClone(zones)); } return;
      case 'program': return { exe: a.path.split('\\').pop(), name: a.path.split('\\').at(-2), path: a.path };
      case 'fancy_read': if (q.has('nofancy') && !a.file) throw 'none'; return { file: 'custom-layouts.json', found: [{ have: false, layout: lay('fz-1', 'Work', 3840, 1440, 0, [[0, 0, 960, 1440], [960, 0, 1920, 1440], [2880, 0, 960, 720], [2880, 720, 960, 720]], 16) }, { have: false, layout: lay('fz-2', 'Video and chat', 3840, 1440, 0, [[0, 0, 2880, 1440], [2880, 0, 960, 1440]]) }, { have: true, layout: lay('fz-3', 'Thirds', 3840, 1440, 0, [[0, 0, 1280, 1440], [1280, 0, 1280, 1440], [2560, 0, 1280, 1440]]) }] };
      case 'fancy_file': return 'C:\\Other\\custom-layouts.json';
      case 'fancy_bring': config = { ...config, zones: { ...config.zones, layouts: [...config.zones.layouts, ...a.layouts], apps: rehome(config.zones.apps, '', []) } }; return structuredClone(config);
      case 'draw_start': return { layout: q.get('layout') ?? 'wide', area: screens[0].work, full: screens[0].rect, name: 'Ultrawide' };
      case 'restart_admin': return true;
    }
  },
};
(window as never as { mock: typeof mock }).mock = mock;
