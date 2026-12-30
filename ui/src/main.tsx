import { UpdateNotices } from './Update';
import { render } from 'preact';
import { useCallback, useEffect, useRef, useState } from 'preact/hooks';
import { api, soon } from './api';
import { ArtPicker, Pic, useArt } from './art';
import { useColors } from './colors';
import { Editor, type Tab } from './Editor';
import { areaName, areaOf, type By, type Config, dims, type Match, type Open, type Profile, type Program, type Rect, type SavedArea, type Screen, settle, sizeLine, shown, follow, type Snapshot, type Status, usedBy } from './model';
import { OfferCard } from './Offer';
import { Overlay } from './Overlay';
import { AppIcon, Choice, Icon, Menu, Modal, Rule, Toggle } from './parts';
import { SettingsPage } from './Settings';
import { DrawPage } from './zones/Draw';
import { ZonesPage } from './zones/Page';
import './style.css';
import './zones/zones.css';

const Logo = () => <svg viewBox="0 0 26 26" width="26" height="26" aria-hidden="true"><rect x="7.5" y="9" width="11" height="8" rx="1.6" fill="#E89A00" /><path d="M3.5 8V5.5a2 2 0 0 1 2-2H8M18 3.5h2.500a2 2 0 0 1 2 2V8M22.500 18v2.500a2 2 0 0 1-2 2H18M8 22.500H5.500a2 2 0 0 1-2-2V18" fill="none" stroke="currentColor" stroke-width="2.200" stroke-linecap="round" /></svg>;
const BY: [By, string][] = [['exe', 'Program name'], ['title', 'Window title'], ['titlePattern', 'Title pattern (regex)'], ['pathPattern', 'Path pattern (regex)']];

/** Icons of open windows, asked for once per program. */
const icons = new Map<string, string | null>();
function useIcons(list: Open[]) {
  const [, turn] = useState(0);
  const paths = [...new Set(list.map((w) => w.path).filter(Boolean))].join('|');
  useEffect(() => { let on = true; (async () => { for (const p of paths.split('|')) if (p && !icons.has(p)) { icons.set(p, await api.icon(p).catch(() => null)); if (on) turn((n) => n + 1); } })(); return () => { on = false; }; }, [paths]);
  return (w: Open): Program => ({ exe: w.exe, name: w.title, path: w.path, icon: icons.get(w.path) ?? null });
}

