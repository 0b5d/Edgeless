import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';
import { type Hotkey, keyText, type Program } from './model';

const P: Record<string, string> = {
  search: 'M7 2.5a4.5 4.5 0 100 9 4.5 4.5 0 000-9zM10.4 10.4L14 14', info: 'M8 2a6 6 0 100 12A6 6 0 008 2zM8 7.4v3.4M8 5.1h.01', min: 'M3 8h10', max: 'M5 3.5h6A1.5 1.5 0 0112.5 5v6a1.5 1.5 0 01-1.5 1.5H5A1.5 1.5 0 013.5 11V5A1.5 1.5 0 015 3.5z', close: 'M3.8 3.8l8.4 8.4M12.2 3.8l-8.4 8.4', pin: 'M5.800 2.500h4.400M6.600 2.500v4L4.300 9.200h7.400L9.400 6.500v-4M8 9.200v4.300', cards: 'M2.5 3h4.5v10H2.5zM9 3h4.5v10H9z', windows: 'M2 3.5h8.5v6.5H2zM5.5 12.5H14V6', sliders: 'M2 5h7M12.5 5H14M2 11h1.5M7 11h7M10.7 3.3v3.4M5.2 9.3v3.4',
 
  plus: 'M8 3v10M3 8h10', minus: 'M3 8h10', pen: 'M3 13l.6-2.6L11 3l2 2-7.4 7.4zM9.6 4.4l2 2', x: 'M4 4l8 8M12 4l-8 8', desktop: 'M2 3h12v8H2zM6 14h4M8 11v3', folder: 'M2 4h4l1.5 2H14v7H2z', lock: 'M4 7.5h8v5.5H4zM5.7 7.5V5.6a2.3 2.3 0 014.6 0v1.9', up: 'M4 10l4-4 4 4', down: 'M4 6l4 4 4-4', grip: 'M6 4h.01M10 4h.01M6 8h.01M10 8h.01M6 12h.01M10 12h.01', check: 'M3 8.5l3.2 3.2L13 5', back: 'M9.5 3.5L5 8l4.5 4.5', list: 'M2.5 4h11M2.5 8h11M2.5 12h7', more: 'M3.5 8h.01M8 8h.01M12.5 8h.01',
  cols: 'M2.5 3.5h11v9h-11zM8 3.5v9', rows: 'M2.5 3.5h11v9h-11zM2.5 8h11', merge: 'M2.5 3.5h11v9h-11zM5 8h6M5 8l1.500-1.500M5 8l1.500 1.500M11 8L9.500 6.500M11 8L9.500 9.500', newzone: 'M2.5 3.5h11v9h-11zM8 6v4M6 8h4', trash: 'M3 4.500h10M6 4.500V3h4v1.500M4.500 4.500L5 13h6l.5-8.500', undo: 'M6 3L2.500 6.500 6 10M3 6.500h6.500a3.300 3.300 0 010 6.500H7', redo: 'M10 3l3.500 3.500L10 10M13 6.500H6.500a3.300 3.300 0 000 6.500H9',
  zones: 'M2 3.500h12v9H2zM6 3.500v9M6 8h8', middle: 'M5 5h6v6H5zM8 1.500V3M8 13v1.500M1.500 8H3M13 8h1.500', left: 'M2.500 2v12M5.500 5h7.500v6H5.500z', right: 'M13.500 2v12M3 5h7.500v6H3z', top: 'M2 2.500h12M5 5.500h6V13H5z', bottom: 'M2 13.500h12M5 3h6v7.500H5z', fill: 'M2.500 3h11v10h-11zM5.500 7V5.500H7M9 10.500h1.500V9', import: 'M8 2.500v7M5 6.700L8 9.700l3-3M2.500 11v2.500h11V11',
  gear: 'M8 5.6a2.4 2.4 0 100 4.8 2.4 2.4 0 000-4.8zM8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6L5 5M11 11l1.4 1.4M3.6 12.4L5 11M11 5l1.4-1.4',
};
export const Icon = ({ name }: { name: string }) => <svg class={'ic ' + name} viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d={P[name]} fill="none" stroke="currentColor" stroke-width={name === 'more' ? 2.4 : name === 'grip' ? 2 : 1.5} stroke-linecap="round" stroke-linejoin="round" /></svg>;
export const AppIcon = ({ app, name }: { app?: Program | null; name: string }) => app?.icon ? <img class="glyph" src={app.icon} alt="" /> : <span class="glyph">{(app?.name ?? name).trim()[0]?.toUpperCase() ?? '?'}</span>;
export const Switch = ({ on, set, label }: { on: boolean; set: (b: boolean) => void; label: string }) => (
  <label class="switch"><input type="checkbox" role="switch" checked={on} onChange={(e) => set(e.currentTarget.checked)} /><span class="track" /><span>{label}</span></label>
);
export function Choice<T extends string | number>({ value, options, set, label }: { value: T; options: [T, string, string?][]; set: (v: T) => void; label: string }) {
  return <div class="choice" role="radiogroup" aria-label={label}>{options.map(([v, n, title]) => <button title={title} key={String(v)} role="radio" aria-checked={v === value} onClick={() => set(v)}>{n}</button>)}</div>;
}
export function Menu({ label, items }: { label: string; items: { name: string; run: () => void }[] }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const off = (e: Event) => { if (!(e.target instanceof Node) || !ref.current?.contains(e.target)) setOpen(false); };
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false);
    addEventListener('pointerdown', off); addEventListener('keydown', esc);
    return () => { removeEventListener('pointerdown', off); removeEventListener('keydown', esc); };
  }, [open]);
  return <div class="menu" ref={ref}><button class="icon" aria-label={label} aria-expanded={open} onClick={() => setOpen(!open)}><Icon name="more" /></button>{open && <div class="pop">{items.map((i) => <button key={i.name} onClick={() => { setOpen(false); i.run(); }}>{i.name}</button>)}</div>}</div>;
}
export function Modal({ title, close, children, wide }: { title: string; wide?: boolean; close: () => void; children: ComponentChildren }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { ref.current?.showModal(); }, []);
  return <dialog ref={ref} class={wide ? 'broad' : ''} onClose={close} onClick={(e) => e.target === ref.current && close()} aria-label={title}><div class="inner"><h2>{title}<button class="icon" aria-label="Close" onClick={close}><Icon name="x" /></button></h2>{children}</div></dialog>;
}

