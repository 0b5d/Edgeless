import { useEffect } from 'preact/hooks';
import { api } from './api';
import type { Settings } from './model';

const rgb = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const light = (h: string) => { const [r, g, b] = rgb(h).map((v) => { const c = v / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
const contrast = (a: string, b: string) => { const [x, y] = [light(a), light(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const mix = (a: string, b: string, k: number) => '#' + rgb(a).map((v, i) => Math.round(v + (rgb(b)[i] - v) * k).toString(16).padStart(2, '0')).join('');

/** Windows gives seven shades, lightest first. Like its own apps, a dark window uses a light one and the other way round, but never one that's hard to see. */
export function shades(palette: string[], dark: boolean) {
  const base = palette[3] ?? palette[0] ?? '#0078d4';
  const back = dark ? '#262a30' : '#ffffff';
  const tries = dark ? [palette[1], palette[2], palette[0]] : [palette[4], palette[3], palette[5], palette[6]];
  let main = tries.filter(Boolean).find((c) => contrast(c, back) >= 4.5) ?? base;
  for (let i = 0; i < 12 && contrast(main, back) < 4.5; i++) main = mix(main, dark ? '#ffffff' : '#000000', 0.12);
  return { base, main, ink: contrast(main, '#14171a') > contrast(main, '#ffffff') ? '#14171a' : '#ffffff' };
}

/** Puts the chosen theme and colors on the window, and keeps up with Windows while it's open. */
export function useColors({ theme, colors }: Settings) {
  useEffect(() => {
    const root = document.documentElement, system = matchMedia('(prefers-color-scheme: dark)');
    let last = '';
    root.dataset.theme = theme;
    if (colors !== 'windows') { delete root.dataset.colors; return; }
    const paint = async () => {
      if (document.hidden && last) return;
      const palette = await api.accent(), dark = theme === 'dark' || (theme === 'system' && system.matches), now = palette.join() + dark;
      if (now === last) return;
      last = now;
      const s = shades(palette, dark);
      root.style.setProperty('--win', s.main); root.style.setProperty('--win-ink', s.ink); root.style.setProperty('--win-base', s.base);
      root.dataset.colors = 'windows';
    };
    paint();
    const timer = setInterval(paint, 3000);
    system.addEventListener('change', paint);
    return () => { clearInterval(timer); system.removeEventListener('change', paint); };
  }, [theme, colors]);
}