function App({ first }: { first: Snapshot }) {
  const [config, setConfig] = useState(first.config);
  const [status, setStatus] = useState<Status>(first.status);
  const [view, setView] = useState<string>(first.goto ?? first.config.profiles.find((p) => first.status.windows.some((w) => w.on && w.profile === p.id))?.id ?? first.config.profiles[0]?.id ?? 'windows');
  const [zones, setZones] = useState(first.zones);
  const [tab, setTab] = useState<Tab>('size');
  const [seek, setSeek] = useState('');
  const [painting, setPainting] = useState(false), [adding, setAdding] = useState(false), [matching, setMatching] = useState(false);
  const [toast, setToast] = useState<{ text: string; undo?: () => void } | null>(null);
  const say = (text: string) => setToast({ text });
  const latest = useRef(config);
  latest.current = config;
  const pics = useArt(config), iconOf = useIcons(status.windows);
  useColors(config.settings);

  /** What the area being chosen on screen is for. */
  const waiting = useRef<{ profile: string } | { area: string } | 'new' | null>(null);
  const [naming, setNaming] = useState<{ area: SavedArea; fresh: boolean; profile?: string } | null>(null);
  useEffect(() => {
    // What was told between the first look and listening would be lost, so it's asked for once more.
    Promise.all([api.onStatus(setStatus), api.onZones(setZones)]).then(() => api.snapshot()).then((s) => { setStatus(s.status); setZones(s.zones); }).catch(() => {});
    api.onConfig((c) => { if (!saving.current) setConfig((latest.current = c)); }); api.onGoto(setView); api.onSay(say);
    api.onPicked((rect) => {
      const w = waiting.current, now = latest.current;
      waiting.current = null;
      if (!rect || !w) return;
      if (w === 'new') return nameArea(rect);
      if ('area' in w) return void change(w.area, rect);
      store({ ...now, profiles: now.profiles.map((p) => (p.id === w.profile ? { ...p, size: { kind: 'area', rect } } : p)) });
    });
    api.snapshot().then((s) => { setStatus(s.status); setZones(s.zones); });
    api.ready();
  }, []);
  useEffect(() => { if (!toast) return; const t = setTimeout(() => setToast(null), toast.undo ? 7000 : Math.max(2600, toast.text.length * 55)); return () => clearTimeout(t); }, [toast]);
  useEffect(() => { document.querySelector('.prof.open')?.scrollIntoView({ block: 'nearest' }); }, [view]);

  /** Everything is kept straight away. */
  const saving = useRef<Promise<boolean> | null>(null), dirty = useRef(false);
  /** One save at a time, always of the newest, so pulling a slider doesn't queue up hundreds. */
  const store = useCallback((next: Config): Promise<boolean> => {
    setConfig((latest.current = next));
    dirty.current = true;
    return (saving.current ??= (async () => {
      let good = true;
      while (dirty.current) {
        dirty.current = false;
        const sent = latest.current;
        try { const kept = await api.save(sent); good = true; if (latest.current === sent) setConfig((latest.current = kept)); } catch (e) { say(`Couldn’t save: ${e}`); good = false; }
        if (dirty.current) await new Promise((r) => setTimeout(r, 50));
      }
      saving.current = null;
      return good;
    })());
  }, []);
  /** Another whole setup, with a way back. */
  const take = (c: Config, text: string) => { const before = latest.current; setConfig(c); pics.reload(); setToast({ text, undo: () => { store(before); } }); };

  const profile = config.profiles.find((p) => p.id === view);
  useEffect(() => { if (!profile && view !== 'settings' && view !== 'windows' && view !== 'zones') setView(config.profiles[0]?.id ?? 'windows'); }, [profile, view]);
  const edit = (c: Partial<Profile>) => profile && store({ ...latest.current, profiles: latest.current.profiles.map((p) => (p.id === profile.id ? { ...p, ...c } : p)) });
  const mine = (id: string) => status.windows.filter((w) => w.profile === id);
  const fresh = status.windows.filter((w) => w.game && !w.profile && !w.on && !config.settings.ignored.some((a) => a.exe === w.exe)).filter((w, i, all) => all.findIndex((x) => x.exe === w.exe) === i);
  const make = async (from: { window?: number; program?: Program }) => { try { const id = await api.makeProfile(from); setAdding(false); setTab('size'); setView(id); } catch (e) { say(String(e)); } };
  const remove = (p: Profile) => {
    const before = latest.current, at = before.profiles.findIndex((x) => x.id === p.id), rest = before.profiles.filter((x) => x.id !== p.id);
    store({ ...before, profiles: rest });
    if (view === p.id) setView(rest[Math.min(at, rest.length - 1)]?.id ?? 'windows');
    setToast({ text: `Deleted ${p.name}`, undo: () => { store({ ...latest.current, profiles: [...latest.current.profiles.slice(0, at), p, ...latest.current.profiles.slice(at)] }); setView(p.id); } });
  };
  const copy = (p: Profile) => { const id = 'p' + Date.now().toString(36); const c = { ...structuredClone(p), id, name: `${p.name} copy`, enabled: false }; const i = config.profiles.indexOf(p) + 1; store({ ...latest.current, profiles: [...latest.current.profiles.slice(0, i), c, ...latest.current.profiles.slice(i)] }); setView(id); say('The copy is off until you turn it on'); };
  const choose = (rect: Rect | null, name: string, what: typeof waiting.current) => { waiting.current = what; api.pickArea(rect, name).catch((e) => { waiting.current = null; say(String(e)); }); };
  const pick = (rect: Rect, saved?: SavedArea) => profile && choose(rect, saved ? saved.name : profile.name, saved ? { area: saved.id } : { profile: profile.id });
  const change = (id: string, rect: Rect) => store({ ...latest.current, areas: latest.current.areas.map((a) => (a.id === id ? { ...a, rect } : a)) });
  /** Asks for a name first. With a profile, that one starts using the saved area. */
  const nameArea = (rect: Rect, id?: string) => {
    const now = latest.current, same = now.areas.find((a) => a.rect.x === rect.x && a.rect.y === rect.y && a.rect.w === rect.w && a.rect.h === rect.h);
    if (same) { if (id) use(id, same.id, now); return say(`That area is already saved as ${same.name}`); }
    setNaming({ area: { id: 's' + Date.now().toString(36), name: areaName(rect, status.screens, now.areas.map((a) => a.name)), rect }, fresh: true, profile: id });
  };
  const use = (profileId: string, area: string, c: Config) => store({ ...c, profiles: c.profiles.map((p) => (p.id === profileId ? { ...p, size: { kind: 'saved', id: area } } : p)) });
  const named = (name: string) => {
    if (!naming) return;
    const now = latest.current, a = { ...naming.area, name }, next = { ...now, areas: naming.fresh ? [...now.areas, a] : now.areas.map((x) => (x.id === a.id ? { ...x, name } : x)) };
    if (naming.profile) use(naming.profile, a.id, next); else store(next);
    if (naming.fresh) say(`${name} is saved. You can choose it in any profile.`);
    setNaming(null);
  };
  /** Profiles that used it keep the same area, just for themselves. */
  const forget = (a: SavedArea) => {
    const before = latest.current, n = usedBy(a.id, before.profiles).length;
    store({ ...before, areas: before.areas.filter((x) => x.id !== a.id), profiles: before.profiles.map((p) => (p.size.kind === 'saved' && p.size.id === a.id ? { ...p, size: { kind: 'area', rect: a.rect } } : p)) });
    setToast({ text: `Deleted ${a.name}${n ? `. ${n === 1 ? 'The profile' : `The ${n} profiles`} using it keep${n === 1 ? 's' : ''} the same area` : ''}`, undo: () => { store(before); } });
  };

  const want = seek.trim().toLowerCase();
  const list = config.profiles.filter((p) => !want || p.name.toLowerCase().includes(want) || p.matching.text.toLowerCase().includes(want));
  const wins = profile ? mine(profile.id) : [], win = wins.find((w) => w.on) ?? wins[0], isOn = wins.some((w) => w.on), trouble = wins.find((w) => w.trouble);
  const line = (p: Profile) => { const w = mine(p.id); return w.some((x) => x.on) ? 'Borderless now' : !p.enabled ? 'Off' : w.some((x) => x.waiting) ? 'Waiting a moment' : w.some((x) => x.trouble) ? 'Needs a look' : w.some((x) => x.released) ? 'Open, not borderless' : sizeLine(p, status.screens, config.areas, config.zones); };
  const state = !profile ? '' : isOn ? 'Borderless now' : win?.waiting ? 'Waiting a moment' : trouble ? 'Needs a look' : win ? (win.released ? 'Open, not borderless' : 'Open') : 'Not running';

  const controls = <><button class="pin" aria-label="Keep on top" aria-pressed={config.settings.pinned} title={config.settings.pinned ? 'Stop keeping Edgeless on top' : 'Keep Edgeless on top, also of games'} onClick={() => store({ ...latest.current, settings: { ...latest.current.settings, pinned: !latest.current.settings.pinned } })}><Icon name="pin" /></button><button aria-label="Minimize" onClick={() => api.minimize()}><Icon name="min" /></button><button aria-label="Maximize" onClick={() => api.maximize()} onAuxClick={(e) => api.maximize(e.button)}><Icon name="max" /></button><button class="shut" aria-label="Close" onClick={() => api.close()}><Icon name="close" /></button></>;
  const updates = <UpdateNotices version={first.version} seen={config.settings.seenVersion} sawIt={() => store({ ...latest.current, settings: { ...latest.current.settings, seenVersion: first.version } })} />;
  return (
    <div class="shell">
      <nav class="rail" aria-label="Pages">
        <span class="logo"><Logo /></span>
        {([['', 'Profiles', 'cards'], ['windows', 'Open windows', 'windows'], ['zones', 'Zones', 'zones'], ['settings', 'Settings', 'sliders']] as const).map(([id, name, icon]) => <button key={name} aria-label={name} title={name} aria-current={(id ? view === id : !!profile) ? 'page' : undefined} onClick={() => (id ? setView(id) : config.profiles[0] ? !profile && setView(config.profiles[0].id) : setAdding(true))}><Icon name={icon} /></button>)}
      </nav>

      {view === 'zones' ? <ZonesPage config={config} status={zones} open={status.windows} roam={(id, x) => store({ ...latest.current, profiles: latest.current.profiles.map((p) => (p.id === id ? { ...p, ...x } : p)) })} openProfile={(id) => { setTab('size'); setView(id); }} keep={(z) => { store(follow(latest.current, z, zones)); }} take={take} say={(text, undo) => setToast({ text, undo })} bar={<><span class="grow" />{controls}</>} notices={updates} /> : <>
      <nav class="side" aria-label="Profiles">
        <div class="heading"><h2>Profiles</h2><button class="add" aria-label="New profile" title="New profile" onClick={() => setAdding(true)}><Icon name="plus" /></button></div>
        <label class="search"><Icon name="search" /><input value={seek} placeholder="Find" aria-label="Find a profile" spellcheck={false} onInput={(e) => setSeek(e.currentTarget.value)} onKeyDown={(e) => { if (e.key === 'Escape') setSeek(''); else if (e.key === 'Enter' && want && list[0]) { setView(list[0].id); setSeek(''); } }} />{seek && <button aria-label="Clear" onClick={() => setSeek('')}><Icon name="x" /></button>}</label>
        <ul>
          {list.map((p) => <li key={p.id}>
            <button class={'prof' + (view === p.id ? ' open' : '') + (p.enabled ? '' : ' faded')} onClick={() => setView(p.id)} aria-current={view === p.id ? 'page' : undefined} title={p.name}>
              <Pic src={pics.of(p)} app={p.app} name={p.name} /><span class="grow"><b>{p.name}</b><small>{line(p)}</small></span>{mine(p.id).some((w) => w.on) && <span class="lamp" title="Borderless now" />}
            </button>
            <span class="tools"><button aria-label={`Delete ${p.name}`} title="Delete this profile" onClick={() => remove(p)}><Icon name="minus" /></button></span>
          </li>)}
          {want && !list.length && <li class="wait">No profile called that</li>}
          {!want && fresh.length > 0 && <li class="group-name">Games without a profile</li>}
          {!want && fresh.map((w) => <li key={w.id}><button class="prof" title="Make a profile" onClick={() => make({ window: w.id })}><Pic app={iconOf(w)} name={w.title} /><span class="grow"><b>{w.title}</b><small>Click to set it up</small></span><span class="add-dot"><Icon name="plus" /></span></button></li>)}
        </ul>
      </nav>
      <section class="mode" aria-label="Applying profiles">
        <p>{config.settings.auto ? 'Applies profiles when apps open' : 'Only when you ask it to'}</p>
        <Choice label="Applying profiles" value={config.settings.auto ? 'auto' : 'manual'} options={[['auto', 'Automatic'], ['manual', 'Manual']]} set={(v) => store({ ...latest.current, settings: { ...latest.current.settings, auto: v === 'auto' } })} />
      </section>

      <main>
        {!profile && <header><h1>{view === 'settings' ? 'Settings' : 'Open windows'}</h1></header>}
        <div class={'scroll' + (profile ? ' first' : '')}>
          {updates}
          {!first.steam && !config.settings.hideSteamNote && <div class="ask" role="status"><div><b>Steam wasn’t found on this PC</b><p>Covers and game names can’t come from a Steam library. Edgeless still finds games by their folders and windows, and can look covers up online, so some may be missing or wrong.</p></div>
            <div class="btns"><button class="plain" onClick={() => store({ ...latest.current, settings: { ...latest.current.settings, hideSteamNote: true } })}>Don’t show again</button></div></div>}
          {profile ? <>
            {trouble && <Ask w={trouble} p={profile} admin={first.admin} advanced={() => setTab('advanced')} say={say} />}
            <Editor key={profile.id} p={profile} edit={edit} areas={config.areas} profiles={config.profiles} zoning={config.zones} zones={zones} openZones={() => setView('zones')} save={(r) => nameArea(r, profile.id)} change={change} rename={(area) => setNaming({ area, fresh: false })} forget={forget} screens={status.screens} tab={tab} setTab={setTab} pick={pick} client={win?.rect} away={win?.on && win.moved ? { size: win.moved, back: () => api.act('apply', { window: win.id }) } : null} />
          </> : view === 'settings' ? <SettingsPage config={config} status={status} change={store} first={first} say={say} take={take} pics={pics} areas={{ add: () => choose(null, '', 'new'), pick: (a) => choose(a.rect, a.name, { area: a.id }), rename: (area) => setNaming({ area, fresh: false }), forget }} /> : <>
            <p class="note">Everything that’s open right now. Make any of it borderless once, or make a profile so it happens every time.</p>
            <ul class="rows">
              {status.windows.map((w) => { const p = config.profiles.find((x) => x.id === w.profile); return (
                <li class="row-app" key={w.id}><AppIcon app={iconOf(w)} name={w.title} /><span class="grow"><b>{w.title}</b><small>{w.trouble ? TROUBLE[w.trouble][0] : p ? `Profile: ${p.name}${p.enabled ? '' : ' (off)'}` : `${w.exe}, ${dims(w.rect)}`}</small></span>
                  {w.on ? <span class="tag on">Borderless</span> : w.game && <span class="tag">Game</span>}
                  {p ? <button class="plain" onClick={() => setView(p.id)}>Open profile</button> : <button class="plain" onClick={() => make({ window: w.id })}>Make a profile</button>}
                  {w.on ? <button class="plain" onClick={() => api.act('restore', { window: w.id })}>Put it back</button> : <button class="main" onClick={() => api.act('apply', { window: w.id })}>Go borderless</button>}</li>); })}
              {!status.windows.length && <li class="wait">{status.looked ? 'Nothing is open that could be made borderless.' : 'Looking for open apps…'}</li>}
            </ul>
          </>}
        </div>
      </main>

      <aside aria-label={profile?.name ?? 'Edgeless'}>
        <div class="bar">
          {profile && <Menu label="More for this profile" items={[{ name: 'Change cover', run: () => setPainting(true) }, { name: 'Duplicate', run: () => copy(profile) }, { name: 'Export this profile', run: async () => { try { if (await api.exportFile(profile.id)) say(`${profile.name} is exported`); } catch (e) { say(`Couldn’t export: ${e}`); } } }, { name: 'Delete', run: () => remove(profile) }]} />}
          <span class="grow" />
          {controls}
        </div>
        {profile ? <>
          <div class="about">
            <button class="cover" aria-label={`Change the cover for ${profile.name}`} title="Change cover" onClick={() => setPainting(true)}><Pic src={pics.of(profile)} app={profile.app} name={profile.name} /><span class="chip"><Icon name="pen" /></span></button>
            <div><Name key={profile.id} value={profile.name} set={(name) => edit({ name })} /><p class="on"><i class={'lamp' + (isOn ? '' : ' out')} />{state}</p></div>
          </div>
          <div class="rules">
            <Rule label="Turned on" note="When it’s off, this profile does nothing by itself, and its open windows go back to how they were."><Toggle label="Turned on" on={profile.enabled} set={(enabled) => edit({ enabled })} /></Rule>
            <Rule label="Used for"><button class="value" title="Change which windows it’s used for" onClick={() => setMatching(true)}>{profile.matching.text || 'Choose…'}</button></Rule>
            <Rule label="Mode" note={profile.mode === 'clone' ? 'Clone shows a live copy of the game, stretched to fill the area. The real window keeps its size and waits behind the copy. The game has to be in windowed mode.' : 'Modify changes the real window. If the picture then stays small in a corner, the game can’t change its size: choose Clone.'}>
              <select class="value" aria-label="Mode" value={profile.mode} onChange={(e) => edit({ mode: e.currentTarget.value as Profile['mode'] })}><option value="modify">Modify</option><option value="clone">Clone</option></select></Rule>
          </div>
          <span class="push" />
          <View p={settle(win?.on && win.moved ? { ...profile, size: win.moved } : profile, config.areas, config.zones, zones)} screens={status.screens} win={win} />
          <div class="keep">
            <p class="state" role="status">{isOn ? 'Changes show right away' : win ? 'Set it up, then press Go borderless' : profile.enabled && config.settings.auto ? 'Applies when it opens' : 'Changes are saved'}</p>
            <button class="plain" disabled={!isOn} onClick={() => api.act('restore', { profile: profile.id })}>Put it back</button>
            <button class="main" disabled={!win || (isOn && !wins.some((w) => !w.on))} onClick={() => api.act('apply', { profile: profile.id })}>{win ? 'Go borderless' : 'Not running'}</button>
          </div>
        </> : <div class="empty">
          {config.profiles.length ? <p>Pick a profile on the left to change it.</p> : <><h1>No profiles yet</h1><p>Start a game and Edgeless will ask about it, or make a profile now.</p><button class="main" onClick={() => setAdding(true)}><Icon name="plus" />New profile</button></>}
        </div>}
      </aside>
      </>}

      {painting && profile && <ArtPicker p={profile} pics={pics} close={() => setPainting(false)} say={say} />}
      {adding && <Adder looked={status.looked} windows={status.windows} iconOf={iconOf} make={make} close={() => setAdding(false)} known={config.profiles} />}
      {matching && profile && <Matching p={profile} windows={status.windows} iconOf={iconOf} set={(m) => edit({ matching: m })} close={() => setMatching(false)} />}
      {naming && <NameArea area={naming.area} fresh={naming.fresh} done={named} close={() => setNaming(null)} />}
      {toast && <div class="toast" role="status"><span>{toast.text}</span>{toast.undo && <button onClick={() => { toast.undo!(); setToast(null); }}>Undo</button>}</div>}
    </div>
  );
}

