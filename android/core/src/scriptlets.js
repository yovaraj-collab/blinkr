// Small page scripts that filter rules can ask for by name, such as example.com##+js(set, ads, false).
// Written for Blinkr from the documented behaviour of each name. ads.rs cuts this file at the "///" lines:
//   /// name other-names    Everyone may use it. "trusted" means only lists marked as trusted in ads.rs.
// "kit" holds what the others share. All of it runs inside one function, so pages do not see these names.

/// kit
function kit() {}
const NONE = Symbol();
const self_ = window;
const nativeParse = JSON.parse.bind(JSON), nativeStringify = JSON.stringify.bind(JSON);
const later = window.setTimeout.bind(window);

// "" matches everything, "/x/i" is a pattern, "!x" means not x, anything else is plain text to look for.
function test(want, neg = true) {
  want = want ?? '';
  if (want === '' || want === '*') return () => true;
  if (neg && want[0] === '!') { const f = test(want.slice(1), false); return s => !f(s); }
  const m = /^\/(.+)\/([a-z]*)$/s.exec(want);
  if (!m) return s => String(s).includes(want);
  const re = new RegExp(m[1], m[2].replace('g', ''));
  return s => re.test(String(s));
}
const pattern = want => {
  const m = /^\/(.+)\/([a-z]*)$/s.exec(want);
  if (m) return new RegExp(m[1], m[2]);
  return want === '*' ? /^.*$/s : new RegExp(want.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
};
// A replaced function still looks like the original to the page.
function wrap(path, make) {
  const keys = path.split('.'), name = keys.pop();
  const on = keys.reduce((o, k) => o?.[k], self_);
  if (typeof on?.[name] !== 'function') return;
  on[name] = new Proxy(on[name], make);
}
// "key, value, key, value" after the fixed parts of a rule.
function extras(list) {
  const o = {};
  for (let i = 0; i + 1 < list.length; i += 2) o[list[i]] = list[i + 1];
  return o;
}
// "text", or "url:text method:POST".
function requestTest(want) {
  const parts = (want || '').split(/\s+(?=[a-z]+:)/).filter(Boolean).map(p => {
    const m = /^([a-z]+):(?!\/\/)(.*)$/s.exec(p);
    return m ? [m[1], test(m[2])] : ['url', test(p)];
  });
  return r => parts.every(([k, f]) => f(r[k] ?? ''));
}
function fetchInfo([a, b]) {
  const o = a instanceof Request ? { url: a.url, method: a.method, mode: a.mode, credentials: a.credentials } : { url: String(a), method: 'GET' };
  for (const k of ['method', 'mode', 'credentials']) if (b?.[k]) o[k] = String(b[k]);
  if (typeof b?.body === 'string') o.body = b.body;
  return o;
}
const stackTest = want => { const f = test(want); return () => !want || f(new Error().stack); };
// Change the text of matching fetch answers. `edit` gives back nothing when there is nothing to change.
function editFetch(match, edit) {
  wrap('fetch', {
    apply(f, me, args) {
      const p = Reflect.apply(f, me, args);
      let hit = false;
      try { hit = match(fetchInfo(args)); } catch {}
      return !hit ? p : p.then(r => r.clone().text().then(t => {
        const now = edit(t);
        if (typeof now !== 'string' || now === t) return r;
        const n = new Response(now, { status: r.status, statusText: r.statusText, headers: r.headers });
        for (const k of ['url', 'type', 'redirected', 'ok']) Object.defineProperty(n, k, { value: r[k] });
        return n;
      }).catch(() => r));
    },
  });
}
const asked = new WeakMap();
function watchXhr() {
  if (watchXhr.on) return;
  watchXhr.on = true;
  wrap('XMLHttpRequest.prototype.open', {
    apply(f, me, args) {
      asked.set(me, { method: String(args[0]), url: String(args[1]) });
      return Reflect.apply(f, me, args);
    },
  });
}
function editXhr(match, edit) {
  watchXhr();
  const done = new WeakMap(), proto = XMLHttpRequest.prototype;
  for (const name of ['responseText', 'response']) {
    const d = Object.getOwnPropertyDescriptor(proto, name);
    Object.defineProperty(proto, name, {
      ...d,
      get() {
        const v = d.get.call(this), about = asked.get(this);
        if (this.readyState !== 4 || !v || !about || !match(about)) return v;
        const old = done.get(this) ?? {};
        if (old[name]?.from === v) return old[name].to;
        let to = v;
        try {
          if (typeof v === 'string') to = edit(v) ?? v;
          else if (this.responseType === 'json') { const t = edit(nativeStringify(v)); if (t) to = nativeParse(t); }
        } catch {}
        old[name] = { from: v, to };
        done.set(this, old);
        return to;
      },
    });
  }
}
// "a.b.[].c": [] is every item, * every key, [-] drops the items in which the rest is found.
function walk(o, keys, found) {
  if (o === null || typeof o !== 'object') return false;
  const [k, ...rest] = keys;
  if (k === '[-]') {
    if (!Array.isArray(o)) return false;
    let any = false;
    for (let i = o.length - 1; i >= 0; i--) if (walk(o[i], rest, () => {})) { found(o, i); any = true; }
    return any;
  }
  const names = k === '[]' ? (Array.isArray(o) ? Object.keys(o) : []) : k === '*' || k === '{}' ? Object.keys(o) : k in o ? [k] : [];
  let any = false;
  for (const n of names) {
    if (!rest.length) { found(o, n); any = true; } else if (walk(o[n], rest, found)) any = true;
  }
  return any;
}
const paths = s => (s || '').split(/\s+/).filter(Boolean).map(p => p.split('.'));
function pruner(cut, need) {
  const all = paths(cut), must = paths(need);
  return o => {
    if (o === null || typeof o !== 'object' || !must.every(p => walk(o, p, () => {}))) return false;
    let any = false;
    for (const p of all) if (walk(o, p, (on, k) => { if (Array.isArray(on)) on.splice(k, 1); else delete on[k]; })) any = true;
    return any;
  };
}
const textEdit = change => t => { const o = nativeParse(t); return change(o) ? nativeStringify(o) : undefined; };

// A small JSONPath: .a ..a .* [0] [?.a.b=="x"], then nothing (remove), =value, +={...} or =repl({...}).
function jsonEdit(text) {
  let i = 0;
  const word = () => { const m = /^(?:\*|[\w$-]+)/.exec(text.slice(i)); if (m) i += m[0].length; return m?.[0]; };
  function value(ends) {
    if (text[i] === '"' || text[i] === "'") {
      const q = text[i]; let s = '';
      for (i++; i < text.length && text[i] !== q; i++) { if (text[i] === '\\') i++; s += text[i]; }
      i++;
      return s;
    }
    if (text[i] === '/') {
      const m = /^\/((?:\\.|\[(?:\\.|[^\]])*\]|[^/\\])+)\/([a-z]*)/.exec(text.slice(i));
      i += m[0].length;
      return new RegExp(m[1], m[2]);
    }
    const from = i;
    while (i < text.length && !ends.includes(text[i])) i++;
    return nativeParse(text.slice(from, i));
  }
  function path() {
    const steps = [];
    if (text[i] === '$') i++;
    for (;;) {
      if (text.startsWith('..', i)) { i += 2; steps.push({ deep: true }); if (text[i] !== '[') steps.push({ key: word() }); }
      else if (text[i] === '.') { i++; steps.push({ key: word() }); }
      else if (text.startsWith('[?', i)) {
        i += 2;
        const c = { not: text[i] === '!' && !!++i };
        c.path = path();
        const op = /^(?:==|!=|\^=|\$=|\*=|<=|>=|<|>|=)/.exec(text.slice(i))?.[0];
        if (op) { i += op.length; c.op = op; c.value = value(']'); }
        i++;
        steps.push(c);
      } else if (text[i] === '[') {
        i++;
        const k = text[i] === '*' ? (i++, '*') : value(']');
        i++;
        steps.push({ key: String(k) });
      } else return steps;
    }
  }
  const holds = (c, v) => {
    const { op, value: w } = c;
    if (w instanceof RegExp) return w.test(String(v)) === (op !== '!=');
    switch (op) {
      case '=': case '==': return v === w;
      case '!=': return v !== w;
      case '^=': return String(v).startsWith(w);
      case '$=': return String(v).endsWith(w);
      case '*=': return String(v).includes(w);
      case '<': return v < w;
      case '>': return v > w;
      case '<=': return v <= w;
      case '>=': return v >= w;
      default: return true;
    }
  };
  // A place is [the object, its key], so that the thing there can be removed or replaced.
  function find(steps, places) {
    for (const s of steps) {
      const next = [];
      for (const [on, k] of places) {
        const v = on[k];
        if (s.path) {
          const hit = find(s.path, [[{ v }, 'v']]).some(([o, n]) => o[n] !== undefined && holds(s, o[n]));
          if (hit !== s.not) next.push([on, k]);
        } else if (s.deep) {
          const all = (o, n) => { next.push([o, n]); if (o[n] && typeof o[n] === 'object') for (const x of Object.keys(o[n])) all(o[n], x); };
          all(on, k);
        } else if (v !== null && typeof v === 'object') {
          if (s.key === '*') for (const x of Object.keys(v)) next.push([v, x]);
          else if (s.key in v) next.push([v, s.key]);
        }
      }
      places = next;
    }
    return places;
  }
  const steps = path();
  let act = 'cut', what;
  const rest = text.slice(i);
  if (rest.startsWith('+=')) { act = 'merge'; what = nativeParse(rest.slice(2)); }
  else if (rest.startsWith('=repl(')) { act = 'repl'; what = nativeParse(rest.slice(6, -1)); }
  else if (rest.startsWith('=')) { act = 'set'; what = nativeParse(rest.slice(1)); }
  else if (rest) throw new Error('rule');
  // The changed object, or nothing when the rule does not fit.
  return root => {
    if (root === null || typeof root !== 'object') return;
    const top = { root }, places = find(steps, [[top, 'root']]);
    if (!places.length) return;
    let any = false;
    for (const [on, k] of places.reverse()) {
      const v = on[k];
      if (act === 'cut') { if (Array.isArray(on)) on.splice(k, 1); else delete on[k]; }
      else if (act === 'set') on[k] = what;
      else if (act === 'merge') { if (v === null || typeof v !== 'object') continue; Object.assign(v, what); }
      else {
        const m = pattern(what.regex[0] === '/' ? what.regex : `/${what.regex}/`), now = String(v).replace(m, what.replacement);
        if (typeof v !== 'string' || now === v) continue;
        on[k] = now;
      }
      any = true;
    }
    return any ? top.root : undefined;
  };
}
const fitEdit = edit => t => { const o = edit(nativeParse(t)); return o === undefined ? undefined : nativeStringify(o); };

