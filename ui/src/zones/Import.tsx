import { useEffect, useState } from 'preact/hooks';
import { api } from '../api';
import { type Found, layoutsFor, ratio, type Status, suits, type Zoning } from './model';
import type { Config } from '../model';
import { Modal } from '../parts';
import { Mini } from './bits';

/** Layouts made in FancyZones: all of them, or only some. */
export function Import({ config, status, close, done }: { config: Zoning; status: Status; close: () => void; done: (c: Config, n: number) => void }) {
  const [file, setFile] = useState<string | null>(null);
  const [found, setFound] = useState<Found[] | null>(null);
  const [trouble, setTrouble] = useState('');
  const [off, setOff] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  // Grids don't say which screen they were made for. One of each shape is enough to choose from.
  const kinds = status.screens.filter((s, i, all) => all.findIndex((o) => ratio(o.full.w, o.full.h) === ratio(s.full.w, s.full.h)) === i);
  const [kind, setKind] = useState((kinds.find((s) => s.primary) ?? kinds[0])?.id ?? '');
  const size = kinds.find((s) => s.id === kind)?.full ?? { w: 1920, h: 1080 };
  useEffect(() => { setTrouble(''); api.fancyRead(file, size).then((r) => { setFound(r.found); setOff(new Set(r.found.filter((f) => f.have).map((f) => f.layout.id))); }).catch((e) => { setFound(null); setTrouble(String(e)); }); }, [file, kind]);
  const all = found ?? [], chosen = all.filter((f) => !off.has(f.layout.id));
  const flip = (id: string) => setOff((o) => { const n = new Set(o); if (!n.delete(id)) n.add(id); return n; });
  const other = async () => { const f = await api.fancyFile().catch(() => null); if (f) setFile(f); };
  const go = async () => { setBusy(true); try { done(await api.fancyBring(chosen.map((f) => f.layout)), chosen.length); } catch (e) { setTrouble(String(e)); setBusy(false); } };
  return <Modal title="Import from FancyZones" wide close={close}>
    {trouble ? <p class="note">{trouble === 'none' ? (file ? 'That file can’t be opened.' : 'No FancyZones layouts on this PC. If you have a copy of custom-layouts.json somewhere, choose it below.') : trouble}</p>
      : !found ? null : !all.length ? <p class="note">FancyZones has no layouts of your own to bring in. Its ready-made ones are here already.</p> : <>
        <div class="pair"><label class="zcheck"><input type="checkbox" checked={off.size === 0} ref={(e) => { if (e) e.indeterminate = chosen.length > 0 && off.size > 0; }} onChange={(e) => setOff(e.currentTarget.checked ? new Set() : new Set(all.map((f) => f.layout.id)))} />Select all</label>
          {kinds.length > 1 && <label class="inline"><span>Grids are for</span><select value={kind} onChange={(e) => setKind(e.currentTarget.value)}>{kinds.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}</select></label>}</div>
        <div class="finds">{all.map(({ layout: l, have }) => <label key={l.id} class={'zfind' + (off.has(l.id) ? ' out' : '')}><input type="checkbox" checked={!off.has(l.id)} onChange={() => flip(l.id)} /><span class="frame"><Mini zones={l.zones} w={l.w} h={l.h} room={230} tall={82} /></span><b>{l.name}</b><small>{l.zones.length} {l.zones.length === 1 ? 'zone' : 'zones'}{have ? ', you already have this one' : status.screens.some((s) => suits(l, s.full)) ? '' : `, for a ${ratio(l.w, l.h)} screen`}</small></label>)}</div>
        <p class="note">FancyZones keeps its own copy. You have {layoutsFor(config, size).length} layouts for this shape now.</p>
      </>}
    <div class="end"><button class="plain" onClick={other}>Choose a file</button><span class="grow" /><button class="plain" onClick={close}>Cancel</button><button class="main" disabled={!chosen.length || busy} onClick={go}>{chosen.length ? `Import ${chosen.length} ${chosen.length === 1 ? 'layout' : 'layouts'}` : 'Import'}</button></div>
  </Modal>;
}