const TROUBLE: Record<NonNullable<Open['trouble']>, [string, string]> = {
  admin: ['Runs as administrator', 'Windows only lets Edgeless change it when Edgeless runs as administrator too. To always run it that way, turn that on in Settings.'],
  busy: ['Isn’t answering right now', 'It’s probably still loading. Edgeless keeps trying.'],
  fights: ['Keeps changing its own size', 'Set the game to windowed mode in its own options, with a resolution that matches the area. If that doesn’t help, try the Advanced options, or Clone.'],
  noScreen: ['Its screen isn’t connected', 'Edgeless waits for the screen to come back. You can also choose another area below.'],
  failed: ['Couldn’t be changed', 'Windows didn’t allow it. Try Clone instead, which doesn’t need to change the real window.'],
};
function Ask({ w, p, admin, advanced, say }: { w: Open; p: Profile; admin: boolean; advanced: () => void; say: (t: string) => void }) {
  const [title, text] = TROUBLE[w.trouble!];
  return <div class="ask" role="alert"><div><b>{p.name}: {title[0].toLowerCase() + title.slice(1)}</b><p>{text}</p></div><div class="btns">
    {w.trouble === 'admin' && !admin && <button class="plain" onClick={async () => { if (!(await api.restartAdmin())) say('Windows didn’t give permission'); }}>Restart as administrator</button>}
    {w.trouble === 'fights' && <><button class="plain" onClick={advanced}>Advanced</button><button class="plain" onClick={() => api.act('apply', { window: w.id })}>Try again</button></>}
    {w.trouble === 'failed' && <button class="plain" onClick={() => api.act('apply', { window: w.id })}>Try again</button>}</div></div>;
}