// Watch window.a.b.c even while a or b do not exist yet.
function trap(chain, handler, on = self_) {
  const dot = chain.indexOf('.');
  if (dot < 0) {
    const d = Object.getOwnPropertyDescriptor(on, chain);
    if (d && !d.configurable) return;
    let v = on[chain];
    Object.defineProperty(on, chain, { configurable: true, enumerable: true, get: () => handler.get(v), set: x => { v = handler.set ? handler.set(x) : x; } });
    return;
  }
  const name = chain.slice(0, dot), rest = chain.slice(dot + 1), deeper = o => {
    if (o !== null && (typeof o === 'object' || typeof o === 'function')) try { trap(rest, handler, o); } catch {}
  };
  if (on[name] !== undefined && on[name] !== null) return deeper(on[name]);
  const d = Object.getOwnPropertyDescriptor(on, name);
  if (d?.set && d.configurable) { // another rule is already waiting here
    Object.defineProperty(on, name, { ...d, set(x) { d.set.call(this, x); deeper(x); } });
    return;
  }
  if (d && !d.configurable) return;
  let v = on[name];
  Object.defineProperty(on, name, { configurable: true, enumerable: true, get: () => v, set: x => { v = x; deeper(x); } });
}
function constant(s) {
  const plain = { undefined: undefined, false: false, true: true, null: null, "''": '', '': '', yes: 'yes', no: 'no', on: 'on', off: 'off', '[]': [], emptyArr: [], '{}': {}, emptyObj: {} };
  if (s in plain) return plain[s];
  const fn = { noopFunc: () => {}, trueFunc: () => true, falseFunc: () => false, throwFunc: () => { throw ''; }, noopPromiseResolve: () => Promise.resolve(new Response()), noopPromiseReject: () => Promise.reject() };
  if (s in fn) return fn[s];
  return /^-?\d+(\.\d+)?$/.test(s) && Math.abs(+s) <= 32767 ? +s : NONE;
}
function stop() {
  const e = new ReferenceError(Math.random().toString(36).slice(2));
  const old = self_.onerror;
  self_.onerror = function (m, ...a) { return String(m).includes(e.message) || old?.call(this, m, ...a); };
  throw e;
}
function settled(f, stay) {
  const go = () => { try { f(); } catch {} };
  const start = () => { go(); if (stay) new MutationObserver(go).observe(document.documentElement, { childList: true, subtree: true, attributes: true }); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true }); else start();
}
function nodeText(name, change) {
  const want = name.toLowerCase();
  let policy;
  const put = (n, t) => {
    if (n.nodeName === 'SCRIPT' && self_.trustedTypes) {
      try { policy ??= trustedTypes.createPolicy('goog#html', { createScript: s => s }); } catch { try { policy ??= trustedTypes.createPolicy('default', { createScript: s => s }); } catch {} }
      if (policy) t = policy.createScript(t);
    }
    n.textContent = t;
  };
  const look = n => {
    if (n.nodeName.toLowerCase() !== want || n === document.currentScript) return;
    const t = n.textContent, now = t && change(t);
    if (typeof now === 'string' && now !== t) put(n, now);
  };
  const seen = new MutationObserver(list => list.forEach(m => m.addedNodes.forEach(n => {
    look(n);
    if (n.firstElementChild) n.querySelectorAll(want === '#text' ? '*' : want).forEach(look);
  })));
  seen.observe(document, { childList: true, subtree: true });
  document.querySelectorAll?.(want[0] === '#' ? '*' : want).forEach(look);
}
function timerFilter(name, needle, delay) {
  const text = test(needle), not = delay?.[0] === '!', want = delay ? parseInt(not ? delay.slice(1) : delay, 10) : NaN;
  wrap(name, {
    apply(f, me, args) {
      const same = isNaN(want) || (Number(args[1]) === want) !== not;
      if ((needle || delay) && same && text(String(args[0]))) args[0] = () => {};
      return Reflect.apply(f, me, args);
    },
  });
}
function timerSpeed(name, needle, delay, boost) {
  const text = test(needle), want = delay === '*' ? NaN : parseInt(delay, 10) || 1000;
  const by = Math.min(Math.max(parseFloat(boost) || 0.05, 0.001), 50);
  wrap(name, {
    apply(f, me, args) {
      if ((isNaN(want) || Number(args[1]) === want) && text(String(args[0]))) args[1] = Number(args[1]) * by;
      return Reflect.apply(f, me, args);
    },
  });
}
function storageItem(where, key, raw) {
  if (raw === '$remove$') { const hit = test(key); return Object.keys(self_[where]).filter(k => hit(k)).forEach(k => self_[where].removeItem(k)); }
  const v = constant(raw);
  if (v !== NONE && typeof v !== 'function') self_[where].setItem(key, typeof v === 'object' && v ? nativeStringify(v) : `${v}`);
}

