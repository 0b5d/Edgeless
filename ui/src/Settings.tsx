import { useEffect, useState } from 'preact/hooks';
import { api } from './api';
import { type Config, dims, type Hotkey, keyText, type SavedArea, type Settings, type Snapshot, type Status, usedBy, usualKeys } from './model';
import { AppIcon, Choice, Icon, Menu, Modal, Switch } from './parts';
import { Zone } from './Editor';
import { KeyForm, type Pics } from './art';

/** "2026-12-25 21-40-12.json" as a date people read. */
const when = (f: string) => { const [d, t] = f.replace('.json', '').split(' '); const x = new Date(`${d}T${(t ?? '').replaceAll('-', ':')}`); return isNaN(+x) ? f : x.toLocaleString(undefined, { weekday: 'short', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }); };

function HotkeyBox({ value, set }: { value: Hotkey; set: (h: Hotkey) => void }) {
  const [on, setOn] = useState(false);
  useEffect(() => {
    if (!on) return;
    const f = (e: KeyboardEvent) => {
      e.preventDefault(); e.stopPropagation();
      if (e.key === 'Escape') return setOn(false);
      if (['Control', 'Alt', 'Shift', 'Meta', 'AltGraph', 'Dead', 'Process', 'Unidentified'].includes(e.key) || !e.keyCode) return;
      const alone = !e.ctrlKey && !e.altKey && !e.metaKey, fkey = /^F\d+$/.test(e.key);
      if (alone && !fkey && !['Pause', 'ScrollLock'].includes(e.key)) return; // a plain letter would stop working everywhere
      const name = /^Key[A-Z]$/.test(e.code) ? e.code[3] : /^Digit\d$/.test(e.code) ? e.code[5] : e.key === ' ' ? 'Space' : e.key.length === 1 ? e.key.toUpperCase() : e.key.replace('Arrow', '');
      set({ on: true, ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, win: e.metaKey, vk: e.keyCode, name });
      setOn(false);
    };
    addEventListener('keydown', f, true);
    return () => removeEventListener('keydown', f, true);
  }, [on]);
  return <button class={'plain hot' + (on ? ' on' : '')} disabled={!value.on} onClick={() => setOn(!on)} onBlur={() => setOn(false)}>{on ? 'Press the keys…' : keyText(value)}</button>;
}

/** Looks only when asked, and installs only when told to. */
function Updates({ version, auto, setAuto, tell, setTell }: { version: string; auto: boolean; setAuto: (on: boolean) => void; tell: boolean; setTell: (on: boolean) => void }) {
  const [busy, setBusy] = useState<'check' | 'install' | null>(null);
  const [found, setFound] = useState<string | null>(null);
  const [said, setSaid] = useState<{ text: string; bad?: boolean } | null>(null);
  const check = async () => {
    setBusy('check'); setSaid(null); setFound(null);
    try { const v = await api.updateCheck(); setFound(v?.version ?? null); if (!v) setSaid({ text: 'You have the newest version.' }); } catch (e) { setSaid({ text: String(e), bad: true }); }
    setBusy(null);
  };
  const install = async () => {
    setBusy('install'); setSaid(null);
    // Edgeless closes and comes back when this works, so there's nothing to show after it.
    try { await api.updateInstall(); setSaid({ text: 'Installing. Edgeless will close and open again.' }); } catch (e) { setSaid({ text: String(e), bad: true }); setBusy(null); }
  };
  return (
    <div class="groups">
      <div><h3>Version {version}</h3>
        <div class="btns"><button class="plain" disabled={!!busy} onClick={check}>{busy === 'check' ? 'Checking…' : 'Check for updates'}</button>
          {found && <button class="main" disabled={!!busy} onClick={install}>{busy === 'install' ? 'Downloading…' : `Update to ${found}`}</button>}</div>
        {(said || found) && <p class={'note' + (said?.bad ? ' bad' : '')} role="status">{said?.text ?? `Version ${found} is ready. Your profiles and settings stay.`}</p>}</div>
      <div><h3>Notices</h3><Switch on={tell} label="Tell me about new versions" set={setTell} />
        <p class="note">{tell ? 'Edgeless looks on GitHub when it starts and a few times a day. It installs nothing without you.' : 'Off: you hear nothing about new versions.'}</p></div>
      <div><h3>Automatic</h3><Switch on={auto} label="Install updates automatically" set={setAuto} />
        <p class="note">{auto ? 'When Edgeless starts, it looks on GitHub and installs a newer version. It closes and opens again to do that.' : 'Off: you choose when to update.'}</p></div>
    </div>
  );
}