/** All screens in small, with the area and the window on them. */
function View({ p, screens, win }: { p: Profile; screens: Screen[]; win?: Open }) {
  const area = areaOf(p, screens, win), to = area && shown(p, area, win?.client ?? [1920, 1080]);
  const all = screens.map((s) => s.rect), x0 = Math.min(...all.map((r) => r.x)), y0 = Math.min(...all.map((r) => r.y)), x1 = Math.max(...all.map((r) => r.x + r.w)), y1 = Math.max(...all.map((r) => r.y + r.h));
  const k = Math.min(280 / (x1 - x0), 114 / (y1 - y0)), box = (r: Rect, d = 0) => ({ x: (r.x - x0) * k + 2 + d, y: (r.y - y0) * k + 2 + d, width: Math.max(1, r.w * k - 2 * d), height: Math.max(1, r.h * k - 2 * d) });
  return (
    <div class="view">
      <svg viewBox={`0 0 ${(x1 - x0) * k + 4} ${(y1 - y0) * k + 4}`} role="img" aria-label="Where the window goes">
        {screens.map((s) => <rect key={s.id} class="scr" {...box(s.rect, 0.5)} rx="3" />)}
        {to && <rect class="win" {...box(to, 1.5)} rx="2" />}
        {area && <rect class="aim" {...box(area, 0.5)} rx="3" stroke-dasharray="4 3" />}
        {screens.length > 1 && screens.map((s) => { const b = box(s.rect); return <text key={s.id} x={b.x + 5} y={b.y + 13}>{s.number}</text>; })}
      </svg>
      <p>{to ? <><b>{dims(to)}</b><span>Left {to.x}, top {to.y}</span></> : <b>Screen not connected</b>}</p>
    </div>
  );
}

