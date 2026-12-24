(() => {
  const ID = 'blinkr-reader', old = document.getElementById(ID);
  if (old) { old.remove(); document.documentElement.style.overflow = ''; return 'off'; }
  // The part of the page with the most text in paragraphs.
  const score = new Map();
  for (const p of document.querySelectorAll('p')) {
    const n = p.innerText.trim().length;
    if (n < 40) continue;
    let e = p.parentElement, share = 1;
    for (let i = 0; e && e !== document.documentElement && i < 3; i++, e = e.parentElement, share /= 2)
      score.set(e, (score.get(e) || 0) + n * share);
  }
  const best = [...score].sort((a, b) => b[1] - a[1])[0];
  const root = document.querySelector('article') && !(best && best[1] > 2 * document.querySelector('article').innerText.length)
    ? document.querySelector('article') : best && best[0];
  const host = document.createElement('div');
  host.id = ID;
  const box = host.attachShadow({ mode: 'open' });
  // A constructed sheet works on sites whose rules forbid inline styles.
  const css = new CSSStyleSheet();
  css.replaceSync(`:host{all:initial;position:fixed;top:0;left:0;right:0;bottom:0;z-index:2147483647;overflow:auto;background:${DARK ? '#151f24' : '#f8f6f0'};color:${DARK ? '#dfe7e9' : '#22282a'}}
    main{max-width:42rem;margin:0 auto;padding:3.5rem 1.5rem 6rem;font:400 1.15rem/1.75 Georgia,'Times New Roman',serif}
    h1,h2,h3,h4{font-family:system-ui,sans-serif;line-height:1.3;margin:2em 0 .6em} h1{font-size:2rem;margin-top:0}
    a{color:${DARK ? '#7fd0c2' : '#0f6f63'}} img{max-width:100%;height:auto;border-radius:6px} pre{overflow:auto;font:.9rem/1.5 Consolas,monospace}
    blockquote{margin:1.2em 0;padding-left:1em;border-left:3px solid currentColor;opacity:.85} small{opacity:.65;font-family:system-ui,sans-serif}`);
  box.adoptedStyleSheets = [css];
  const main = document.createElement('main');
  const put = (tag, text) => { const e = document.createElement(tag); e.textContent = text; main.append(e); return e; };
  put('small', location.hostname);
  const KEEP = new Set(['P', 'H2', 'H3', 'H4', 'UL', 'OL', 'LI', 'BLOCKQUOTE', 'PRE', 'CODE', 'A', 'B', 'STRONG', 'I', 'EM', 'BR', 'IMG', 'FIGURE', 'FIGCAPTION', 'SUB', 'SUP']);
  const DROP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'NAV', 'ASIDE', 'FOOTER', 'FORM', 'BUTTON', 'IFRAME', 'SVG', 'svg', 'INPUT', 'SELECT', 'TEXTAREA', 'VIDEO', 'AUDIO', 'H1', 'TEMPLATE']);
  // Copy text and a few harmless tags only. No scripts or handlers come along.
  const copy = (from, to) => {
    for (const n of from.childNodes) {
      if (n.nodeType === 3) { to.append(n.data); continue; }
      if (n.nodeType !== 1 || DROP.has(n.tagName) || n.getAttribute('aria-hidden') === 'true') continue;
      if (!n.getClientRects().length && n.tagName !== 'BR') continue;
      if (!KEEP.has(n.tagName)) { copy(n, to); continue; }
      const e = document.createElement(n.tagName);
      if (n.tagName === 'A' && /^https?:/.test(n.href)) e.href = n.href;
      if (n.tagName === 'IMG') { if (n.width < 120) continue; e.src = n.currentSrc || n.src; e.alt = n.alt; }
      copy(n, e);
      to.append(e);
    }
  };
  const h1 = document.querySelector('h1');
  put('h1', (h1 && h1.innerText.trim()) || document.title);
  if (root && root.innerText.trim().length > 200) copy(root, main);
  else put('p', 'There is no longer text on this page for reader mode to show. Choose Page in the menu to go back.');
  box.append(main);
  document.documentElement.append(host);
  document.documentElement.style.overflow = 'hidden';
  return 'on';
})()