export function SettingsPage({ config, status, change, first, say, take, pics, areas }: { areas: { add: () => void; pick: (a: SavedArea) => void; rename: (a: SavedArea) => void; forget: (a: SavedArea) => void }; config: Config; status: Status; change: (c: Config) => void; first: Snapshot; say: (t: string) => void; take: (c: Config, text: string) => void; pics: Pics }) {
  const s = config.settings, set = (p: Partial<Settings>) => change({ ...config, settings: { ...s, ...p } });
  const [auto, setAuto] = useState(first.autostart);
  const [open, setOpen] = useState(false);
  const [list, setList] = useState<{ file: string; profiles: number }[] | null>(null);
  useEffect(() => { if (open) api.backups().then(setList); }, [open]);
  return (
    <div class="settings">
      <section><h2>Look</h2>
        <div class="groups">
          <div><h3>Theme</h3><Choice label="Theme" value={s.theme} options={[['system', 'Match Windows'], ['light', 'Light'], ['dark', 'Dark']]} set={(theme) => set({ theme })} /></div>
          <div><h3>Colors</h3><Choice label="Colors" value={s.colors} options={[['neutral', 'Neutral'], ['windows', 'My Windows color']]} set={(colors) => set({ colors })} /></div>
        </div>
      </section>
      <section><h2>Startup and shortcut</h2>
        <div class="groups">
          <div><h3>Windows</h3><Switch on={auto} label="Start with Windows, in the tray" set={async (on) => { try { setAuto(await api.autostart(on)); } catch (e) { say(`Couldn’t change that: ${e}`); } }} /></div>
          <div><h3>Admin</h3><Switch on={s.runAsAdmin} label="Run as administrator" set={(runAsAdmin) => set({ runAsAdmin })} />
            {s.runAsAdmin && !first.admin && <div class="pair"><span>This starts the next time Edgeless opens.</span><button class="plain" onClick={async () => { if (!(await api.restartAdmin())) say('Windows didn’t give permission'); }}>Restart now</button></div>}
            <p class="note">{!s.runAsAdmin && first.admin ? 'It’s still running as administrator until you quit it.' : `Only needed for games that run as administrator themselves. Windows asks for permission each time Edgeless starts${auto ? ', also when it starts with Windows' : ''}.`}</p></div>
          <div><h3>Tray</h3><Switch on={s.openInTray} label="Opens in tray when launched" set={(openInTray) => set({ openInTray })} /><Switch on={s.closeToTray} label="Closes to tray" set={(closeToTray) => set({ closeToTray })} />
            {(s.openInTray || !s.closeToTray) && <p class="note">{[s.openInTray && 'To see this window, click the tray icon or open Edgeless a second time.', !s.closeToTray && 'The close button now quits Edgeless, so profiles stop being applied.'].filter(Boolean).join(' ')}</p>}</div>
          <div><h3>Shortcut</h3><div class="row"><Switch on={s.hotkey.on} label="" set={(on) => set({ hotkey: { ...s.hotkey, on } })} /><HotkeyBox value={s.hotkey} set={(hotkey) => set({ hotkey })} />{keyText(s.hotkey) !== keyText({ ...s.hotkey, ...usualKeys }) && <button class="link" title={`Back to ${keyText({ ...s.hotkey, ...usualKeys })}`} onClick={() => set({ hotkey: { ...s.hotkey, ...usualKeys } })}>Reset</button>}</div>
            <p class={'note' + (s.hotkey.on && !status.hotkeyOk ? ' bad' : '')}>{s.hotkey.on && !status.hotkeyOk ? `Another program already uses ${keyText(s.hotkey)}. Click it and press something else.` : 'Makes the window you’re using borderless, or puts it back. It works on any app, with or without a profile.'}</p></div>
        </div>
      </section>
      <section><h2>Saved areas</h2>
        <ul class="rows">
          {config.areas.map((a) => { const n = usedBy(a.id, config.profiles).length; return <li class="row-app" key={a.id}><span class="look" title={`Left ${a.rect.x}, top ${a.rect.y}`}><Zone rect={a.rect} screens={status.screens} middle /></span><span class="grow"><b>{a.name}</b><small>{dims(a.rect)}</small><small>{n ? `Used by ${n} profile${n > 1 ? 's' : ''}` : 'Not used'}</small></span><button class="plain" title="Change it on screen" onClick={() => areas.pick(a)}>Change</button><Menu label={`More for ${a.name}`} items={[{ name: 'Rename', run: () => areas.rename(a) }, { name: 'Delete', run: () => areas.forget(a) }]} /></li>; })}
        </ul>
        <div class="pair"><p class="note">Choose these in any profile. Changing one changes it everywhere.</p><button class="plain" onClick={areas.add}><Icon name="plus" />New area</button></div>
      </section>
      <section><h2>New games</h2>
        <div class="groups">
          <div><h3>Ask me</h3><Switch on={s.offer} set={(offer) => set({ offer })} label="When a game without a profile starts" />
            <p class="note">Edgeless knows games by their folder, by Windows’ own list, and by the kind of window they open.</p></div>
          <div><h3>Start from</h3><select aria-label="Start new profiles from" value={s.startFrom} onChange={(e) => set({ startFrom: e.currentTarget.value })}><option value="">Standard settings (whole screen)</option>{config.profiles.map((p) => <option key={p.id} value={p.id}>A copy of {p.name}</option>)}</select></div>
          {s.ignored.length > 0 && <div><h3>Never ask</h3><div class="apps">{s.ignored.map((a) => <span class="app" key={a.exe}><AppIcon app={a} name={a.name} />{a.name}<button aria-label={`Ask about ${a.name} again`} title="Ask again" onClick={() => set({ ignored: s.ignored.filter((x) => x.exe !== a.exe) })}><Icon name="x" /></button></span>)}</div></div>}
        </div>
      </section>
      <section><h2>Covers</h2>
        <div class="groups">
          <div><h3>Online</h3><Switch on={!!pics.art?.online} set={async (online) => { try { await api.artSettings({ online }); await pics.reload(); } catch (e) { say(String(e)); } }} label="Look for covers online" />
            <p class="note">Steam’s own covers on this PC come first, then its store, then SteamGridDB. Only games are looked up, by name or Steam number. Other apps get a card made from their icon.</p></div>
          {pics.art?.online && <div><h3>SteamGridDB</h3>{pics.art.hasKey ? <div class="pair"><span>Your key is saved.</span><button class="plain" onClick={async () => { await api.artSettings({ key: '' }); await pics.reload(); }}>Remove key</button></div>
            : <KeyForm done={pics.reload} intro="Needs a free key of your own. Sign in there with Steam, make a key, and paste it here." />}</div>}
        </div>
      </section>
      <section><h2>Updates</h2>
        <Updates version={first.version} auto={s.autoUpdate} setAuto={(autoUpdate) => set({ autoUpdate })} tell={s.tellUpdates} setTell={(tellUpdates) => set({ tellUpdates, skipVersion: '' })} />
      </section>
      <section><h2>Backups</h2>
        <div class="groups">
          <div><h3>As a file</h3><div class="btns"><button class="plain" onClick={async () => { try { if (await api.exportFile()) say('Everything is exported'); } catch (e) { say(`Couldn’t export: ${e}`); } }}>Export everything</button>
            <button class="plain" onClick={async () => { try { const r = await api.importFile(); if (r) take(r.config, r.whole ? 'Imported. This replaced your profiles and settings.' : r.count === 1 ? 'Added one profile' : `Added ${r.count} profiles`); } catch (e) { say(String(e)); } }}>Import</button></div>
            <p class="note">Holds your profiles, saved areas, settings and covers, but not your SteamGridDB key. To export a single profile, use the menu on its page.</p></div>
          <div><h3>On this PC</h3><button class="plain" onClick={() => setOpen(true)}>Restore an earlier version</button><p class="note">Edgeless keeps copies by itself as you change things.</p></div>
        </div>
        {open && (
          <Modal title="Restore an earlier version" close={() => setOpen(false)}>
            <p>This replaces your profiles and settings. They’re backed up first.</p>
            <ul class="picker">
              {list?.map((b) => <li key={b.file}><button onClick={async () => { try { take(await api.restore(b.file), `Restored ${when(b.file)}`); setOpen(false); } catch (e) { say(String(e)); } }}><span class="grow"><b>{when(b.file)}</b><small>{b.profiles} profile{b.profiles === 1 ? '' : 's'}</small></span></button></li>)}
              {list?.length === 0 && <li class="wait">No backups yet. The first is made the next time you change something.</li>}
            </ul>
          </Modal>
        )}
      </section>
    </div>
  );
}