const Name = ({ value, set }: { value: string; set: (s: string) => void }) => {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const done = () => { const t = text.trim(); if (t && t !== value) set(t); else setText(value); };
  return <label class="name"><textarea class="title" rows={1} value={text} aria-label="Profile name" maxLength={80} spellcheck={false} onInput={(e) => setText(e.currentTarget.value.replace(/\n/g, ' '))} onBlur={done} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); e.currentTarget.blur(); } }} /><Icon name="pen" /></label>;
};

function NameArea({ area, fresh, done, close }: { area: SavedArea; fresh: boolean; done: (name: string) => void; close: () => void }) {
  const [name, setName] = useState(area.name);
  return (
    <Modal title={fresh ? 'Save this area' : 'Rename area'} close={close}>
      <form onSubmit={(e) => { e.preventDefault(); if (name.trim()) done(name.trim()); }}>
        <label class="lab">Name<input value={name} maxLength={40} spellcheck={false} autofocus onFocus={(e) => e.currentTarget.select()} onInput={(e) => setName(e.currentTarget.value)} /></label>
        <p class="note">{dims(area.rect)}, left {area.rect.x}, top {area.rect.y}</p>
        <div class="end right"><button type="button" class="plain" onClick={close}>Cancel</button><button class="main" disabled={!name.trim()}>{fresh ? 'Save' : 'Rename'}</button></div>
      </form>
    </Modal>
  );
}

