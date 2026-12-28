import { useCallback, useEffect, useRef, useState } from 'preact/hooks';
import { api, type Art, type Cover } from './api';
import type { Config, Profile, Program } from './model';
import { AppIcon, Icon, Modal } from './parts';

type Box = [x: number, y: number, w: number, h: number];
/** The largest part of `b` with a cover's shape, around its middle or `at` (0 to 1) across. */
const shape = ([x, y, w, h]: Box, at = 0.5): Box => { const cw = Math.min(w, (h * 2) / 3), ch = cw * 1.5; return [x + (w - cw) * at, y + (h - ch) / 2, cw, ch]; };

/** Pictures are shown about 104 pixels wide, so a small copy is kept. */
const small = (src: string) => new Promise<string>((ok, no) => {
  const img = new Image();
  img.onload = () => {
    // Wide pictures are cropped to a cover's shape here, not by the window every time.
    const W = 320, H = 480, [x, y, w, h] = shape([0, 0, img.width, img.height]);
    const c = document.createElement('canvas');
    c.width = W; c.height = H;
    const g = c.getContext('2d')!;
    g.imageSmoothingQuality = 'high';
    g.fillStyle = '#1c2126'; g.fillRect(0, 0, W, H);
    g.drawImage(img, x, y, w, h, 0, 0, W, H);
    ok(c.toDataURL('image/jpeg', 0.88));
  };
  img.onerror = () => no('That isn’t a picture Edgeless can show');
  img.src = src;
});

export type Pics = { art: Art | null; of: (p: Profile) => string | undefined; put: (id: string, by: 'user' | 'none' | 'again', src?: string) => Promise<void>; reload: () => Promise<void> };
/** Every profile's picture. Missing ones are looked up one by one, in the background. */
export function useArt(config: Config): Pics {
  const [art, setArt] = useState<Art | null>(null);
  const busy = useRef(false);
  const tried = useRef(new Set<string>());
  const reload = useCallback(async () => { tried.current.clear(); setArt(await api.art()); }, []);
  // Another app on a profile can mean another game. The answer says which ones to look at again.
  const apps = config.profiles.map((p) => p.id + p.name + (p.app?.exe ?? '') + p.game).join();
  useEffect(() => { const t = setTimeout(reload, art ? 1500 : 0); return () => clearTimeout(t); }, [apps]);
  useEffect(() => {
    if (!art || busy.current) return;
    const p = config.profiles.find((x) => !art.items[x.id] && !tried.current.has(x.id));
    if (!p) return;
    busy.current = true;
    tried.current.add(p.id);
    (async () => {
      let data: string | null = null;
      try { const found = await api.artFind(p.id); if (found) await api.artPut(p.id, 'auto', (data = await small(found))); } catch { data = null; }
      busy.current = false;
      setArt((a) => a && { ...a, items: { ...a.items, [p.id]: { by: data ? 'auto' : 'miss', data } } });
    })();
  }, [art, apps]);
  const put: Pics['put'] = async (id, by, src) => {
    const data = src ? await small(src) : null;
    await api.artPut(id, by, data);
    tried.current.delete(id);
    setArt((a) => { if (!a) return a; const items = { ...a.items }; if (by === 'again') delete items[id]; else items[id] = { by, data }; return { ...a, items }; });
  };
  return { art, put, reload, of: (p) => art?.items[p.id]?.data ?? undefined };
}

/** The color an icon is mostly made of, so an app without a cover still gets a picture of its own. */
const tints = new Map<string, string>();
function useTint(icon?: string | null) {
  const [c, setC] = useState(icon ? tints.get(icon) : undefined);
  useEffect(() => {
    if (!icon) return setC(undefined);
    if (tints.has(icon)) return setC(tints.get(icon));
    let on = true;
    const img = new Image();
    img.onload = () => {
      const N = 24, k = document.createElement('canvas'); k.width = k.height = N;
      const g = k.getContext('2d', { willReadFrequently: true })!;
      g.drawImage(img, 0, 0, N, N);
      const d = g.getImageData(0, 0, N, N).data, sum = [0, 0, 0]; let all = 0;
      for (let i = 0; i < d.length; i += 4) {
        const hi = Math.max(d[i], d[i + 1], d[i + 2]), lo = Math.min(d[i], d[i + 1], d[i + 2]);
        // Colorful, solid pixels count most. Black, white and gray barely do.
        const w = (d[i + 3] / 255) * (0.02 + ((hi - lo) / 255) ** 1.5);
        for (let j = 0; j < 3; j++) sum[j] += d[i + j] * w;
        all += w;
      }
      const m = all > 0 ? sum.map((v) => v / all) : [110, 120, 130];
      // Kept away from the very light end, where a white icon would vanish.
      const top = Math.max(...m, 1), f = top > 190 ? 190 / top : top < 70 ? 70 / top : 1;
      const out = `rgb(${m.map((v) => Math.round(v * f)).join(' ')})`;
      tints.set(icon, out);
      if (on) setC(out);
    };
    img.src = icon;
    return () => { on = false; };
  }, [icon]);
  return c;
}
/** A cover, or a card in the app's own color with its icon on it. */
export const Pic = ({ src, app, name }: { src?: string | null; app?: Program | null; name: string }) => {
  const c = useTint(src ? null : app?.icon);
  return src ? <img class="pic" src={src} alt="" draggable={false} /> : <span class="pic made" style={c ? { '--c': c } : undefined}><AppIcon app={app} name={name} /></span>;
};

