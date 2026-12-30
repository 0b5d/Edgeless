import { useState } from 'preact/hooks';
import type { ComponentChildren } from 'preact';
import { type Fit, type Offsets, type Profile, type Rect, type SavedArea, type Screen, screenOf, dims, overlap, screenName, keyText, usedBy } from './model';
import { Choice, Icon, Menu, Num, TabIcon, Toggle } from './parts';
import { Mini, Paints, paintOf, Reach, Slider } from './zones/bits';
import { spot, type Status as ZoneStatus, type Zoning } from './zones/model';

export type Tab = 'size' | 'behavior' | 'cursor' | 'advanced';
const TABS: [Tab, string][] = [['size', 'Size'], ['behavior', 'Behavior'], ['cursor', 'Cursor'], ['advanced', 'Advanced']];
const FITS: [Fit, string, string][] = [
  ['fill', 'Fill the area', 'Uses the whole area. The picture may stretch if its shape is different.'],
  ['aspect', 'Keep its shape', 'As big as fits without stretching, in the middle of the area.'],
  ['client', 'Keep its size', 'The picture stays exactly as big as it was, in the middle of the area.'],
];
/** The screen an area is on, with the area where it really is. */
export function Zone({ rect, screens, middle }: { rect: Rect | null; screens: Screen[]; middle?: boolean }) {
  const on = screens.filter((s) => !rect || overlap(s.rect, rect) > 0).map((s) => s.rect), all = on.length ? on : rect ? [rect] : [{ x: 0, y: 0, w: 16, h: 9 }];
  const x0 = Math.min(...all.map((r) => r.x)), y0 = Math.min(...all.map((r) => r.y)), w = Math.max(...all.map((r) => r.x + r.w)) - x0, h = Math.max(...all.map((r) => r.y + r.h)) - y0;
  const W = 122, H = 40, k = Math.min((W - 2) / w, (H - 2) / h), at = (r: Rect, d: number) => ({ x: (r.x - x0) * k + (middle ? (W - w * k) / 2 : 1) + d, y: (r.y - y0) * k + (H - h * k) / 2 + d, width: Math.max(1, r.w * k - 2 * d), height: Math.max(1, r.h * k - 2 * d) });
  return <svg class="zone" viewBox={`0 0 ${W} ${H}`} aria-hidden="true">{all.map((r, i) => <rect key={i} class="glass" {...at(r, 0)} rx="4" />)}{rect && <rect class="spot" {...at(rect, 2.200)} rx="2.500" />}</svg>;
}
/** One thing to turn on or off, with a line about it. */
function Opt({ name, note, on, set, off, under, children }: { name: string; note: string; on?: boolean; set?: (b: boolean) => void; off?: boolean; under?: boolean; children?: ComponentChildren }) {
  return <div class={'opt' + (off ? ' dim' : '') + (under ? ' under' : '')}><div><b>{name}</b><small>{note}</small></div>{children ?? <Toggle label={name} on={!!on} set={set!} off={off} />}</div>;
}

/** The zones of the layouts in use, to choose one from. If this one is in another layout, that one is there too. */
function ZonePick({ zoning, zones, now, set, openZones }: { zoning: Zoning; zones: ZoneStatus; now: { layout: string; zone: number; screen: string } | null; set: (s: Profile['size']) => void; openZones: () => void }) {
  const one = zoning.asOne && zones.screens.length > 1, layout = (id: string) => zoning.layouts.find((l) => l.id === id);
  const list = one ? [{ screen: '', name: 'All screens', l: layout(zoning.across) }] : zones.screens.map((s) => ({ screen: s.id, name: s.name, l: layout(zoning.screens[s.id]) }));
  if (now && !list.some((x) => x.l?.id === now.layout && x.screen === now.screen)) list.push({ screen: now.screen, name: 'Not in use now', l: layout(now.layout) });
  const rect = now && spot(zoning, zones, now);
  return <div class="zonepick">
    <div class="tiles">{list.map(({ screen, name, l }) => l && <div key={screen + l.id} class="ztile"><small>{name}: {l.name}</small><Mini zones={l.zones} w={l.w} h={l.h} room={list.length > 1 ? 340 : 560} tall={list.length > 1 ? 120 : 150} hot={now && now.layout === l.id && now.screen === screen ? now.zone : null} pick={(zone) => set({ kind: 'zone', layout: l.id, zone, screen })} /></div>)}</div>
    <p class="note">{!now ? 'Click a zone. ' : rect ? `${rect.w} × ${rect.h}. It stays there when you switch layouts. ` : 'Its screen isn’t connected. '}<button class="link" onClick={openZones}>Change zones</button></p>
  </div>;
}