const T: Record<string, string> = {
  size: 'M3 7V4.5A1.5 1.5 0 0 1 4.5 3H7M13 3h2.5A1.5 1.5 0 0 1 17 4.5V7M17 13v2.5a1.5 1.5 0 0 1-1.5 1.5H13M7 17H4.5A1.5 1.5 0 0 1 3 15.5V13M7 7.5h6v5H7z', behavior: 'M3 4.5h14v11H3zM3 8h14M5.6 6.3h.01M8 6.3h.01',
  layout: 'M3 4.500h14v11H3zM8 4.500v11M8 10h9', apps: 'M3.500 3.500h5v5h-5zM11.500 3.500h5v5h-5zM3.500 11.500h5v5h-5zM11.500 11.500h5v5h-5z', max: 'M12 3.500h4.500V8M16.500 3.500L11 9M8 16.500H3.500V12M3.500 16.500L9 11', swap: 'M4 7h11M12.500 4.500L15 7l-2.500 2.500M16 13H5M7.500 10.500L5 13l2.500 2.500',
  cursor: 'M5 3l10.5 6.8-4.8 1-2.6 4.4z', advanced: 'M4 6h6M14 6h2M4 14h2M10 14h6M12 4v4M8 12v4',
};
export const TabIcon = ({ name }: { name: string }) => <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true"><path d={T[name]} fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" /></svg>;
/** One line of a list of rules. If there's more to say about it, its name opens that. */
export function Rule({ label, note, children }: { label: string; note?: ComponentChildren; children: ComponentChildren }) {
  const [open, setOpen] = useState(false);
  return <div class="rule"><div class="line">{note ? <button class="why" aria-expanded={open} onClick={() => setOpen(!open)}>{label}<Icon name="info" /></button> : <span class="why">{label}</span>}<div class="val">{children}</div></div>{open && <p class="note">{note}</p>}</div>;
}
export const Toggle = ({ on, set, label, off, title }: { on: boolean; set: (b: boolean) => void; label: string; off?: boolean; title?: string }) => (
  <label class="switch bare" title={title}><input type="checkbox" role="switch" aria-label={label} checked={on} disabled={off} onChange={(e) => set(e.currentTarget.checked)} /><span class="track" /></label>
);

