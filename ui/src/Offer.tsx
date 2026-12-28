import { useEffect, useRef } from 'preact/hooks';
import { api, soon } from './api';
import { Pic } from './art';
import type { Offer, Settings } from './model';
import { Icon } from './parts';
import { useColors } from './colors';

/** The note in the corner when a game without a profile starts. Goes away by itself. */
export function OfferCard({ offer, settings }: { offer: Offer; settings: Settings }) {
  const done = useRef(false);
  const say = (what: 'go' | 'set' | 'never' | 'close') => { if (done.current) return; done.current = true; api.offerAnswer(what); };
  useColors(settings);
  useEffect(() => { soon(() => api.offerShow()); }, []);
  return (
    <div class="offer" role="dialog" aria-label={`Set up ${offer.app.name}`}>
      <Pic app={offer.app} name={offer.app.name} />
      <div><h1>{offer.app.name}</h1><p>New here. Make it borderless?</p><button class="never" onClick={() => say('never')}>Never ask for this app</button></div>
      <div class="btns"><button class="main" onClick={() => say('go')}>Go borderless</button><button class="plain" onClick={() => say('set')}>Choose settings</button></div>
      <button class="icon x" aria-label="Not now" onClick={() => say('close')}><Icon name="x" /></button>
      <i class="left" onAnimationEnd={() => say('close')} />
    </div>
  );
}