function Adder({ windows, looked, iconOf, make, close, known }: { looked: boolean; windows: Open[]; iconOf: (w: Open) => Program; make: (f: { window?: number; program?: Program }) => void; close: () => void; known: Profile[] }) {
  const list = windows.filter((w, i, all) => all.findIndex((x) => x.exe === w.exe) === i).sort((a, b) => Number(b.game) - Number(a.game));
  return (
    <Modal title="Which app is it for?" close={close}>
      <p>These are open right now. If yours isn’t here, start it first or find its .exe file.</p>
      <ul class="picker">
        {list.map((w) => { const p = known.find((x) => x.id === w.profile); return <li key={w.id}><button onClick={() => make({ window: w.id })}><AppIcon app={iconOf(w)} name={w.title} /><span class="grow"><b>{w.title}</b><small>{p ? `Has a profile: ${p.name}` : w.exe}</small></span>{w.game && <span class="tag">Game</span>}</button></li>; })}
        {!list.length && <li class="wait">{looked ? 'Nothing is open right now.' : 'Looking for open apps…'}</li>}
      </ul>
      <div class="end"><button class="plain" onClick={async () => { const program = await api.browse(); if (program) make({ program }); }}><Icon name="folder" />Find an .exe file</button></div>
    </Modal>
  );
}

