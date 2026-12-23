// Hide what the filter rules name. ads.rs puts this into the page script, next to scriptlets.js.
function hide(list, acts, generic) {
  const sheet = new CSSStyleSheet();
  const add = (what, how) => { try { sheet.insertRule(`${what} { ${how} }`, sheet.cssRules.length); } catch {} };
  list.forEach(s => add(s, 'display: none !important'));
  const put = () => { if (!document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet]; };
  put();
  document.addEventListener('DOMContentLoaded', put);
  window.addEventListener('load', put);

  const later = [];
  for (const { selector, action } of acts) {
    if (selector.length !== 1 || selector[0].type !== 'css-selector') continue;
    const css = selector[0].arg;
    if (!action) add(css, 'display: none !important');
    else if (action.type === 'style') add(css, action.arg);
    else {
      const f = { remove: e => e.remove(), 'remove-attr': e => e.removeAttribute(action.arg), 'remove-class': e => e.classList.remove(action.arg) }[action.type];
      if (f) later.push(() => document.querySelectorAll(css).forEach(f));
    }
  }
  const sweep = () => later.forEach(f => { try { f(); } catch {} });

  // Rules for every site are too many to put in each page. Tell the browser which names this page uses instead.
  const browser = generic && window === top ? window.chrome?.webview : null;
  const seen = new Set();
  let fresh = [], due = 0;
  const note = e => {
    if (e.id && !seen.has('#' + e.id)) { seen.add('#' + e.id); fresh.push('#' + e.id); }
    for (const c of e.classList ?? []) if (!seen.has('.' + c)) { seen.add('.' + c); fresh.push('.' + c); }
  };
  const send = () => {
    due = 0;
    sweep();
    if (browser && fresh.length) browser.postMessage('names\n' + fresh.splice(0, 2000).join('\n'));
    if (fresh.length) soon();
  };
  const soon = () => { due ||= setTimeout(send, 100); };
  if (!browser && !later.length) return;
  browser?.addEventListener('message', e => {
    if (typeof e.data === 'string' && e.data.startsWith('hide\n')) e.data.split('\n').slice(1).forEach(s => add(s, 'display: none !important'));
  });
  const start = () => {
    if (browser) document.querySelectorAll('[id], [class]').forEach(note);
    send();
    new MutationObserver(list => {
      for (const m of list) {
        if (browser && m.type === 'attributes') note(m.target);
        else if (browser) for (const n of m.addedNodes) if (n.nodeType === 1) { note(n); n.querySelectorAll('[id], [class]').forEach(note); }
      }
      if (fresh.length || later.length) soon();
    }).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['id', 'class'] });
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true }); else start();
}