export function Editor({ p, edit, screens, tab, setTab, pick, client, away, areas, profiles, save, change, rename, forget, zoning, zones, openZones }: { zoning: Zoning; zones: ZoneStatus; openZones: () => void; away: { size: Profile['size']; back: () => void } | null; p: Profile; areas: SavedArea[]; profiles: Profile[]; save: (r: Rect) => void; change: (id: string, r: Rect) => void; rename: (a: SavedArea) => void; forget: (a: SavedArea) => void; edit: (c: Partial<Profile>) => void; screens: Screen[]; tab: Tab; setTab: (t: Tab) => void; pick: (r: Rect, saved?: SavedArea) => void; client?: Rect }) {
  const clone = p.mode === 'clone', { size } = p, bar = { mode: 'borderless' as const, bar: true, ...p.barLook };
  /** A 16:9 area in the middle, to start from. */
  const middle = (): Rect => { const s = screenOf(screens, client)?.rect ?? { x: 0, y: 0, w: 1920, h: 1080 }; const w = Math.min(s.w, Math.round((s.h * 16) / 9)), h = Math.min(s.h, Math.round((w * 9) / 16)); return { x: s.x + Math.round((s.w - w) / 2), y: s.y + Math.round((s.h - h) / 2), w, h }; };
  const own = size.kind === 'area' ? size.rect : null, saved = size.kind === 'saved' ? areas.find((a) => a.id === size.id) : undefined, area = own ?? saved?.rect ?? null;
  const zone = size.kind === 'zone' ? size : null, [picking, setPicking] = useState(false), zoned = zone ? spot(zoning, zones, zone) : undefined;
  /** For a picture without an area: the screen the window is on. */
  const here = screenOf(screens, client), main = here ? [here] : screens.slice(0, 1);
  const others = saved ? usedBy(saved.id, profiles).filter((x) => x.id !== p.id) : [];
  const put = (rect: Rect) => (saved ? change(saved.id, rect) : edit({ size: { kind: 'area', rect } }));
  const awayAt = away?.size.kind === 'zone' ? spot(zoning, zones, away.size) : away?.size.kind === 'area' ? away.size.rect : undefined;
  const cut = p.crop, cropped = Object.values(cut).some(Boolean);
  const o = p.offsets, moved = Object.values(o).some(Boolean);
  const lost = size.kind === 'screen' && !screens.some((s) => s.id === size.id);
  /** Saved areas get buttons as wide as the usual ones. */
  const row = { '--n': String((screens.length > 1 ? screens.length : 0) + (lost ? 1 : 0) + 3) };
  return (
    <div class="editor">
      <div class="types tabs" role="radiogroup" aria-label="Settings">{TABS.map(([id, name]) => <button key={id} role="radio" aria-checked={tab === id} onClick={() => setTab(id)}><TabIcon name={id} />{name}</button>)}</div>

      {tab === 'size' && <>
        <section class="card"><h2>Area</h2>
          <div class="wheres" style={row} role="radiogroup" aria-label="Area">
            <button role="radio" aria-checked={size.kind === 'current'} onClick={() => { setPicking(false); edit({ size: { kind: 'current' } }); }}><b>Whole screen</b><small>{screens.length > 1 ? 'Where it opens' : dims(screens[0]?.rect ?? { w: 0, h: 0 })}</small><Zone rect={screenOf(screens, client)?.rect ?? null} screens={screens} /></button>
            {screens.length > 1 && screens.map((s) => <button key={s.id} role="radio" aria-checked={size.kind === 'screen' && size.id === s.id} onClick={() => { setPicking(false); edit({ size: { kind: 'screen', id: s.id } }); }}><b>{screenName(s, screens)}</b><small>{dims(s.rect)}</small><Zone rect={s.rect} screens={screens} /></button>)}
            {lost && <button role="radio" aria-checked><b>Another screen</b><small>Not connected</small></button>}
            <button class="draw" role="radio" aria-checked={!!own} title={own ? 'Click to change it on your screen' : 'Draw it on your screen'} onClick={() => { setPicking(false); pick(area ?? zoned ?? middle()); }}><b>Custom</b><small>{own ? dims(own) : 'Just this profile'}</small><Zone rect={own} screens={own ? screens : main} /><Icon name="desktop" /></button>
            <button role="radio" class={picking && !zone ? 'opened' : ''} aria-checked={!!zone} aria-expanded={picking || !!zone} title="Use one of your zones" onClick={() => setPicking(!picking)}><b>Zone</b><small>{zone ? `${zone.zone + 1} in ${zoning.layouts.find((l) => l.id === zone.layout)?.name ?? '?'}` : 'From a layout'}</small><Zone rect={zoned ?? null} screens={zoned ? screens : main} /></button>
          </div>
          {(picking || zone) && <ZonePick zoning={zoning} zones={zones} now={zone} set={(size) => edit({ size })} openZones={openZones} />}
          {areas.length > 0 && <div class="wheres kept" style={row} role="radiogroup" aria-label="Saved areas">{areas.map((a) => <button key={a.id} role="radio" aria-checked={saved?.id === a.id} title={a.name} onClick={() => { setPicking(false); edit({ size: { kind: 'saved', id: a.id } }); }}><b>{a.name}</b><small>{dims(a.rect)}</small><Zone rect={a.rect} screens={screens} /></button>)}</div>}
          {area && <div class="nums">
            {([['x', 'Left'], ['y', 'Top'], ['w', 'Width'], ['h', 'Height']] as const).map(([k, name]) => <Num key={k} label={name} value={area[k]} min={k === 'w' || k === 'h' ? 64 : -20000} set={(v) => put({ ...area, [k]: v })} />)}
            {own && <button class="plain later" title="Keep this area so other profiles can use it too" onClick={() => save(own)}><Icon name="plus" />Save this area</button>}
            {saved && <span class="later"><Menu label={`More for ${saved.name}`} items={[{ name: 'Change on screen', run: () => pick(saved.rect, saved) }, { name: 'Rename', run: () => rename(saved) }, { name: 'Delete', run: () => forget(saved) }]} /></span>}
          </div>}
          {saved && <p class="note">{others.length ? `Also used by ${others.length < 3 ? others.map((x) => x.name).join(' and ') : `${others.length} other profiles`}. Changing this area changes ${others.length > 1 ? 'them' : 'that one'} too.` : 'A saved area. You can choose it in any profile.'}</p>}
          <Opt name="Let it move between zones" note={p.inZones ? `Put its window in any zone and it goes borderless there, with these settings. It’s also under Zones, Apps.${p.titleBar && !clone && !p.keepFrame ? '' : ' To drag it there, turn on its title bar under Behavior.'}${zoning.settings.swap.on ? ` Or press ${keyText(zoning.settings.swap)} while you use it.` : ''}` : 'Its window can go to other zones too, and takes these settings along.'} on={p.inZones} set={(inZones) => edit({ inZones })} />
          {away && awayAt && <div class="now"><span class="look"><Zone rect={awayAt} screens={screens} middle /></span><p class="note">{away.size.kind === 'zone' ? <>Now in zone {away.size.zone + 1} of {zoning.layouts.find((l) => away.size.kind === 'zone' && l.id === away.size.layout)?.name ?? 'another layout'}.</> : 'Now where Windows put it, at the side of the screen.'} <button class="link" onClick={away.back}>Back to its own area</button></p></div>}
        </section>
        <section class="card"><h2>Fit</h2>
          <Choice label="Fit" value={p.fit} options={FITS.map(([v, n]) => [v, n])} set={(fit) => edit({ fit })} />
          <p class="note">{FITS.find((f) => f[0] === p.fit)![2]}</p>
          <Opt name="Keep the title bar and borders" note={clone ? 'Not used with Clone, which doesn’t change the real window’s frame.' : 'Only the size and position change.'} on={p.keepFrame} off={clone} set={(keepFrame) => edit({ keepFrame })} />
        </section>
        <section class="card"><h2>Crop the picture{clone && cropped && <button class="link" onClick={() => edit({ crop: { left: 0, top: 0, right: 0, bottom: 0 } })}>Reset</button>}</h2>
          {clone ? <>
            <div class="nums">{([['left', 'Left'], ['top', 'Top'], ['right', 'Right'], ['bottom', 'Bottom']] as [keyof Offsets, string][]).map(([k, name]) => <Num key={k} label={name} value={cut[k]} min={0} set={(v) => edit({ crop: { ...cut, [k]: v } })} />)}</div>
            <Choice label="After cropping" value={p.cropGap ? 'gap' : 'grow'} options={[['grow', 'Grow into the space'], ['gap', 'Leave the space empty']]} set={(v) => edit({ cropGap: v === 'gap' })} />
            <p class="note">{p.cropGap ? 'Cuts pixels off the sides of the game’s picture. The rest stays exactly where it is.' : p.fit === 'fill' ? 'Cuts pixels off the sides of the game’s picture. The rest stretches to fill the same area, never past it.' : p.fit === 'aspect' ? 'Cuts pixels off the sides of the game’s picture. The rest grows as far as it can without stretching, never past where the whole picture was.' : 'Cuts pixels off the sides of the game’s picture. The rest keeps its size and moves to the middle.'}</p>
          </> : <div class="opt"><div><b>Needs Clone</b><small>Clone shows a live copy of the game, so parts of it can be cut off.</small></div><button class="plain" onClick={() => edit({ mode: 'clone' })}>Switch to Clone</button></div>}
        </section>
        <section class="card"><h2>Move single edges{moved && <button class="link" onClick={() => edit({ offsets: { left: 0, top: 0, right: 0, bottom: 0 } })}>Reset</button>}</h2>
          <div class="nums">{([['left', 'Left'], ['top', 'Top'], ['right', 'Right'], ['bottom', 'Bottom']] as [keyof Offsets, string][]).map(([k, name]) => <Num key={k} label={name} value={o[k]} set={(v) => edit({ offsets: { ...o, [k]: v } })} />)}</div>
          <p class="note">Moves the window’s edges on your screen, in pixels. Positive is right or down, negative is left or up. It doesn’t crop.</p>
        </section>
      </>}

      {tab === 'behavior' && <>
        <section class="card"><h2>Window</h2>
          <Opt name="Always on top" note={clone ? 'A clone is always on top while the game is in use.' : 'Stays above other windows.'} on={p.onTop} off={clone} set={(onTop) => edit({ onTop })} />
          <Opt name="Maximize" note="Maximizes the window afterwards. This can override the area you chose." on={p.maximize} off={clone} set={(maximize) => edit({ maximize })} />
          <Opt name="Remove the menu bar" note="Takes away menus such as File and Help." on={p.removeMenu} off={clone} set={(removeMenu) => edit({ removeMenu })} />
          <Opt name="Show a title bar on hover" note={clone ? 'Not available with Clone.' : p.keepFrame ? 'It keeps its own title bar, under Size.' : 'A slim one slides in when the mouse is at the top edge. Best left off for games.'} on={p.titleBar && !clone && !p.keepFrame} off={clone || p.keepFrame} set={(titleBar) => edit({ titleBar })} />
          {p.titleBar && !clone && !p.keepFrame && <div class="slim"><Paints look={bar} set={(l) => edit({ barLook: { ...p.barLook, ...l } })} /><Reach range={p.barLook.range} color={paintOf(bar)} />
            <Slider label="Appears when the mouse is this close" value={p.barLook.range} min={1} max={80} set={(range) => edit({ barLook: { ...p.barLook, range } })} />
            <p class="note">Drag it, double-click it or click its square button to get the normal window back. Maximizing that makes it borderless again.</p></div>}
        </section>
        <section class="card"><h2>Taskbar</h2>
          <Opt name="Hide the taskbar" note="While this app is in use." on={p.hideTaskbar} set={(hideTaskbar) => edit({ hideTaskbar })} />
          <Opt name="Bring it back when I switch away" note="Otherwise it stays hidden until the app closes or is minimized." under on={p.taskbarBack} off={!p.hideTaskbar} set={(taskbarBack) => edit({ taskbarBack })} />
        </section>
        <section class="card"><h2>Sound and timing</h2>
          <Opt name="Mute in the background" note="Silences the app when you switch away, and brings the sound back when you return." on={p.mute} set={(mute) => edit({ mute })} />
          <Opt name="Wait before applying" note="For apps that show a launcher or change size while they start."><span class="secs"><Num value={p.delay} min={0} max={600} set={(delay) => edit({ delay })} />seconds</span></Opt>
        </section>
      </>}

      {tab === 'cursor' && <section class="card"><h2>While this app is in use</h2>
        <Opt name="Keep the cursor inside" note={'It can’t slip onto another screen or the rest of a wide one, or make a hidden taskbar slide out.'} on={p.keepCursor} set={(keepCursor) => edit({ keepCursor })} />
        <Opt name="Hide the cursor" note="Moving and clicking still work." on={p.hideCursor} set={(hideCursor) => edit({ hideCursor })} />
      </section>}

      {tab === 'advanced' && <section class="card"><h2>For apps that don’t cooperate</h2>
        {clone && <p class="note">Not used with Clone, which doesn’t change the real window’s size or frame.</p>}
        <Opt name="Resize first" note="Normally the borders go first and then the window is moved and resized. This turns that around." on={p.reverse} off={clone} set={(reverse) => edit({ reverse, ...(reverse ? {} : { nudge: false }) })} />
        <Opt name="Nudge the window" note="Makes it a pixel bigger and back again, to fill a gap that’s left over. Needs Resize first." under on={p.nudge} off={clone || !p.reverse} set={(nudge) => edit({ nudge })} />
        <Opt name="Redraw the window" note="Another way of telling the app its borders are gone. Try it if there’s a gap around the picture." on={p.redraw} off={clone} set={(redraw) => edit({ redraw })} />
      </section>}
    </div>
  );
}