export function ArtPicker({ p, pics, close, say }: { p: Profile; pics: Pics; close: () => void; say: (t: string) => void }) {
  const [term, setTerm] = useState(p.name.replace(/\s*[([].*$/, '') || p.app?.name || '');
  const [found, setFound] = useState<Cover[] | null>(null);
  const [trouble, setTrouble] = useState('');
  const [taking, setTaking] = useState<string | null>(null);
  const [bad, setBad] = useState<string[]>([]);
  const turn = useRef(0);
  const look = async (t: string) => {
    const me = ++turn.current;
    if (!t.trim() || !pics.art?.online) return setFound([]);
    setFound(null); setBad([]);
    const r = await api.artSearch(t.trim());
    if (me !== turn.current) return;
    setFound(r.covers); setTrouble(r.trouble ?? '');
  };
  useEffect(() => { look(term); }, [pics.art?.hasKey]);
  const now = pics.art?.items[p.id];
  const use = async (by: 'user' | 'none' | 'again', get?: () => Promise<string | null>) => {
    try {
      const src = get ? await get() : null;
      if (get && !src) return setTaking(null);
      await pics.put(p.id, by, src ?? undefined);
      close();
    } catch (e) { setTaking(null); say(String(e)); }
  };
  const list = found?.filter((c) => !bad.includes(c.url));
  return (
    <Modal wide title={`Picture for ${p.name}`} close={close}>
      {pics.art?.online ? (
        <>
          <form class="find" onSubmit={(e) => { e.preventDefault(); look(term); }}>
            <label class="search"><Icon name="search" /><input value={term} aria-label="Search for a game" placeholder="Search for a game" spellcheck={false} onInput={(e) => setTerm(e.currentTarget.value)} /></label><button class="plain">Search</button>
          </form>
          <ul class="covers">
            {!found && <li class="wait">Looking…</li>}
            {found && !list!.length && <li class="wait">{trouble || (term.trim() ? 'No covers found. Try the game’s full name.' : 'Search for a game, or choose a picture of your own.')}</li>}
            {list?.map((c) => (
              <li key={c.url}><button disabled={!!taking} title={c.game} onClick={() => { setTaking(c.url); use('user', () => api.artFetch(c.url)); }}>
                <img src={c.thumb} alt={`${c.game}, ${c.by ? `by ${c.by}` : 'official'}`} loading="lazy" onError={() => setBad((b) => [...b, c.url])} />
                <small>{taking === c.url ? 'Getting it…' : c.by ? `by ${c.by}` : 'Official'}</small></button></li>
            ))}
          </ul>
          {!pics.art.hasKey && <KeyForm done={pics.reload} intro="Want more choices, and games that aren’t on Steam? Add a free key from SteamGridDB." />}
        </>
      ) : <p>Looking online for pictures is off in Settings. You can still choose one of your own.</p>}
      <div class="end">
        <button class="plain" onClick={() => use('user', api.artFile)}><Icon name="folder" />Choose a file</button>
        {now?.by !== 'auto' && <button class="plain" onClick={() => use('again')}>Find it for me</button>}
        {now?.data && <button class="plain later" onClick={() => use('none')}>No picture</button>}
      </div>
    </Modal>
  );
}

export function KeyForm({ intro, done }: { intro: string; done: () => Promise<void> }) {
  const [key, setKey] = useState('');
  const [state, setState] = useState<'' | 'busy' | string>('');
  return (
    <form class="keyform" onSubmit={async (e) => { e.preventDefault(); if (!key.trim()) return; setState('busy'); try { await api.artSettings({ key }); setKey(''); setState(''); await done(); } catch (x) { setState(String(x)); } }}>
      <p class="note">{intro}</p>
      <div class="inline"><input type="password" autocomplete="off" value={key} aria-label="SteamGridDB key" placeholder="Paste your key" spellcheck={false} onInput={(e) => setKey(e.currentTarget.value)} />
        <button class="plain" disabled={!key.trim() || state === 'busy'}>{state === 'busy' ? 'Checking…' : 'Add key'}</button><button type="button" class="plain" onClick={() => api.artKeyPage()}>Get a key</button></div>
      {state && state !== 'busy' && <p class="note bad" role="alert">{state}</p>}
    </form>
  );
}