/** A number box that only passes on whole numbers, once you've stopped typing or stepped with the arrows. */
export function Num({ label, value, set, min = -20000, max = 20000 }: { label?: string; value: number; set: (n: number) => void; min?: number; max?: number }) {
  const [text, setText] = useState(String(value));
  const mine = useRef(value), timer = useRef(0);
  useEffect(() => { if (value !== mine.current) { clearTimeout(timer.current); mine.current = value; setText(String(value)); } }, [value]);
  const take = (t: string, now = false) => {
    setText(t);
    clearTimeout(timer.current);
    if (!/^-?\d+$/.test(t.trim())) return;
    const n = Math.min(max, Math.max(min, parseInt(t, 10)));
    const done = () => { if (n !== mine.current) { mine.current = n; set(n); } };
    if (now) { done(); setText(String(n)); } else timer.current = setTimeout(done, 450) as unknown as number;
  };
  const now = useRef(text);
  now.current = text;
  /** One step. Kept quickly, so a game follows along while you hold the button. */
  const nudge = (d: number) => {
    const n = Math.min(max, Math.max(min, (parseInt(now.current, 10) || 0) + d));
    now.current = String(n);
    setText(now.current);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => { if (n !== mine.current) { mine.current = n; set(n); } }, 70) as unknown as number;
  };
  const hold = (d: number) => (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const size = e.shiftKey ? 10 : 1, el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    nudge(d * size);
    let every = 0;
    const wait = setTimeout(() => { every = setInterval(() => nudge(d * size), 55) as unknown as number; }, 380);
    const stop = () => { clearTimeout(wait); clearInterval(every); };
    el.addEventListener('pointerup', stop, { once: true }); el.addEventListener('pointercancel', stop, { once: true }); el.addEventListener('lostpointercapture', stop, { once: true });
  };
  const box = <span class="spin"><input inputMode="numeric" value={text} aria-label={label} spellcheck={false} onInput={(e) => take(e.currentTarget.value)} onBlur={() => take(/^-?\d+$/.test(now.current.trim()) ? now.current : String(mine.current), true)}
    onKeyDown={(e) => { if (e.key === 'Enter') take(now.current, true); const d = e.key === 'ArrowUp' ? 1 : e.key === 'ArrowDown' ? -1 : 0; if (d) { e.preventDefault(); nudge(d * (e.shiftKey ? 10 : 1)); } }} />
    <span class="arrows">{([['up', 1, 'More'], ['down', -1, 'Less']] as const).map(([name, d, word]) => <button key={name} type="button" tabIndex={-1} aria-label={`${word}${label ? `: ${label}` : ''}`} title="Hold to keep going. With Shift, 10 at a time." disabled={d > 0 ? value >= max : value <= min} onPointerDown={hold(d)}><Icon name={name} /></button>)}</span></span>;
  return label ? <label class="num">{label}{box}</label> : box;
}

/** The buttons as Windows numbers them. The left one stays an ordinary click. */
const BUTTONS: Record<number, [number, string]> = { 1: [4, 'Middle click'], 2: [2, 'Right click'], 3: [5, 'Back button'], 4: [6, 'Forward button'] };
/** `mouse`: a mouse button will do too, together with Ctrl or the like. */
export function HotkeyBox({ value, set, mouse }: { value: Hotkey; set: (h: Hotkey) => void; mouse?: boolean }) {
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
    const press = (e: MouseEvent) => {
      const b = BUTTONS[e.button];
      if (!b) return;
      e.preventDefault(); e.stopPropagation();
      if (!e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) return;
      set({ on: true, ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, win: e.metaKey, vk: b[0], name: b[1] });
      // The menu or the page going back would come with letting go of the button.
      setTimeout(() => setOn(false), 250);
    };
    const quiet = (e: Event) => e.preventDefault();
    addEventListener('keydown', f, true);
    if (mouse) { addEventListener('mousedown', press, true); addEventListener('mouseup', quiet, true); addEventListener('contextmenu', quiet, true); addEventListener('auxclick', quiet, true); }
    return () => { removeEventListener('keydown', f, true); removeEventListener('mousedown', press, true); removeEventListener('mouseup', quiet, true); removeEventListener('contextmenu', quiet, true); removeEventListener('auxclick', quiet, true); };
  }, [on]);
  return <button class={'plain hot' + (on ? ' on' : '')} disabled={!value.on} onClick={() => setOn(!on)} onBlur={() => setOn(false)}>{on ? mouse ? 'Press keys or a mouse button…' : 'Press the keys…' : keyText(value)}</button>;
}