/// set-constant set
function setConstant(chain, raw) {
  const v = constant(raw);
  if (v === NONE) return;
  trap(chain, { get: () => v, set: () => v });
}
/// trusted-set-constant trusted-set trusted
function trustedSet(chain, raw) {
  let v = constant(raw);
  if (v === NONE) try { const o = nativeParse(raw); v = o !== null && typeof o === 'object' && 'value' in o ? o.value : o; } catch { v = raw; }
  trap(chain, { get: () => v, set: () => v });
}
/// abort-on-property-read aopr
function abortOnRead(chain) {
  trap(chain, { get: () => stop() });
}
/// abort-on-property-write aopw
function abortOnWrite(chain) {
  trap(chain, { get: v => v, set: () => stop() });
}
/// abort-current-script acs acis abort-current-inline-script
function abortCurrent(chain, needle, context) {
  const text = test(needle), src = test(context), me = document.currentScript;
  const check = () => {
    const s = document.currentScript;
    if (s && s !== me && (context ? src(s.src) : true) && text(s.textContent)) stop();
  };
  trap(chain, { get: v => { check(); return v; }, set: v => { check(); return v; } });
}
/// abort-on-stack-trace aost
function abortOnStack(chain, needle) {
  const hit = stackTest(needle);
  trap(chain, { get: v => { if (hit()) stop(); return v; }, set: v => { if (hit()) stop(); return v; } });
}
/// no-setTimeout-if nostif prevent-setTimeout setTimeout-defuser
function noTimeout(needle, delay) {
  timerFilter('setTimeout', needle, delay);
}
/// no-setInterval-if nosiif prevent-setInterval setInterval-defuser
function noInterval(needle, delay) {
  timerFilter('setInterval', needle, delay);
}
/// adjust-setTimeout nano-stb nano-setTimeout-booster
function fasterTimeout(needle, delay, boost) {
  timerSpeed('setTimeout', needle, delay, boost);
}
/// adjust-setInterval nano-sib nano-setInterval-booster
function fasterInterval(needle, delay, boost) {
  timerSpeed('setInterval', needle, delay, boost);
}
/// addEventListener-defuser aeld prevent-addEventListener
function noListener(type, needle) {
  const t = test(type), text = test(needle);
  wrap('EventTarget.prototype.addEventListener', {
    apply(f, me, args) {
      const cb = args[1], src = typeof cb === 'function' ? String(cb) : String(cb?.handleEvent ?? cb);
      if ((type || needle) && t(args[0]) && text(src)) return;
      return Reflect.apply(f, me, args);
    },
  });
}
/// no-window-open-if nowoif window.open-defuser prevent-window-open
function noOpen(want) {
  const old = want === '1' || want === '0', hit = test(old ? '' : want);
  wrap('open', { apply: (f, me, args) => hit(args.join(' ')) ? null : Reflect.apply(f, me, args) });
}
/// no-fetch-if prevent-fetch
function noFetch(want, body, type) {
  const hit = requestTest(want), text = { emptyObj: '{}', emptyArr: '[]', emptyStr: '' }[body] ?? '';
  wrap('fetch', {
    apply(f, me, args) {
      let info;
      try { info = fetchInfo(args); } catch {}
      if (!want || !info || !hit(info)) return Reflect.apply(f, me, args);
      const r = new Response(text, { status: 200, statusText: 'OK' });
      Object.defineProperty(r, 'url', { value: info.url });
      if (type) Object.defineProperty(r, 'type', { value: type });
      return Promise.resolve(r);
    },
  });
}
/// no-xhr-if prevent-xhr
function noXhr(want) {
  watchXhr();
  const hit = requestTest(want);
  wrap('XMLHttpRequest.prototype.send', {
    apply(f, me, args) {
      const about = asked.get(me);
      if (!want || !about || !hit(about)) return Reflect.apply(f, me, args);
      const empty = me.responseType === 'json' ? {} : me.responseType === 'arraybuffer' ? new ArrayBuffer(0) : me.responseType === 'blob' ? new Blob() : '';
      const is = { readyState: 4, status: 200, statusText: 'OK', responseURL: about.url, response: empty, ...(typeof empty === 'string' && { responseText: '' }) };
      for (const k in is) Object.defineProperty(me, k, { configurable: true, value: is[k] });
      later(() => ['readystatechange', 'load', 'loadend'].forEach(n => me.dispatchEvent(new (n[0] === 'l' ? ProgressEvent : Event)(n))), 1);
    },
  });
}
/// noeval-if prevent-eval-if
function noEvalIf(needle) {
  const hit = test(needle), old = self_.eval;
  self_.eval = new Proxy(old, { apply: (f, me, args) => hit(args[0]) ? undefined : Reflect.apply(f, me, args) });
}
/// noeval silent-noeval
function noEval() {
  self_.eval = new Proxy(self_.eval, { apply: () => undefined });
}
/// nowebrtc
function noRtc() {
  for (const n of ['RTCPeerConnection', 'webkitRTCPeerConnection']) {
    if (self_[n]) self_[n] = new Proxy(self_[n], { construct: () => ({ close() {}, createDataChannel() {}, createOffer: () => Promise.reject(), setRemoteDescription() {}, addEventListener() {} }) });
  }
}
/// remove-attr ra
function removeAttr(names, selector, how) {
  const list = names.split(/\s*\|\s*/), css = selector || list.map(n => `[${n}]`).join();
  settled(() => document.querySelectorAll(css).forEach(e => list.forEach(n => { if (e.hasAttribute(n)) e.removeAttribute(n); })), /stay/.test(how));
}
/// remove-class rc
function removeClass(names, selector, how) {
  const list = names.split(/\s*\|\s*/), css = selector || list.map(n => `.${CSS.escape(n)}`).join();
  settled(() => document.querySelectorAll(css).forEach(e => { if (list.some(n => e.classList.contains(n))) e.classList.remove(...list); }), /stay/.test(how));
}
/// remove-cookie cookie-remover
function removeCookie(needle) {
  const hit = test(needle), go = () => document.cookie.split(';').forEach(c => {
    const name = c.split('=')[0].trim();
    if (!hit(name)) return;
    const end = '=; expires=Thu, 01 Jan 1970 00:00:00 GMT', host = location.hostname;
    for (const d of ['', `; domain=${host}`, `; domain=.${host}`, `; domain=.${host.split('.').slice(-2).join('.')}`]) for (const p of ['', '; path=/']) document.cookie = name + end + d + p;
  });
  go();
  addEventListener('beforeunload', go);
}
/// set-local-storage-item
function setLocal(key, raw) {
  storageItem('localStorage', key, raw);
}
/// set-session-storage-item
function setSession(key, raw) {
  storageItem('sessionStorage', key, raw);
}
/// json-prune
function jsonPrune(cut, need, stack) {
  const prune = pruner(cut, need), hit = stackTest(stack), go = o => { try { if (hit()) prune(o); } catch {} return o; };
  wrap('JSON.parse', { apply: (f, me, args) => go(Reflect.apply(f, me, args)) });
  wrap('Response.prototype.json', { apply: (f, me, args) => Reflect.apply(f, me, args).then(go) });
}
/// json-prune-fetch-response
function jsonPruneFetch(cut, need, ...more) {
  editFetch(requestTest(extras(more).propsToMatch), textEdit(pruner(cut, need)));
}
/// json-prune-xhr-response
function jsonPruneXhr(cut, need, ...more) {
  editXhr(requestTest(extras(more).propsToMatch), textEdit(pruner(cut, need)));
}
/// json-edit trusted-json-edit
function jsonEditAll(rule) {
  const edit = jsonEdit(rule);
  wrap('JSON.parse', { apply: (f, me, args) => { const o = Reflect.apply(f, me, args); try { return edit(o) ?? o; } catch { return o; } } });
}
/// json-edit-fetch-response trusted-json-edit-fetch-response
function jsonEditFetch(rule, ...more) {
  editFetch(requestTest(extras(more).propsToMatch), fitEdit(jsonEdit(rule)));
}
/// json-edit-xhr-response trusted-json-edit-xhr-response
function jsonEditXhr(rule, ...more) {
  editXhr(requestTest(extras(more).propsToMatch), fitEdit(jsonEdit(rule)));
}
/// trusted-edit-inbound-object trusted
function editInbound(path, at, rule) {
  const edit = jsonEdit(rule), n = parseInt(at, 10);
  wrap(path, {
    apply(f, me, args) {
      const o = args[n];
      try {
        // Work on a copy, so that the page's own object stays as it was.
        if (o !== null && typeof o === 'object') { const now = edit(nativeParse(nativeStringify(o))); if (now !== undefined) args[n] = now; }
      } catch {}
      return Reflect.apply(f, me, args);
    },
  });
}
/// trusted-replace-xhr-response trusted
function replaceXhr(what, by, want) {
  const re = pattern(what);
  editXhr(requestTest(want), t => t.replace(re, by));
}
/// trusted-replace-fetch-response trusted-rpfr trusted
function replaceFetch(what, by, want) {
  const re = pattern(what);
  editFetch(requestTest(want), t => t.replace(re, by));
}
/// trusted-replace-outbound-text trusted
function replaceOutbound(path, what, by, ...more) {
  const re = pattern(what), hit = test(extras(more).condition);
  wrap(path, { apply: (f, me, args) => { const t = Reflect.apply(f, me, args); return typeof t === 'string' && hit(t) ? t.replace(re, by) : t; } });
}
/// replace-node-text rpnt trusted-rpnt trusted-replace-node-text trusted
function replaceNode(name, what, by, ...more) {
  const x = extras(more), re = pattern(what), need = test(x.condition), skip = x.excludes && test(x.excludes);
  let left = parseInt(x.sedCount, 10) || Infinity;
  nodeText(name, t => {
    if (!left || !need(t) || skip?.(t)) return;
    const now = t.replace(re, by);
    if (now !== t) left--;
    return now;
  });
}
/// remove-node-text rmnt
function removeNode(name, needle, ...more) {
  const hit = test(needle), x = extras(more), need = test(x.condition);
  nodeText(name, t => hit(t) && need(t) ? '' : t);
}
/// trusted-prevent-dom-bypass trusted
function noBypass(path, name) {
  // Pages take a fresh, unchanged function out of an empty frame. Give them this page's one.
  wrap(path, {
    apply(f, me, args) {
      const r = Reflect.apply(f, me, args);
      for (const e of args) if (e instanceof HTMLIFrameElement) try {
        const w = e.contentWindow;
        if (!w) continue;
        if (!name) Object.defineProperty(e, 'contentWindow', { value: self_ });
        else { const keys = name.split('.'), last = keys.pop(); keys.reduce((o, k) => o[k], w)[last] = keys.reduce((o, k) => o[k], self_)[last]; }
      } catch {}
      return r;
    },
  });
}
