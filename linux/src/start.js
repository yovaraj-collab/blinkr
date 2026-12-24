// YouTube makes a player wait for the length of the ads it planned, even when no ad is shown: about 14 seconds of
// spinner. The wait is kept on YouTube's side, so it can't be shortened later. The way around it is to ask for the video
// without ads in the first place. The filter lists try that for the computer site, but in this web engine it takes no
// effect. This does it for all of YouTube's sites, and asks once more, in another way, when a video still has to wait.
(() => {
  if (!/^(www|m|music)\.youtube\.com$/.test(location.hostname) || location.pathname.startsWith('/embed/')) return;

  // Ways to ask, the first one first. Each one includes those before it.
  const WAYS = location.hostname === 'www.youtube.com' ? [
    r => { r.params = 'eAFgAQ'; }, // a player that shows no ads
    (r, all) => { const c = (r.context?.client ? r : all).context; c.client = { ...c.client, clientScreen: 'CHANNEL' }; },
  ] : [
    r => { r.playbackContext = { ...r.playbackContext, adPlaybackContext: { ...r.playbackContext.adPlaybackContext, pyv: true } }; },
    r => { r.playbackContext.contentPlaybackContext = { ...r.playbackContext.contentPlaybackContext, isInlinePlaybackNoAd: true }; },
    (r, all) => { const c = (r.context?.client ? r : all).context; c.client = { ...c.client, clientScreen: 'CHANNEL' }; },
  ];
  const REFUSED = '/youtube/answer/3037019'; // the help page YouTube names when it doesn't accept a changed request
  const SMALL = 4096; // bytes. An answer with video in it is larger

  let way = 0; // -1: ask as YouTube does
  let busy = false; // between asking again and the new request
  const asked = new Map(); // video -> the way it was asked for, by us
  const again = new Map(); // video -> how often it was asked for again

  const premium = () => { // no ads there, and changed requests would lose the better formats
    try { return JSON.stringify(window.ytInitialData?.topbar ?? '').includes('PREMIUM_LOGO'); } catch { return false; }
  };
  const isPlayer = o => !!o?.playbackContext?.contentPlaybackContext;

  // The request is changed on a copy, so the page's own object stays as it was.
  const change = o => {
    if (way < 0 || !o || typeof o !== 'object' || location.pathname.startsWith('/shorts/')) return o;
    const inner = !isPlayer(o) && isPlayer(o.playerRequest);
    if (!inner && !isPlayer(o) || premium()) return o;
    const all = { ...o, context: { ...o.context } };
    const r = inner ? all.playerRequest = { ...o.playerRequest } : all;
    if (r.context) r.context = { ...r.context };
    for (let i = 0; i <= way; i++) WAYS[i](r, all);
    const id = r.videoId ?? all.videoId;
    if (id) asked.set(id, way);
    busy = false;
    return all;
  };
  JSON.stringify = new Proxy(JSON.stringify, {
    apply(f, self, args) {
      try { args[0] = change(args[0]); } catch {}
      return Reflect.apply(f, self, args);
    },
  });

  const player = () => document.getElementById('movie_player');
  const playing = () => { const v = player()?.querySelector('video'); return !!v && (v.currentTime > 1 || v.readyState > 2); };

  // Ask again for the video that is waiting.
  const retry = refused => {
    const p = player();
    if (busy || location.pathname !== '/watch' || !p?.loadVideoById || playing() && !refused || premium()) return;
    const about = p.getPlayerResponse?.(), id = about?.videoDetails?.videoId ?? p.getVideoData?.()?.video_id;
    if (!id || about?.videoDetails?.isLive) return;
    const n = again.get(id) ?? 0;
    if (n >= WAYS.length) return;
    if (refused) {
      if (way < 0) return;
      way = -1;
    } else if (asked.has(id)) { // our way did not help
      if (way < 0 || way + 1 >= WAYS.length) return;
      way++;
    } // Otherwise it came with the page itself, so it was never asked for by us.
    again.set(id, n + 1);
    busy = true;
    setTimeout(() => { busy = false; }, 1500);
    p.loadVideoById(id, about?.playerConfig?.playbackStartConfig?.startSeconds || parseInt(new URLSearchParams(location.search).get('t'), 10) || 0);
  };

  // The wait in an answer of the video server, in ms. An answer is a row of parts: kind, size, data.
  const wait = bytes => {
    let at = 0, ms = 0;
    const num = () => {
      const a = bytes[at], n = a < 128 ? 1 : a < 192 ? 2 : a < 224 ? 3 : a < 240 ? 4 : 5;
      let v = n === 5 ? 0 : a & (0xff >> n), by = n === 5 ? 1 : 1 << (8 - n);
      for (let i = 1; i < n; i++, by *= 256) v += bytes[at + i] * by;
      at += n;
      return v;
    };
    const varint = end => {
      let v = 0, by = 1;
      while (at < end) { const b = bytes[at++]; v += (b & 127) * by; by *= 128; if (b < 128) break; }
      return v;
    };
    while (at < bytes.length) {
      const kind = num(), size = num(), end = at + size;
      if (!(end <= bytes.length)) return 0; // not such an answer
      if (kind === 21) return 0; // video data: nothing to wait for
      if (kind === 35) while (at < end) {
        const tag = varint(end), type = tag & 7;
        if (type === 0) { const v = varint(end); if (tag >> 3 === 4) ms = v; }
        else if (type === 2) { const l = varint(end); at += l; }
        else if (type === 5) at += 4;
        else if (type === 1) at += 8;
        else break;
      }
      at = end;
    }
    return ms;
  };
  const look = bytes => { if (bytes.length < SMALL && wait(bytes) >= 700 && !playing()) setTimeout(retry, 0); };

  const isVideo = u => /^https:\/\/[^/]+\.(googlevideo|youtube)\.com\/videoplayback/.test(u);
  const read = async r => {
    const from = r.clone().body.getReader(), parts = [];
    let size = 0;
    for (;;) {
      const { done, value } = await from.read();
      if (done) break;
      parts.push(value);
      size += value.length;
      if (size >= SMALL) { from.cancel().catch(() => {}); return; }
    }
    const all = new Uint8Array(size);
    let at = 0;
    for (const p of parts) { all.set(p, at); at += p.length; }
    look(all);
  };
  window.fetch = new Proxy(window.fetch, {
    apply(f, self, args) {
      const answer = Reflect.apply(f, self, args);
      let url = '';
      try { url = String(args[0]?.url ?? args[0]); } catch {}
      if (isVideo(url)) answer.then(r => { if (r.ok && r.body && !playing()) read(r).catch(() => {}); }, () => {});
      return answer;
    },
  });
  XMLHttpRequest.prototype.open = new Proxy(XMLHttpRequest.prototype.open, {
    apply(f, self, args) {
      if (isVideo(String(args[1]))) self.addEventListener('load', () => {
        try { if (self.response instanceof ArrayBuffer) look(new Uint8Array(self.response)); } catch {}
      }, { once: true });
      return Reflect.apply(f, self, args);
    },
  });

  // Now and then: has YouTube refused a changed request?
  setInterval(() => {
    if (document.hidden || !asked.size || way < 0) return;
    const s = player()?.getPlayerResponse?.()?.playabilityStatus;
    if (s && s.status !== 'OK' && JSON.stringify(s).includes(REFUSED)) retry(true);
  }, 700);
})();
