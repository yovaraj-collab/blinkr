// For pages in the window of an installed site.
(() => {
  // They are told that they run as an app, so that they do not ask to be installed.
  const ask = window.matchMedia;
  window.matchMedia = function matchMedia(q) {
    return ask.call(window, String(q).replace(/\(\s*display-mode\s*:\s*([a-z-]+)\s*\)/gi, (_, mode) => /^standalone$/i.test(mode) ? '(min-width: 0px)' : '(max-width: 0px)'));
  };
  if (window !== top || !window.blinkrPort) return;
  const port = blinkrPort;

  // Pulling down reloads the page when nothing under the finger can still be scrolled up. The app draws it; the page only says whether it may.
  const atTop = el => {
    for (let n = el; n; n = n.parentElement || (n.getRootNode() instanceof ShadowRoot ? n.getRootNode().host : null)) {
      const s = getComputedStyle(n), whole = n === document.documentElement || n === document.body;
      if (!/auto|manipulation|pan-y|pan-up|pan-down/.test(s.touchAction)) return false;
      if (n.scrollTop > 0) return false;
      if ((whole || n.scrollHeight > n.clientHeight && /auto|scroll/.test(s.overflowY)) && /none|contain/.test(s.overscrollBehaviorY)) return false;
    }
    return scrollY <= 0;
  };
  let may = false;
  const say = yes => { if (yes || may) port.postMessage(yes ? 'pull\nyes' : 'pull\nno'); may = yes; };
  addEventListener('touchstart', e => say(e.touches.length === 1 && !e.defaultPrevented && e.target instanceof Element && !e.target.closest('input[type=range],canvas') && atTop(e.target)), { passive: true });
  addEventListener('touchmove', e => { if (may && (e.defaultPrevented || e.touches.length > 1 || scrollY > 0)) say(false); }, { passive: true });
})();
