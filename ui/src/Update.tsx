import { useEffect, useState } from 'preact/hooks';
import { api, type Found } from './api';
import { NEWS } from './news';

const Notes = ({ of }: { of: string[] }) => (of.length ? <ul class="news">{of.map((n) => <li key={n}>{n}</li>)}</ul> : null);

/** At the top of the window: what changed with the last update, and a newer version if there's one. */
export function UpdateNotices({ version, seen, sawIt }: { version: string; seen: string; sawIt: () => void }) {
  const [found, setFound] = useState<Found | null>(null);
  const [busy, setBusy] = useState(false);
  const [bad, setBad] = useState('');
  useEffect(() => { api.onUpdate(setFound); api.updatePending().then(setFound); }, []);
  const go = async () => { setBusy(true); setBad(''); try { await api.updateInstall(); } catch (e) { setBad(String(e)); setBusy(false); } };
  return (
    <>
      {seen !== version && <div class="ask" role="status"><div><b>What’s new in {version}</b><Notes of={NEWS} /></div><div class="btns"><button class="plain" onClick={sawIt}>Got it</button></div></div>}
      {found && <div class="ask upd" role="status"><div><b>Edgeless {found.version} is available</b><Notes of={found.notes} />
        {bad ? <p class="bad" role="alert">{bad}</p> : <p>Edgeless closes, installs it and opens again. <button class="link" onClick={() => api.updateDismiss('never')}>Never tell me about updates</button></p>}</div>
        <div class="btns"><button class="main" disabled={busy} onClick={go}>{busy ? 'Downloading…' : 'Update now'}</button>
          <button class="plain" disabled={busy} onClick={() => api.updateDismiss('later')}>Not now</button>
          <button class="plain" disabled={busy} onClick={() => api.updateDismiss('skip')}>Skip this version</button></div></div>}
    </>
  );
}
