import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';
import { api } from '../api';
import { type Config, keyText, type Open as Window, type Profile as Own } from '../model';
import { AppIcon, Choice, HotkeyBox, Icon, Menu, Modal, Rule, TabIcon, Toggle } from '../parts';
import { Board } from './Board';
import { Mini, Paints, paintOf, Picking, ProgIcon, Reach, Slider } from './bits';
import { arrange, lengths } from './desk';
import { bottom, named, plain, type Rect, right } from './geometry';
import { Import } from './Import';
import { freeName, type Keys, keyName, usualSwap, type Layout, layoutsFor, type Look, type Mode, newId, type Profile, type Program, ratio, rehome, type Settings, type Status, suits, type Zoning } from './model';
import { Docks, Numbers, Shapes, Steps, Tools, useHistory, useZones } from './Tools';

type Tab = 'layout' | 'apps' | 'max' | 'swap';
const TABS: [Tab, string][] = [['layout', 'Layout'], ['apps', 'Apps'], ['max', 'Maximizing'], ['swap', 'Options']];
type Way = Mode | 'bar';
const MODES: [Way, string, string][] = [['default', 'Keep its title bar', 'It looks the way it always does.'], ['borderless', 'Borderless', 'Only its contents, and nothing slides over them.'], ['bar', 'Borderless + title on hover', 'Only its contents. A slim title bar appears when the mouse touches the top edge.'], ['alone', 'Leave it alone', 'Maximizing fills the whole screen, as if zones were off.']];
const wayOf = (l: Look): Way => (l.mode === 'borderless' && l.bar ? 'bar' : l.mode), lookOf = (w: Way): Partial<Look> => (w === 'bar' ? { mode: 'borderless', bar: true } : w === 'borderless' ? { mode: w, bar: false } : { mode: w });
const Opt = ({ name, note, children }: { name: string; note?: ComponentChildren; children: ComponentChildren }) => <div class="opt"><div><b>{name}</b>{note && <small>{note}</small>}</div>{children}</div>;

