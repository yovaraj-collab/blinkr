// Runs in every page before the page's own scripts, and does nothing outside YouTube.
// First it takes the ads out of the data the player gets. An ad that still starts is muted and skipped.
(() => {
  if (!/(^|\.)youtube(-nocookie)?\.com$/.test(location.hostname)) return;
  let length = 0; // seconds, of the video itself

  const clean = o => {
    if (!o || typeof o !== 'object') return o;
    if (Array.isArray(o)) {
      o.forEach(clean);
      return o;
    }
    for (const k of ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams']) delete o[k];
    if (o.videoDetails) length = Number(o.videoDetails.lengthSeconds) || 0;
    if (Array.isArray(o.entries)) o.entries = o.entries.filter(e => !e?.command?.reelWatchEndpoint?.adClientParams?.isAd); // Shorts
    clean(o.playerResponse);
    clean(o.reelWatchSequenceResponse);
    return o;
  };

  // A proxy still looks like the original function to the page.
  const wrap = (on, name, after) => {
    on[name] = new Proxy(on[name], { apply: (f, self, args) => after(Reflect.apply(f, self, args), args) });
  };
  const safe = o => {
    try { return clean(o); } catch { return o; }
  };
  const about = t => typeof t === 'string' && /"(adPlacements|adSlots|playerAds|adClientParams|videoDetails)"/.test(t);
  wrap(JSON, 'parse', (o, args) => about(args[0]) ? safe(o) : o);
  wrap(Response.prototype, 'json', p => p.then(safe));
  let first;
  Object.defineProperty(window, 'ytInitialPlayerResponse', { configurable: true, get: () => first, set: v => { first = safe(v); } });

  const css = new CSSStyleSheet();
  css.insertRule('ytd-ad-slot-renderer, ytd-in-feed-ad-layout-renderer, ytd-companion-slot-renderer, #masthead-ad, #player-ads, .ytp-ad-overlay-container { display: none !important }');
  css.insertRule('ytd-rich-item-renderer:has(ytd-ad-slot-renderer) { display: none !important }');
  document.addEventListener('DOMContentLoaded', () => { document.adoptedStyleSheets = [...document.adoptedStyleSheets, css]; });

  let held = null; // the video an ad is playing in, and whether it was muted before
  setInterval(() => {
    const player = document.querySelector('.html5-video-player.ad-showing');
    const v = player?.querySelector('video');
    if (!v) {
      if (held) held.v.muted = held.muted;
      held = null;
      return;
    }
    held ??= { v, muted: v.muted };
    v.muted = true;
    // Never jump to the end of the video itself, in case the ad is part of the same stream.
    const own = length > 0 && Math.abs(v.duration - length) < 2;
    if (!own && isFinite(v.duration) && v.currentTime < v.duration - 0.2) v.currentTime = v.duration - 0.1;
    player.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button')?.click();
  }, 250);
})();
