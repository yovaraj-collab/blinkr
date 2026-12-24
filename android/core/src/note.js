// YouTube answers a blocked ad with a note at the bottom left: "Experiencing interruptions?". This hides that note and
// leaves the others, such as "Saved to Watch later". The boxes are used again for other notes, so each change is checked.
(() => {
  if (window !== top || !/(^|\.)youtube\.com$/.test(location.hostname)) return;
  const HELP = '/youtube/answer/3037019'; // where its "Find out why" button leads
  const BOXES = 'snackbar-view-model, .ytSnackbarContainerSnackbarContainer, tp-yt-paper-toast, notification-action-renderer';
  const ours = box => {
    if (/experiencing\s+interruption/i.test(box.textContent)) return true;
    return !!box.querySelector(`a[href*="${HELP}"]`);
  };
  // Not `display: none`: YouTube waits for the box to finish sliding out before it shows the next one.
  const look = { visibility: 'hidden', 'pointer-events': 'none' };
  const check = root => root.querySelectorAll(BOXES).forEach(box => {
    const hide = ours(box);
    if (hide === box.hasAttribute('data-quiet')) return;
    box.toggleAttribute('data-quiet', hide);
    for (const k in look) hide ? box.style.setProperty(k, look[k], 'important') : box.style.removeProperty(k);
  });
  // Notes live in a few holders. Only those are watched closely, because the rest of the page changes all the time.
  const known = new WeakSet();
  const holders = ['snackbar-container', 'ytd-popup-container', 'notification-action-renderer'].map(n => document.getElementsByTagName(n));
  const find = () => {
    for (const list of holders) for (const h of list) {
      if (known.has(h)) continue;
      known.add(h);
      // Runs before the change is drawn, so the note does not flash.
      new MutationObserver(() => check(h)).observe(h, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ['href', 'class', 'style'] });
      check(h);
    }
  };
  new MutationObserver(find).observe(document, { childList: true, subtree: true });
  find();
})();