/** Which windows a profile is used for, with a live look at what that catches. */
function Matching({ p, windows, iconOf, set, close }: { p: Profile; windows: Open[]; iconOf: (w: Open) => Program; set: (m: Match) => void; close: () => void }) {
  const [m, setM] = useState(p.matching);
  const [hits, setHits] = useState<{ trouble: string | null; windows: number[] } | null>(null);
  useEffect(() => { const t = setTimeout(() => api.tryMatch(m).then(setHits), 120); return () => clearTimeout(t); }, [m, windows]);
  const hint = { exe: 'Every window of this program, such as game.exe.', title: 'Only a window with exactly this title.', titlePattern: 'Windows whose title fits the pattern. For titles that change, such as ones with a frame counter.', pathPattern: 'Programs whose full path fits the pattern.' }[m.by];
  const found = windows.filter((w) => hits?.windows.includes(w.id));
  const open = windows.find((w) => w.profile === p.id);
  /** Changing the kind fills in what the open window has, when there is one. */
  const kind = (by: By) => { const esc = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'); setM({ by, text: by === p.matching.by ? p.matching.text : by === 'exe' ? (open?.exe ?? p.app?.exe ?? '') : by === 'title' ? (open?.title ?? '') : by === 'titlePattern' ? (open ? '^' + esc(open.title) : '') : esc(open?.path ?? p.app?.path ?? '') }); };
  const ok = !!m.text.trim() && !hits?.trouble;
  return (
    <Modal title={`What is ${p.name} used for?`} close={close}>
      <div class="two"><label class="lab">Go by<select value={m.by} onChange={(e) => kind(e.currentTarget.value as By)}>{BY.map(([v, n]) => <option key={v} value={v}>{n}</option>)}</select></label>
        <label class="lab">{m.by === 'exe' ? 'Program' : m.by === 'title' ? 'Title' : 'Pattern'}<input value={m.text} spellcheck={false} onInput={(e) => setM({ ...m, text: e.currentTarget.value })} /></label></div>
      <p>{hint}</p>
      {hits?.trouble ? <p class="bad" role="alert">{m.text.trim() ? 'That pattern isn’t complete or has a mistake in it.' : 'Type something first.'}</p> : <><h3>{found.length ? `Fits ${found.length} open window${found.length > 1 ? 's' : ''}` : 'Nothing that’s open fits this'}</h3><ul class="hits">{found.map((w) => <li key={w.id}><AppIcon app={iconOf(w)} name={w.title} /><b class="grow">{w.title}</b><small>{w.exe}</small></li>)}</ul></>}
      <div class="end right"><button class="plain" onClick={close}>Cancel</button><button class="main" disabled={!ok} onClick={() => { set({ ...m, text: m.text.trim() }); close(); }}>Save</button></div>
    </Modal>
  );
}

/** The whole strip along the top moves the window, like a title bar would. Twice maximizes it. */
const TOP = 60;
if (api.label === 'main') window.addEventListener('mousedown', (e) => {
  if (e.button !== 0 || e.clientY > TOP || !(e.target instanceof Element) || e.target.closest('button, input, textarea, select, label, a, dialog, .pop, .toast')) return;
  e.preventDefault();
  (document.activeElement as HTMLElement | null)?.blur();
  if (e.detail === 2) api.maximize(); else if (e.detail < 2) api.drag();
});

// Browser shortcuts have no business in an app.
window.addEventListener('keydown', (e) => { if (/^(F5|F3|F7|F6|BrowserBack|BrowserForward|BrowserRefresh)$/.test(e.key) || ((e.ctrlKey || e.metaKey) && /^[rpfgjuo0+=-]$/i.test(e.key)) || (e.altKey && /^Arrow(Left|Right)$/.test(e.key))) e.preventDefault(); });
window.addEventListener('contextmenu', (e) => { if (!(e.target instanceof HTMLInputElement)) e.preventDefault(); });
window.addEventListener('mouseup', (e) => { if (e.button > 2) e.preventDefault(); });

const root = document.getElementById('app')!;
if (api.label.startsWith('area-')) {
  document.documentElement.classList.add('clear');
  document.documentElement.dataset.theme = 'dark';
  Promise.all([api.areaStart(), api.accent().catch(() => [])]).then(([a, c]) => {
    if (!a) return;
    // The window has only just been moved to its screen. Its size and scale are right one frame later.
    const wait = (n: number) => soon(() => (n > 0 && Math.abs(innerWidth * devicePixelRatio - a[0].screens[a[1]].rect.w) > 3 ? wait(n - 1) : go()));
    const go = () => { document.documentElement.style.setProperty('--pick', c[1] ?? '#ffb938'); render(<Overlay area={a[0]} me={a[1]} />, root); };
    wait(40);
  });
} else if (api.label === 'draw') {
  document.documentElement.classList.add('clear');
  Promise.all([api.snapshot(), api.drawStart()]).then(([s, d]) => { if (d) render(<DrawPage first={s.config} draw={d} status={s.zones} />, root); else api.drawDone(); });
} else if (api.label === 'offer') {
  document.documentElement.classList.add('clear');
  api.offerStart().then((o) => { if (o) render(<OfferCard offer={o[0]} settings={o[1]} />, root); else api.offerAnswer('close'); });
} else api.snapshot().then((s) => render(<App first={s} />, root));
