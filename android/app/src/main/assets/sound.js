// Tells the app what this page plays, so that it can go on in the background, and lets the notification and the car control it.
(() => {
  const port = window.blinkrPort;
  if (!port) return;
  const id = Math.random().toString(36).slice(2, 12), json = JSON.stringify;
  const seen = new Set(), watched = new WeakSet(), waiting = new WeakMap(), began = new WeakMap(), acts = {};
  let now = null, said = '', moved = false, due = 0, looked = 0;
  const soon = () => { due ||= setTimeout(look, 30); };

  // What the page itself says about the song or video, and what it does for Next. Without this part in the web engine, a simple one
  // takes its place, so that sites still fill it in.
  let about = navigator.mediaSession;
  if (about) {
    const own = Object.getPrototypeOf(about);
    own.setActionHandler = new Proxy(own.setActionHandler, {
      apply(f, self, args) {
        const r = Reflect.apply(f, self, args);
        acts[args[0]] = args[1];
        soon();
        return r;
      },
    });
  } else {
    about = { metadata: null, playbackState: 'none', setActionHandler(name, does) { acts[name] = does; soon(); }, setPositionState() {}, setMicrophoneActive() {}, setCameraActive() {} };
    Object.defineProperty(Navigator.prototype, 'mediaSession', { configurable: true, enumerable: true, get: () => about });
    const MediaMetadata = class MediaMetadata {
      constructor({ title = '', artist = '', album = '', artwork = [] } = {}) {
        Object.assign(this, { title, artist, album, artwork: [...artwork].map(a => ({ sizes: '', type: '', ...a, src: new URL(a.src, document.baseURI).href })) });
      }
    };
    Object.defineProperty(window, 'MediaMetadata', { configurable: true, writable: true, value: MediaMetadata });
  }

  // Something that can be heard. Not a short sound of a page, not a silent film, and not a video call. The engine counts what it has
  // decoded, except for some live broadcasts, where both counts stay at 0.
  const sounds = e => !(e.webkitAudioDecodedByteCount === 0) || e.webkitVideoDecodedByteCount === 0 && Date.now() - (began.get(e) ?? Infinity) > 1500;
  const loud = e => !e.paused && !e.ended && !e.muted && e.volume > 0 && e.duration >= 5 && !(e.srcObject instanceof MediaStream) && sounds(e);
  const picture = list => {
    const wide = a => parseInt(a.sizes, 10) || 0;
    const all = [...(list ?? [])].sort((a, b) => wide(a) - wide(b));
    return (all.find(a => wide(a) >= 256) ?? all[all.length - 1])?.src ?? '';
  };

  function look() {
    due = 0;
    looked = Date.now();
    if (!now || !loud(now)) now = [...seen].filter(loud).pop() ?? now;
    if (!now) return;
    const on = loud(now), m = about.metadata, length = isFinite(now.duration) ? now.duration : 0;
    if (!on && !said) return; // nothing was heard yet
    const s = { on, title: m?.title ?? '', artist: m?.artist ?? '', album: m?.album ?? '', art: picture(m?.artwork), length, rate: Math.abs(now.currentTime - waiting.get(now)) < 0.3 ? 0 : now.playbackRate, next: !!acts.nexttrack, prev: !!acts.previoustrack };
    const key = json(s);
    if (key === said && !moved) return;
    said = key;
    moved = false;
    port.postMessage('sound\n' + json({ id, at: now.currentTime, ...s }));
  }

  const hear = e => {
    const x = e.currentTarget;
    if (e.type === 'timeupdate') { if (Date.now() - looked > (now && loud(now) ? 1000 : 200)) soon(); return; }
    seen.add(x);
    if (seen.size > 20) for (const old of seen) if (old.paused && old !== now) seen.delete(old);
    if (e.type === 'waiting') waiting.set(x, x.currentTime); else if (e.type === 'playing' || e.type === 'pause') waiting.delete(x);
    if (e.type === 'playing' && !began.has(x)) began.set(x, Date.now());
    if (e.type === 'emptied') began.delete(x);
    if (x === now || !now) moved = true;
    soon();
  };
  const watch = x => {
    if (!(x instanceof HTMLMediaElement) || watched.has(x)) return;
    watched.add(x);
    for (const n of ['play', 'playing', 'pause', 'ended', 'waiting', 'seeked', 'ratechange', 'volumechange', 'durationchange', 'emptied', 'timeupdate']) x.addEventListener(n, hear);
    seen.add(x);
    soon();
  };
  for (const n of ['play', 'playing']) document.addEventListener(n, e => watch(e.target), true);
  // Players often use an element that is not in the page.
  const proto = HTMLMediaElement.prototype;
  proto.play = new Proxy(proto.play, { apply(f, self, args) { try { watch(self); } catch {} return Reflect.apply(f, self, args); } });

  const NAMES = { play: 'play', pause: 'pause', next: 'nexttrack', prev: 'previoustrack', seek: 'seekto' };
  port.addEventListener('message', e => {
    const [to, what, value] = String(e.data).split('\n');
    if (to !== 'sound' || !now) return;
    const plain = {
      play: () => now.paused && now.play()?.catch?.(() => {}),
      pause: () => seen.forEach(x => { if (loud(x)) x.pause(); }),
      seek: () => { now.currentTime = Number(value); },
    }[what];
    const own = acts[NAMES[what]];
    if (typeof own !== 'function') return plain?.();
    try { own({ action: NAMES[what], ...(what === 'seek' && { seekTime: Number(value), fastSeek: false }) }); } catch {}
    if (what === 'play' || what === 'pause') setTimeout(plain, 500); // in case the page did not do it
  });
  addEventListener('pagehide', () => { if (said) port.postMessage('sound\n' + json({ id, gone: true })); });
})();