/** Borderless profiles, for the ones that can go to zones. */
type Roaming = { auto: boolean; profiles: Own[]; open: Window[]; allow: (id: string, x: { inZones?: boolean; titleBar?: boolean }) => void; show: (id: string) => void };
export function ZonesPage({ config, status, open: windows, roam, openProfile, keep, take, say, bar, notices }: { open: Window[]; roam: (id: string, x: { inZones?: boolean; titleBar?: boolean }) => void; openProfile: (id: string) => void; config: Config; status: Status; keep: (z: Zoning) => void; take: (c: Config, text: string) => void; say: (t: string, undo?: () => void) => void; bar: ComponentChildren; notices: ComponentChildren }) {
  const zoning = config.zones, s = zoning.settings;
  const { store, undo, redo } = useHistory(zoning, keep);
  const [tab, setTab] = useState<Tab>('layout');
  const [sid, setSid] = useState(() => status.screens.find((q) => q.primary)?.id ?? '');
  const [open, setOpen] = useState<Record<string, string>>({});
  const [close, setClose] = useState(false), [more, setMore] = useState(false), [bringing, setBringing] = useState(false);
  const [live, setLive] = useState<Rect[] | null>(null);
  const desk = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState({ w: 600, h: 300 });
  useEffect(() => { const el = desk.current; if (!el) return; const o = new ResizeObserver(() => setRoom({ w: el.clientWidth, h: el.clientHeight })); o.observe(el); return () => o.disconnect(); }, [tab, !status.screens.length]);

  const many = status.screens.length > 1, one = zoning.asOne && many, screen = status.screens.find((q) => q.id === sid) ?? status.screens.find((q) => q.primary) ?? status.screens[0];
  const key = one ? '*' : screen?.id ?? '', full = one ? status.desk : screen?.full ?? { x: 0, y: 0, w: 1920, h: 1080 }, work = one ? status.desk : screen?.work ?? full;
  const using = one ? zoning.across : zoning.screens[key];
  const list = layoutsFor({ ...zoning, asOne: one }, full), others = one ? [] : zoning.layouts.filter((l) => !l.hidden && !l.across && !suits(l, full));
  const layout = zoning.layouts.find((l) => l.id === open[key] && l.across === one) ?? zoning.layouts.find((l) => l.id === using) ?? list[0];
  const z = useZones(zoning, layout, work, store);
  const show = (id: string) => { setOpen((o) => ({ ...o, [key]: id })); setTab('layout'); };
  const patch = (p: Partial<Layout>, tag?: string) => layout && store({ ...zoning, layouts: zoning.layouts.map((l) => (l.id === layout.id ? { ...l, ...p } : l)) }, tag);
  const set = (x: Partial<Settings>, tag?: string) => store({ ...zoning, settings: { ...s, ...x } }, tag);
  const use = (l: Layout) => store(one ? { ...zoning, across: l.id } : { ...zoning, screens: { ...zoning.screens, [key]: l.id } });

  // Undo with the keyboard, as in any editor.
  useEffect(() => {
    const f = (e: KeyboardEvent) => { if (!e.ctrlKey || e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return; const back = e.key === 'z' && !e.shiftKey, on = e.key === 'y' || (e.key.toLowerCase() === 'z' && e.shiftKey); if (back || on) { e.preventDefault(); (back ? undo : redo)?.(); } };
    addEventListener('keydown', f); return () => removeEventListener('keydown', f);
  });

  const make = (from?: Layout) => {
    const l: Layout = { id: newId(), name: freeName(zoning, from ? `${from.name} copy` : 'New layout'), w: full.w, h: full.h, zones: from ? structuredClone(from.zones) : [{ x: 0, y: 0, w: 1, h: 1 }], gap: from?.gap ?? 0, rim: from?.rim ?? 0, key: 0, across: one };
    store({ ...zoning, layouts: [...zoning.layouts, l] }); show(l.id);
  };
  /** Without some layouts, every screen still has one. Null if one would be left with nothing. */
  const without = (ids: string[], layouts: Layout[]): Zoning | null => {
    const left = layouts.filter((l) => !l.hidden && !ids.includes(l.id));
    const other = (w: number, h: number) => left.find((l) => !l.across && suits(l, { w, h }));
    const screens = { ...zoning.screens };
    for (const [q, l] of Object.entries(screens)) if (ids.includes(l)) { const real = status.screens.find((x) => x.id === q), next = real ? other(real.full.w, real.full.h) : undefined; if (next) screens[q] = next.id; else if (real) return null; else delete screens[q]; }
    const across = ids.includes(zoning.across) ? left.find((l) => l.across)?.id ?? '' : zoning.across;
    if (one && !across) return null;
    return { ...zoning, layouts, screens, across };
  };
  const LAST = one ? 'This is the only layout for all screens together' : 'It’s the only layout left for one of your screens, and that needs one';
  const drop = (gone: Layout) => {
    const before = zoning, next = without([gone.id], zoning.layouts.filter((l) => l.id !== gone.id));
    if (!next) return say(LAST);
    store({ ...next, apps: rehome(zoning.apps, gone.id, []) });
    say(`Deleted ${gone.name}${status.ready.some((l) => l.id === gone.id) ? '. Options can bring it back' : ''}`, () => store(before));
  };
  /** The ready-made ones: shown or not, and back to how they came. */
  const ready = {
    show: (l: Layout, on: boolean) => {
      const mine = zoning.layouts.find((x) => x.id === l.id);
      if (on) return store(mine ? { ...zoning, layouts: zoning.layouts.map((x) => (x === mine ? { ...x, hidden: false } : x)) } : { ...zoning, layouts: [...zoning.layouts, l] });
      const next = without([l.id], zoning.layouts.map((x) => (x.id === l.id ? { ...x, hidden: true } : x)));
      if (next) store(next); else say(LAST);
    },
    all: (on: boolean) => {
      if (on) return store({ ...zoning, layouts: [...zoning.layouts.map((x) => ({ ...x, hidden: false })), ...status.ready.filter((l) => !zoning.layouts.some((x) => x.id === l.id))] });
      const ids = status.ready.map((l) => l.id), next = without(ids, zoning.layouts.map((x) => (ids.includes(x.id) ? { ...x, hidden: true } : x)));
      if (next) store(next); else say('Make or import a layout for each screen first, so there’s something left to use');
    },
    restore: () => {
      const before = zoning;
      let layouts = zoning.layouts.map((x) => { const l = status.ready.find((q) => q.id === x.id); return l ? { ...l, hidden: false } : x; });
      for (const l of status.ready) if (!layouts.some((x) => x.id === l.id)) layouts = [...layouts, l];
      store({ ...zoning, layouts });
      say('The ready-made layouts are back to how they came', () => store(before));
    },
  };
  /** Another order in the list. The rest of the layouts keep their places. */
  const sort = (ids: string[]) => { const spots = zoning.layouts.map((l, i) => (ids.includes(l.id) ? i : -1)).filter((i) => i >= 0), layouts = zoning.layouts.slice(); ids.forEach((id, n) => { layouts[spots[n]] = zoning.layouts.find((l) => l.id === id)!; }); store({ ...zoning, layouts }); };
  const together = (on: boolean) => {
    if (!on) return store({ ...zoning, asOne: false });
    if (zoning.layouts.some((l) => l.across)) return store({ ...zoning, asOne: true, across: zoning.across || zoning.layouts.find((l) => l.across)!.id });
    // To start with: every zone every screen has now.
    const d = status.desk, zones = status.screens.flatMap((q) => { const l = zoning.layouts.find((x) => x.id === zoning.screens[q.id]); return l ? plain(l.zones, q.work).map((r) => ({ x: (r.x + q.work.x - d.x) / d.w, y: (r.y + q.work.y - d.y) / d.h, w: r.w / d.w, h: r.h / d.h })) : []; });
    const l: Layout = { id: newId(), name: freeName(zoning, 'All screens'), w: d.w, h: d.h, zones, gap: 0, rim: 0, key: 1, across: true };
    store({ ...zoning, layouts: [...zoning.layouts, l], asOne: true, across: l.id });
  };

  // ---------------------------------------------------------------- the screens, drawn to scale
  const a = arrange(status.screens, Math.max(160, room.w - 84), Math.max(80, room.h - 74), !one && close && many ? key : null, one);
  // As high as the screens need at this width, if the window has that much.
  const tall = arrange(status.screens, Math.max(160, room.w - 84), 9999, !one && close && many ? key : null, one).high + 104;
  const names = (id: string, i: number) => [...new Set([...status.windows.filter((w) => w.layout === id && w.zone === i).map((w) => zoning.apps.find((p) => p.exe === w.exe)?.name ?? w.title.split(' - ').pop()!), ...zoning.apps.filter((p) => p.homes[id] === i).map((p) => p.name)])];
  const inside = (l: Layout) => (i: number, r: Rect) => { const n = l.zones[i] ? names(l.id, i) : [], w = r.w * a.k, h = r.h * a.k; return <>{w > 18 && h > 20 && <span class="big">{i + 1}</span>}{s.sizes && w > 78 && h > 46 && <span class="size">{r.w} × {r.h}</span>}{w > 62 && h > 74 && n.length > 0 && <span class="who">{n.slice(0, 2).join(', ')}{n.length > 2 ? ` +${n.length - 2}` : ''}</span>}</>; };
  const drawn = live ?? z.rects;
  const Measures = ({ wx, wy, side }: { wx: number; wy: number; side: 'l' | 'r' | null }) => s.sizes ? <>
    {lengths(drawn, work, false).map((d) => { const w = d.len * a.k; return <div key={'w' + d.at} class="zlen" style={{ left: `${wx + d.at * a.k}px`, top: `${wy + (bottom(full) - work.y) * a.k + 7}px`, width: `${w}px` }}><i />{w > 34 && <span>{d.len}</span>}</div>; })}
    {side && lengths(drawn, work, true).length > 1 && lengths(drawn, work, true).map((d) => { const h = d.len * a.k; return <div key={'h' + d.at} class={'zlen up ' + side} style={{ top: `${wy + d.at * a.k}px`, left: `${side === 'l' ? wx - 36 : wx + (right(full) - work.x) * a.k + 8}px`, height: `${h}px` }}><i />{h > 18 && <span>{d.len}</span>}</div>; })}
  </> : null;
  const board = layout && <Board size={work} k={a.k} zones={layout.zones} gap={layout.gap} rim={layout.rim} pick={z.pick} setPick={z.setPick} edit={z.edit} live={setLive} inside={inside(layout)} />;
  const sel = z.one >= 0 ? z.rects[z.one] : null;

  const drag = useSort(list.map((l) => l.id), sort);
  const row = (l: Layout, at?: number) => <li key={l.id} class={drag.id === l.id ? 'held' : ''} data-sort={at === undefined ? undefined : l.id}><button class={'prof zlay' + (l.id === layout?.id ? ' open' : '')} aria-current={l.id === layout?.id ? 'page' : undefined} title={l.name} onClick={() => { if (!drag.moved()) show(l.id); }} onPointerDown={at === undefined ? undefined : (e) => drag.start(e, l.id)} onKeyDown={at === undefined ? undefined : (e) => drag.key(e, l.id)}>
    <span class="mini-box"><Mini zones={l.zones} w={l.w} h={l.h} room={44} tall={34} /></span><span class="grow"><b>{l.name}</b><small>{l.id === using ? 'In use' : `${l.zones.length} ${l.zones.length === 1 ? 'zone' : 'zones'}`}</small></span>{l.key > 0 && s.keys.on && <kbd title={keyName(s.keys, l.key)}>{l.key}</kbd>}</button>
    <span class="tools"><button aria-label={`Delete ${l.name}`} title="Delete this layout" onClick={() => drop(l)}><Icon name="minus" /></button></span></li>;
  const where = one ? 'all screens' : screen?.name ?? 'this screen';

  return <>
    <nav class="side" aria-label="Layouts">
      <div class="heading"><h2>Zones</h2><button class="add" aria-label="New layout" title="New layout" onClick={() => make()}><Icon name="plus" /></button></div>
      <ul>
        {many && <li class="group-name">{one ? 'For all screens' : `For ${screen?.name}`}</li>}
        {drag.order.map((id, i) => { const l = list.find((x) => x.id === id); return l && row(l, i); })}
        <li><button class="bring" onClick={() => setBringing(true)}><Icon name="import" />Import from FancyZones</button></li>
        {others.length > 0 && <li><button class="link others" aria-expanded={more} onClick={() => setMore(!more)}>{more ? 'Hide' : 'Show'} {others.length} for other screens</button></li>}
        {more && others.map((l) => row(l))}
      </ul>
    </nav>
    <section class="mode" aria-label="Zones on or off">
      <p>{zoning.on ? 'Maximizing fills a zone' : 'Maximizing works as usual'}</p>
      <Choice label="Zones" value={zoning.on ? 'on' : 'off'} options={[['on', 'On'], ['off', 'Off']]} set={(v) => keep({ ...zoning, on: v === 'on' })} />
    </section>

    <main>
      <div class="scroll first zpage">
        {notices}
        {!zoning.on && <div class="ask" role="status"><div><b>Zones are off</b><p>Turn them on, and maximizing a window fills its zone instead of the whole screen.</p></div><div class="btns"><button class="main" onClick={() => keep({ ...zoning, on: true })}>Turn on</button></div></div>}
        {zoning.on && status.zonesApp && <div class="ask" role="alert"><div><b>The separate Zones app is running too</b><p>Both would move the same windows. Edgeless does everything it did.</p></div><div class="btns"><button class="plain" onClick={() => api.zoneAct('closeZones').catch((e) => say(String(e)))}>Close Zones</button></div></div>}
        {zoning.on && status.fancyZones && <div class="ask" role="status"><div><b>FancyZones is running too</b><p>Both react to Shift + drag. Turn off FancyZones in PowerToys, or Shift + drag under Maximizing.</p></div></div>}
        <div class="editor">
          <div class="types tabs" role="tablist" aria-label="Zones">{TABS.map(([id, name]) => <button key={id} role="tab" aria-selected={tab === id} aria-checked={tab === id} onClick={() => setTab(id)}><TabIcon name={id} />{name}</button>)}</div>
          {tab === 'layout' && <section class="card plan-card"><h2>{one ? 'All screens as one' : many && close ? screen?.name : 'Your screens'}<span class="btns"><Steps undo={undo} redo={redo} /><button class="plain" disabled={!layout || !screen} title="Draw the zones at their real size, over your windows" onClick={() => layout && api.drawOpen(layout.id, screen?.id ?? '').catch((e) => say(String(e)))}><Icon name="desktop" />Edit on screen</button>{many && <Menu label="Screens" items={[...(one ? [] : [{ name: close ? 'Show all screens' : 'Show only this screen', run: () => setClose(!close) }]), { name: one ? 'Separate layout for each screen' : 'Treat all screens as one', run: () => together(!one) }]} />}</span></h2>
            <div class="zdesk" ref={desk} style={{ height: `clamp(230px, ${Math.round(tall)}px, max(230px, 100vh - 366px))` }}><div class="zplan" style={{ width: `${a.wide}px`, height: `${a.high}px` }}>
              {one && layout && (() => { const wx = (work.x - a.x0) * a.k, wy = (work.y - a.y0) * a.k; return <>
                {a.placed.map(({ s: q, x, y }) => <div key={q.id} class="zscreen" style={{ left: `${x}px`, top: `${y}px`, width: `${q.full.w * a.k}px`, height: `${q.full.h * a.k}px` }} />)}
                <div class="zspot" style={{ left: `${wx}px`, top: `${wy}px` }}>{board}</div><Measures wx={wx} wy={wy} side={null} /></>; })()}
              {!one && a.placed.map(({ s: q, x, y }) => {
                const on = q.id === key, l = zoning.layouts.find((x2) => x2.id === (open[q.id] ?? zoning.screens[q.id])), wx = x + (q.work.x - q.full.x) * a.k, wy = y + (q.work.y - q.full.y) * a.k, w = q.full.w * a.k;
                const free = (left: boolean) => !a.placed.some((o) => o.s !== q && (left ? o.x < x : o.x > x) && o.y < y + q.full.h * a.k && o.y + o.s.full.h * a.k > y);
                return <div key={q.id}>
                  <div class={'zlabel' + (on ? ' on' : '')} style={{ left: `${x}px`, top: `${y - 24}px`, width: `${Math.max(w, 96)}px` }}><b>{q.name}</b>{w > 250 && <span>{q.full.w} × {q.full.h}, {ratio(q.full.w, q.full.h)}</span>}</div>
                  <div class={'zscreen' + (on ? ' on' : '')} style={{ left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${q.full.h * a.k}px` }} />
                  {on ? <><div class="zspot" style={{ left: `${wx}px`, top: `${wy}px` }}>{board}</div><Measures wx={wx} wy={wy} side={free(false) ? 'r' : free(true) ? 'l' : null} /></>
                    : <button class="zother" style={{ left: `${wx}px`, top: `${wy}px`, width: `${q.work.w * a.k}px`, height: `${q.work.h * a.k}px` }} aria-label={`Layouts of ${q.name}`} title={`Layouts of ${q.name}`} onClick={() => setSid(q.id)}>{l && plain(l.zones, q.work).map((r, i) => <i key={i} style={{ left: `${r.x * a.k}px`, top: `${r.y * a.k}px`, width: `${r.w * a.k}px`, height: `${r.h * a.k}px` }}>{r.w * a.k > 22 && r.h * a.k > 24 ? i + 1 : ''}</i>)}</button>}
                </div>;
              })}
            </div></div>
            <Tools z={z} />
            <p class="note">{z.pick.length > 1 ? `${z.pick.length} zones chosen.` : sel ? 'Drag to move it, or pull a side. Ctrl keeps its shape, Alt leaves its neighbors where they are.' : 'Click a zone to change it, or draw a new one on an empty spot. Shift + click chooses several.'}</p>
          </section>}
          {tab === 'apps' && <Apps zoning={zoning} status={status} store={store} one={one} say={say} own={{ auto: config.settings.auto, profiles: config.profiles, open: windows, allow: roam, show: openProfile }} />}
          {tab === 'max' && <Maximizing s={s} set={set} />}
          {tab === 'swap' && <Options zoning={zoning} set={set} status={status} say={say} ready={ready} />}
        </div>
      </div>
    </main>

    <aside aria-label={layout?.name ?? 'Zones'}>
      <div class="bar">{layout && <Menu label="More for this layout" items={[{ name: 'Duplicate', run: () => make(layout) }, { name: 'Import from FancyZones', run: () => setBringing(true) }, { name: 'Delete', run: () => drop(layout) }]} />}{bar}</div>
      {layout ? <>
        <div class="zabout"><Mini zones={layout.zones} w={layout.w} h={layout.h} room={272} tall={sel ? 60 : 96} hot={z.one >= 0 ? z.one : null} />
          <LayoutName key={layout.id} value={layout.name} set={(name) => patch({ name })} /><p class="on"><i class={'lamp' + (layout.id === using && zoning.on ? '' : ' out')} />{layout.id !== using ? 'Not in use' : zoning.on ? `In use on ${where}` : `Chosen for ${where}`}</p></div>
        {sel && tab === 'layout' && <div class="zsel"><h3>Zone {z.one + 1}{named(sel) && <small>{named(sel)}</small>}</h3><Numbers layout={layout} z={z} size={work} /><Shapes layout={layout} z={z} /><Docks z={z} /><Here zoning={zoning} layout={layout} zone={z.one} store={store} /></div>}
        <div class="rules">
          <Rule label="Shortcut" note="Switches the screen your mouse is on to this layout. The number is its place in the list: drag it up or down to change it. Which keys go with it is under Options."><b class="value">{s.keys.on && layout.key > 0 ? keyName(s.keys, layout.key) : 'None'}</b></Rule>
          <div class="rule"><Slider label="Space between zones" value={layout.gap} min={0} max={48} set={(gap) => patch({ gap }, 'gap')} /></div>
          <div class="rule"><Slider label="Space around the edge" value={layout.rim} min={0} max={48} set={(rim) => patch({ rim }, 'rim')} /></div>
        </div>
        <span class="push" />
        <div class="keep"><p class="state" role="status">{layout.id === using ? 'Changes show right away' : 'Changes are saved'}</p>
          <button class="plain" disabled={!zoning.on} title="Show the zones on your screens for a moment" onClick={() => api.zoneAct('flash')}>Show zones</button>
          <button class="main" disabled={layout.id === using} onClick={() => use(layout)}>{layout.id === using ? 'In use' : 'Use this layout'}</button></div>
      </> : <div class="empty"><p>Looking for your screens…</p></div>}
    </aside>
    {bringing && <Import config={zoning} status={status} close={() => setBringing(false)} done={(c, n) => { setBringing(false); take(c, `Brought in ${n} ${n === 1 ? 'layout' : 'layouts'}`); }} />}
  </>;
}

/** Dragging the rows of a list up and down. Alt with an arrow key does the same. */
function useSort(ids: string[], done: (ids: string[]) => void) {
  const [held, setHeld] = useState<{ id: string; order: string[] } | null>(null), moved = useRef(0);
  const start = (e: PointerEvent, id: string) => {
    if (e.button !== 0 || ids.length < 2) return;
    const y0 = e.clientY, list = (e.currentTarget as HTMLElement).closest('ul')!;
    let order = ids, on = false;
    const move = (m: PointerEvent) => {
      if (!on && Math.abs(m.clientY - y0) < 6) return;
      on = true;
      // The row it's over makes room once the mouse is past its middle.
      const rows = [...list.querySelectorAll<HTMLElement>('[data-sort]')].filter((r) => r.dataset.sort !== id), at = rows.filter((r) => { const b = r.getBoundingClientRect(); return m.clientY > b.top + b.height / 2; }).length;
      const rest = order.filter((x) => x !== id), next = [...rest.slice(0, at), id, ...rest.slice(at)];
      order = next; setHeld({ id, order });
      const box = list.getBoundingClientRect(); if (m.clientY < box.top + 24) list.scrollBy(0, -12); else if (m.clientY > box.bottom - 24) list.scrollBy(0, 12);
    };
    const end = (good: boolean) => { removeEventListener('pointermove', move); removeEventListener('pointerup', up); removeEventListener('pointercancel', no); removeEventListener('keydown', esc, true); setHeld(null); if (on) { moved.current = Date.now(); if (good && order.some((x, i) => x !== ids[i])) done(order); } };
    const up = () => end(true), no = () => end(false), esc = (k: KeyboardEvent) => { if (k.key === 'Escape') { k.stopPropagation(); end(false); } };
    addEventListener('pointermove', move); addEventListener('pointerup', up); addEventListener('pointercancel', no); addEventListener('keydown', esc, true);
  };
  const key = (e: KeyboardEvent, id: string) => { const d = e.altKey ? { ArrowUp: -1, ArrowDown: 1 }[e.key] : undefined, i = ids.indexOf(id); if (!d || i + d < 0 || i + d >= ids.length) return; e.preventDefault(); const next = ids.slice(); next.splice(i, 1); next.splice(i + d, 0, id); done(next); };
  return { order: held?.order ?? ids, id: held?.id, start, key, moved: () => Date.now() - moved.current < 150 };
}

const LayoutName = ({ value, set }: { value: string; set: (n: string) => void }) => {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  return <label class="name"><input class="title" value={text} aria-label="Name of this layout" maxLength={60} spellcheck={false} onInput={(e) => setText(e.currentTarget.value)} onBlur={() => { const t = text.trim(); if (t && t !== value) set(t); else setText(value); }} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); if (e.key === 'Escape') { setText(value); } }} /><Icon name="pen" /></label>;
};

/** The apps that always go to this zone. */
function Here({ zoning, layout, zone, store }: { zoning: Zoning; layout: Layout; zone: number; store: (z: Zoning) => void }) {
  const mine = zoning.apps.filter((p) => p.homes[layout.id] === zone), rest = zoning.apps.filter((p) => p.homes[layout.id] !== zone);
  const send = (p: Profile, to: number | null) => store({ ...zoning, apps: zoning.apps.map((x) => { if (x.exe !== p.exe) return x; const { [layout.id]: _, ...h } = x.homes; return { ...x, homes: to === null ? h : { ...h, [layout.id]: to } }; }) });
  if (!zoning.apps.length) return null;
  return <div class="zhere">{mine.map((p) => <span class="app" key={p.exe}><ProgIcon {...p} />{p.name}<button aria-label={`Don’t send ${p.name} here`} title="Don’t send it here" onClick={() => send(p, null)}><Icon name="x" /></button></span>)}
    {rest.length > 0 && <select value="" aria-label="Always send an app here" onChange={(e) => { const p = rest.find((x) => x.exe === e.currentTarget.value); e.currentTarget.value = ''; if (p) send(p, zone); }}><option value="">Always send an app here…</option>{rest.map((p) => <option key={p.exe} value={p.exe}>{p.name}</option>)}</select>}</div>;
}

function Apps({ zoning, status, store, one, say, own }: { own: Roaming; zoning: Zoning; status: Status; store: (z: Zoning, tag?: string) => void; one: boolean; say: (t: string, undo?: () => void) => void }) {
  const [view, setView] = useState(''), [adding, setAdding] = useState(false);
  /** Every borderless profile that has a say. One that's off leaves its app to zones, like any other. */
  const listed = own.profiles.filter((q) => q.enabled || q.inZones), mine = listed.find((q) => 'own:' + q.id === view), has = (exe: string) => own.profiles.find((q) => q.matching.by === 'exe' && q.matching.text.toLowerCase().replace(/(\.exe)?$/, '.exe') === exe.toLowerCase());
  const apps = zoning.apps.filter((x) => { const q = has(x.exe); return !q || !(q.inZones || (q.enabled && own.auto)); });
  const s = zoning.settings, p = apps.find((x) => x.exe === view), look: Look = p ?? s.base;
  const patch = (exe: string, x: Partial<Profile>, tag?: string) => store({ ...zoning, apps: zoning.apps.map((q) => (q.exe === exe ? { ...q, ...x } : q)) }, tag);
  const paint = (x: Partial<Look>, tag?: string) => (p ? patch(p.exe, x, tag) : store({ ...zoning, settings: { ...s, base: { ...s.base, ...x } } }, tag));
  const make = (g: Program) => { setAdding(false); const exe = g.exe.toLowerCase(), q = has(exe); if (q && listed.includes(q)) { setView('own:' + q.id); return say(`${q.name} is in the list already, with its profile`); } if (!zoning.apps.some((x) => x.exe === exe)) store({ ...zoning, apps: [...zoning.apps, { ...s.base, exe, name: g.name, path: g.path, homes: {} }] }); setView(exe); };
  const drop = (q: Profile) => { const before = zoning; store({ ...zoning, apps: zoning.apps.filter((x) => x !== q) }); setView(''); say(`${q.name} follows “Every other app” again`, () => store(before)); };
  const home = (q: Profile, l: Layout, i: number) => { const { [l.id]: now, ...rest } = q.homes; patch(q.exe, { homes: now === i ? rest : { ...rest, [l.id]: i } }); };
  const range = p?.range ?? s.range;
  const groups = (one ? [['All screens', zoning.layouts.filter((l) => l.across)] as const] : status.screens.map((q) => [q.name, zoning.layouts.filter((l) => !l.across && suits(l, q.full))] as const)).filter(([, l], i, all) => l.length && all.findIndex(([, m]) => m[0] === l[0]) === i);
  const Pick = ({ value, set, name }: { value: Way; set: (w: Way) => void; name: string }) => <select aria-label={`${name} in a zone`} value={value} onChange={(e) => set(e.currentTarget.value as Way)} onClick={(e) => e.stopPropagation()}>{MODES.map(([m, n]) => <option key={m} value={m}>{n}</option>)}</select>;
  return <>
    <section class="card"><h2>What apps do in a zone<button class="plain" onClick={() => setAdding(true)}><Icon name="plus" />Add an app</button></h2>
      <ul class="rows zapps">
        <li class={'row-app' + (p || mine ? '' : ' chosen')}><button class="grow who" onClick={() => setView('')}><span class="glyph"><Icon name="zones" /></span><span class="grow"><b>Every other app</b><small>Apps that aren’t in this list</small></span></button><Pick name="Every other app" value={wayOf(s.base)} set={(w) => store({ ...zoning, settings: { ...s, base: { ...s.base, ...lookOf(w) } } })} /></li>
        {listed.map((q) => <li key={'own:' + q.id} class={'row-app' + (q === mine ? ' chosen' : '')}><button class="grow who" onClick={() => setView('own:' + q.id)}><AppIcon app={q.app ?? undefined} name={q.name} /><span class="grow"><b>{q.name}</b><small>{q.enabled ? 'Borderless profile' : 'Its profile is off'}</small></span></button><select aria-label={`${q.name} and zones`} value={q.inZones ? 'zones' : 'area'} onChange={(e) => { own.allow(q.id, { inZones: e.currentTarget.value === 'zones' }); setView('own:' + q.id); }}><option value="area">Its own area</option><option value="zones">Any zone</option></select><button class="icon" aria-label={`Open the profile of ${q.name}`} title="Open its profile" onClick={() => own.show(q.id)}><Icon name="cards" /></button></li>)}
        {[...apps].sort((x, y) => x.name.localeCompare(y.name)).map((q) => <li key={q.exe} class={'row-app' + (q === p ? ' chosen' : '')}><button class="grow who" onClick={() => setView(q.exe)}><ProgIcon {...q} /><span class="grow"><b>{q.name}</b><small>{q.exe}</small></span></button><Pick name={q.name} value={wayOf(q)} set={(w) => { patch(q.exe, lookOf(w)); setView(q.exe); }} /><button class="icon" aria-label={`Remove ${q.name}`} title="Remove it from the list" onClick={() => drop(q)}><Icon name="x" /></button></li>)}
      </ul><p class="note">Apps with a borderless profile are here by themselves and go borderless as soon as they open. All others are ordinary windows you can put anywhere, and this only counts while they’re in a zone.</p></section>
    {mine ? <MoveIt p={mine} zoning={zoning} status={status} one={one} open={own.open} allow={own.allow} /> : <section class="card"><h2>{p?.name ?? 'Every other app'}</h2><p class="note">{MODES.find(([m]) => m === wayOf(look))![2]}{wayOf(look) === 'borderless' ? ` ${s.swap.on ? `${keyText(s.swap)} moves it to another zone, and the` : 'The'} tray icon’s menu can take it out of its zone.` : ''}</p>
      {status.refused.includes(p?.exe ?? '') && <p class="note bad">It runs as administrator, so Windows doesn’t let Edgeless move it. Settings has a switch for that.</p>}
      {wayOf(look) === 'bar' && <><h3>The slim title bar</h3><Paints look={look} set={paint} /><Reach range={range} color={paintOf(look)} />
        {p && <Opt name="Its own distance"><Toggle label="Its own distance" on={p.range !== undefined} set={(on) => { const { range: _, ...rest } = p; store({ ...zoning, apps: zoning.apps.map((x) => (x === p ? (on ? { ...rest, range: s.range } : rest) : x)) }); }} /></Opt>}
        {(!p || p.range !== undefined) && <Slider label="Appears when the mouse is this close" value={range} min={1} max={80} set={(r) => (p ? patch(p.exe, { range: r }, 'range') : store({ ...zoning, settings: { ...s, range: r } }, 'range'))} />}
        {!p && <Slider label="And stays there for" unit="ms" value={s.delay} min={0} max={1000} step={50} set={(delay) => store({ ...zoning, settings: { ...s, delay } }, 'delay')} />}</>}
      {p && look.mode !== 'alone' && <><h3>Its own zone</h3><p class="note">Click a zone to always send {p.name} there. Otherwise it goes to the closest one.</p>
        {groups.map(([name, all]) => <div key={name} class="zhomes">{groups.length > 1 && <small>{name}</small>}<div class="tiles">{all.map((l) => <div key={l.id} class="ztile"><Mini zones={l.zones} w={l.w} h={l.h} room={176} tall={110} hot={p.homes[l.id] ?? null} pick={(i) => home(p, l, i)} /><small>{l.name}</small></div>)}</div></div>)}</>}
    </section>}
    {adding && <Adding zoning={{ ...zoning, apps }} skip={listed.map((q) => q.matching.text.toLowerCase())} status={status} make={make} close={() => setAdding(false)} />}
  </>;
}
/** The zones in use, to put the window of a borderless profile in one right now. */
function MoveIt({ p, zoning, status, one, open, allow }: { allow: Roaming['allow']; p: Own; zoning: Zoning; status: Status; one: boolean; open: Window[] }) {
  const w = open.find((x) => x.profile === p.id && x.on) ?? open.find((x) => x.profile === p.id), at = w?.on ? w.moved ?? p.size : null, now = at?.kind === 'zone' ? at : null, layout = (id: string) => zoning.layouts.find((l) => l.id === id);
  const list = one ? [{ screen: '', name: 'All screens', l: layout(zoning.across) }] : status.screens.map((q) => ({ screen: q.id, name: q.name, l: layout(zoning.screens[q.id]) }));
  if (now && !list.some((x) => x.l?.id === now.layout && x.screen === now.screen)) list.push({ screen: now.screen, name: 'Not in use now', l: layout(now.layout) });
  return <section class="card"><h2>{p.name}</h2><p class="note">{p.inZones ? 'Maximize it or drop it in a zone, and it goes borderless there with the settings of its profile.' : 'It opens in the area of its profile and only goes to a zone when you choose one, here or with the shortcut.'}{zoning.settings.swap.on ? ` The shortcut is ${keyText(zoning.settings.swap)}.` : ''}</p>
    <Opt name="Show a title bar on hover" note={p.mode === 'clone' ? 'Not available with Clone.' : p.keepFrame ? 'It keeps its own title bar.' : 'A slim one slides in when the mouse is at the top edge. Best left off for games.'}><Toggle label="Show a title bar on hover" on={p.titleBar && p.mode !== 'clone' && !p.keepFrame} off={p.mode === 'clone' || p.keepFrame} set={(titleBar) => allow(p.id, { titleBar })} /></Opt>
    <h3>Move it</h3><p class="note">{w ? 'Click a zone to put it there now.' + (p.inZones && zoning.settings.reopen !== 'never' ? ' It opens there again next time.' : ' Next time it opens in its own area again.') : 'It isn’t open. Once it is, you can click a zone to put it there.'}</p>
    <div class="zhomes"><div class="tiles">{list.map(({ screen, name, l }) => l && <div key={screen + l.id} class="ztile"><Mini zones={l.zones} w={l.w} h={l.h} room={list.length > 1 ? 300 : 520} tall={120} hot={now && now.layout === l.id && now.screen === screen ? now.zone : null} pick={w ? (zone) => api.toZone(p.id, { layout: l.id, zone, screen }) : undefined} /><small>{name}: {l.name}</small></div>)}</div></div>
    {now && w?.moved && <p class="note"><button class="link" onClick={() => api.act('apply', { window: w.id })}>Back to its own area</button></p>}
  </section>;
}
function Adding({ zoning, skip, status, make, close }: { zoning: Zoning; skip: string[]; status: Status; make: (p: Program) => void; close: () => void }) {
  const open = status.windows.filter((w, i, all) => w.exe && all.findIndex((x) => x.exe === w.exe) === i && !zoning.apps.some((x) => x.exe === w.exe) && !skip.includes(w.exe.toLowerCase()));
  const add = async (exe: string, path: string) => { const g = path ? await api.program(path).catch(() => null) : null; make({ exe, path, name: g?.name || exe.replace(/\.exe$/, '') }); };
  return <Modal title="Add an app" close={close}><p>These are open right now. If yours isn’t here, open it first or find its .exe file.</p>
    <ul class="picker">{open.map((w) => <li key={w.exe}><button onClick={() => add(w.exe, w.path)}><ProgIcon exe={w.exe} path={w.path} name={w.title} /><span class="grow"><b>{w.title}</b><small>{w.exe}</small></span></button></li>)}{!open.length && <li class="wait">{status.looked ? 'Every open app is in the list already.' : 'Looking for open apps…'}</li>}</ul>
    <div class="end"><button class="plain" onClick={async () => { const g = await api.browse().catch(() => null); if (g) make(g); }}><Icon name="folder" />Find an .exe file</button></div></Modal>;
}

const CLICKS: [Settings['zoneClick']['button'], string, string][] = [['left', 'Left', 'Left-click'], ['middle', 'Middle', 'Middle-click'], ['right', 'Right', 'Right-click'], ['back', 'Back', 'Press the back button on'], ['forward', 'Forward', 'Press the forward button on']];
function Maximizing({ s, set }: { s: Settings; set: (x: Partial<Settings>, tag?: string) => void }) {
  const trig = (k: keyof Settings['triggers'], name: string, note?: string) => <Opt name={name} note={note}><Toggle label={name} on={s.triggers[k]} set={(on) => set({ triggers: { ...s.triggers, [k]: on } })} /></Opt>;
  const own = s.zoneClick.on && s.zoneClick.button !== 'left';
  return <>
    <section class="card"><h2>Zone maximize<Toggle label="Zone maximize" on={s.zoneClick.on} set={(on) => set({ zoneClick: { ...s.zoneClick, on } })} /></h2>
      <p class="note">{!s.zoneClick.on ? 'Gives zones a mouse button of their own on the maximize button. A normal click then fills the screen, as Windows does.' : s.zoneClick.button === 'left' ? 'A normal click on the maximize button fills the zone. While you drag a window, press the middle button to drop it in the closest one.' : `${CLICKS.find(([b]) => b === s.zoneClick.button)![2]} the maximize button to fill the zone, and again to go back. A normal click fills the screen. It also works while you drag a window: that drops it in the closest zone.`}</p>
      {s.zoneClick.on && <Choice label="Button for zones" value={s.zoneClick.button} set={(button) => set({ zoneClick: { on: true, button } })} options={CLICKS.map(([b, name, title]) => [b, name, title])} />}</section>
    <section class="card"><h2>What sends a window to its zone</h2>
      {own ? <Opt name="Maximize button" note="Off while Zone maximize has its own button."><Toggle label="Maximize button" on={false} off set={() => {}} /></Opt> : trig('button', 'Maximize button')}{trig('doubleClick', 'Double-click the title bar')}{trig('winUp', 'Win + Up')}{trig('top', 'Drag to the top edge')}{trig('opened', 'Apps that open maximized')}{trig('other', 'Any other way', 'Such as F11 in some apps, or an app that maximizes itself.')}
      <Opt name="Shift + drag onto a zone" note="Shows the zones while you drag."><Toggle label="Shift + drag onto a zone" on={s.shiftDrag} set={(shiftDrag) => set({ shiftDrag })} /></Opt>
      <Opt name="Hold Shift to fill the whole screen" note="While maximizing, for when you want the old way once."><Toggle label="Hold Shift to fill the whole screen" on={s.shiftFull} set={(shiftFull) => set({ shiftFull })} /></Opt></section>
    <section class="card"><h2>Which zone it picks</h2><Picking pick={s.pick} /><Choice label="Which zone it picks" value={s.pick} set={(pick) => set({ pick })} options={[['center', 'Window’s center'], ['overlap', 'Most overlap'], ['mouse', 'Under the mouse']]} /></section>
    <section class="card"><h2>When zones overlap</h2><Picking pick="center" tie={s.tie} /><Choice label="When zones overlap" value={s.tie} set={(tie) => set({ tie })} options={[['closest', 'Closest center'], ['smallest', 'Smallest'], ['largest', 'Largest']]} /></section>
    <section class="card"><h2>When you maximize it a second time</h2><Choice label="Maximizing again" value={s.again} set={(again) => set({ again })} options={[['restore', 'Back to its old size'], ['fill', 'Whole screen'], ['stay', 'Stay in the zone']]} /></section>
  </>;
}
type Ready = { show: (l: Layout, on: boolean) => void; all: (on: boolean) => void; restore: () => void };
function Options({ zoning, set, status, say, ready }: { zoning: Zoning; set: (x: Partial<Settings>) => void; status: Status; say: (t: string) => void; ready: Ready }) {
  const s = zoning.settings, mine = (l: Layout) => zoning.layouts.find((x) => x.id === l.id), shown = (l: Layout) => { const m = mine(l); return !!m && !m.hidden; };
  const kinds = status.screens.map((q) => [q.name, status.ready.filter((l) => suits(l, q.full))] as const).filter(([, l], i, all) => l.length && all.findIndex(([, m]) => m[0] === l[0]) === i), any = status.ready.some(shown);
  const mod = (k: keyof Keys) => { const keys = { ...s.keys, [k]: !s.keys[k] }; if (!keys.ctrl && !keys.alt && !keys.win) return say('It needs Ctrl, Alt or Win, or you couldn’t type numbers any more'); set({ keys }); };
  return <>
    <section class="card"><h2>Move the app you’re using<Toggle label="Shortcut to move the app you’re using" on={s.swap.on} set={(on) => set({ swap: { ...s.swap, on } })} /></h2>
      <div class="row"><HotkeyBox mouse value={s.swap} set={(swap) => set({ swap })} />{keyText(s.swap) !== keyText({ ...s.swap, ...usualSwap }) && <button class="link" title={`Back to ${keyText({ ...s.swap, ...usualSwap })}`} onClick={() => set({ swap: { ...s.swap, ...usualSwap } })}>Reset</button>}</div>
      {s.swap.on && status.swapTaken ? <p class="note bad">Another program already uses {keyText(s.swap)}. Click it and press something else.</p> : <p class="note">Shows your zones, and the borderless app in front goes to the one you click. For games without a title bar. Zones that are too small for it can’t be chosen.{s.swap.vk < 7 ? ' The app notices the click too.' : ''}</p>}</section>
    <section class="card"><h2>Switch layouts with the keyboard<Toggle label="Shortcuts" on={s.keys.on} set={(on) => set({ keys: { ...s.keys, on } })} /></h2>
      <div class="row zmods">{([['win', 'Win'], ['ctrl', 'Ctrl'], ['alt', 'Alt'], ['shift', 'Shift']] as const).map(([k, name]) => <button key={k} class="plain" aria-pressed={s.keys[k]} disabled={!s.keys.on} onClick={() => mod(k)}>{name}</button>)}<span>+ 1 to 9</span></div>
      {s.keys.on && status.keysTaken.length > 0 ? <p class="note bad">Another program already uses {status.keysTaken.map((n) => keyName(s.keys, n)).join(', ')}.</p> : <p class="note">It switches the screen your mouse is on. The number is a layout’s place in the list. The tray icon’s menu switches them too.</p>}</section>
    <section class="card"><h2>Open in their last zone</h2><Choice label="Open in their last zone" value={s.reopen} set={(reopen) => set({ reopen })} options={[['listed', 'Apps in your list'], ['all', 'Every app'], ['never', 'Never']]} /><p class="note">{s.reopen === 'never' ? 'Apps open where they like, and profiles in their own area.' : `Apps that were in a zone when you closed them go back there when you open them again.${s.reopen === 'listed' ? ' The list is under Apps. Profiles need “Any zone” there.' : ''}`}</p></section>
    <section class="card"><h2>Where windows go when you switch</h2><Choice label="Where windows go" value={s.follow} set={(follow) => set({ follow })} options={[['home', 'Their own zone'], ['nearest', 'The closest zone'], ['nothing', 'They stay put']]} /><p class="note">{s.follow === 'home' ? 'Apps without a zone of their own go to the closest one.' : s.follow === 'nearest' ? 'Also apps that have a zone of their own.' : 'They become ordinary windows until you maximize them again.'}</p></section>
    <section class="card"><h2>Look</h2>
      <Opt name="Show the new zones for a moment"><Toggle label="Show the new zones for a moment" on={s.flash} set={(flash) => set({ flash })} /></Opt>
      <Opt name="Skip Windows’ maximize animation" note="It grows to the whole screen before landing in the zone."><Toggle label="Skip the animation" on={s.calm} set={(calm) => set({ calm })} /></Opt>
      <Opt name="Show zone sizes" note="The resolution written on zones, here and on your screens."><Toggle label="Show zone sizes" on={s.sizes} set={(sizes) => set({ sizes })} /></Opt>
      <Opt name="Square corners in zones" note="Otherwise they’re the way Windows has them."><Toggle label="Square corners in zones" on={s.square} set={(square) => set({ square })} /></Opt>
      <Opt name="Square corners on borderless windows" note="The same, for apps that are borderless in their zone."><Toggle label="Square corners on borderless windows" on={s.squareBare} set={(squareBare) => set({ squareBare })} /></Opt>
      <Opt name="Put windows back when Edgeless quits" note="They get their old size. Borderless ones always get their frame back."><Toggle label="Put windows back when Edgeless quits" on={s.undoOnQuit} set={(undoOnQuit) => set({ undoOnQuit })} /></Opt></section>
    <section class="card"><h2>Ready-made layouts<Toggle label="Ready-made layouts" on={any} set={ready.all} /></h2><p class="note">The ones Edgeless comes with. Click one to hide it or bring it back, also after you deleted it.</p>
      {kinds.map(([name, all]) => <div key={name} class="zhomes">{kinds.length > 1 && <small>{name}</small>}<div class="tiles">{all.map((l) => { const m = mine(l) ?? l, on = shown(l); return <button key={l.id} class={'ztile zready' + (on ? '' : ' gone')} aria-pressed={on} title={on ? 'Hide it' : 'Bring it back'} onClick={() => ready.show(l, !on)}><Mini zones={m.zones} w={m.w} h={m.h} room={128} tall={70} /><small>{on && <Icon name="check" />}{m.name}</small></button>; })}</div></div>)}
      <div class="pair"><p class="note">Restoring also undoes changes you made to them. Your own layouts stay.</p><button class="plain" onClick={ready.restore}>Restore all</button></div></section>
  </>;
}
