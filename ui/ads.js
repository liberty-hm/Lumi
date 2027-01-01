// Прячет пустые места от рекламы. Правила приходят от Lumi до начала страницы, остальные — по классам и id, которые на ней встретились.
(cfg) => {
  if (location.hostname !== cfg.host || window[Symbol.for(cfg.key)]) return;
  const post = window.chrome?.webview?.postMessage.bind(window.chrome.webview), sheet = new CSSStyleSheet();
  // Свои функции запоминаем сразу: страница может их подменить
  const all = Document.prototype.querySelectorAll.bind(document), LATE = /:(?:-abp-(?:contains|properties)|has-text|upward|xpath|matches-(?:css|attr|path)[a-z-]*|min-text-length|others|watch-attr)\(/;
  const wear = () => { try { if (!document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet]; } catch { /* страница уже уходит */ } };
  const late = [];
  const plain = (s) => s.replaceAll(":-abp-has(", ":has(");
  const add = (list, body = "display:none!important") => {
    // Неверное правило отбрасывается одно, не задевая соседей
    for (const s of list) { try { sheet.insertRule(`${s}{${body}}`, sheet.cssRules.length); } catch { /* не поддерживается */ } }
  };
  const hide = (e) => e.style.setProperty("display", "none", "important");

  // ---- правила, которых в CSS нет: «содержит текст», «на уровень выше» и другие

  /** Делит правило на куски: обычный CSS и особые шаги */
  const steps = (s) => {
    const out = [];
    let css = "", i = 0;
    while (i < s.length) {
      const m = /^:([a-z-]+)\(/.exec(s.slice(i));
      if (s[i] === '"' || s[i] === "'") { const end = s.indexOf(s[i], i + 1); css += s.slice(i, end < 0 ? s.length : end + 1); i = end < 0 ? s.length : end + 1; continue; }
      if (!m) { css += s[i++]; continue; }
      let j = i + m[0].length, deep = 1, quote = "", start = j;
      for (; j < s.length && deep; j++) {
        const c = s[j];
        if (c === "\\") j++;
        else if (quote) { if (c === quote) quote = ""; }
        else if ((c === '"' || c === "'") && j === start) quote = c;
        else if (c === "(") deep++;
        else if (c === ")") deep--;
      }
      const arg = s.slice(start, j - 1), special = LATE.test(m[0]) || (/^(has|not)$/.test(m[1]) && LATE.test(arg));
      if (special) { if (css) out.push(["css", css]); css = ""; out.push([m[1], arg]); } else css += s.slice(i, j);
      i = j;
    }
    if (css) out.push(["css", css]);
    return out;
  };
  const test = (arg) => {
    const a = arg.replace(/^(["'])(.*)\1$/, "$2"), m = /^\/(.+)\/([imsu]*)$/.exec(a);
    if (m) { const r = new RegExp(m[1], m[2]); return (t) => r.test(t); }
    return (t) => t.includes(a);
  };
  const inside = (e, css) => [...e.querySelectorAll(/^\s*[>+~]/.test(css) ? `:scope ${css}` : css)];
  const run = (list, root) => {
    let set = root ? [root] : null;
    for (const [op, arg] of list) {
      if (op === "css") {
        if (!set) set = [...all(arg)];
        // Кусок без пробела впереди уточняет сам элемент, с пробелом — ищет внутри
        else set = [...new Set(set.flatMap((e) => (/^[\s>+~]/.test(arg) || e === root ? inside(e, arg) : e.matches(arg) ? [e] : [])))];
        continue;
      }
      set ??= [...all("*")];
      if (op === "has-text" || op === "-abp-contains") { const t = test(arg); set = set.filter((e) => t(e.textContent)); }
      else if (op === "has" || op === "not") { const l = steps(arg), want = op === "has"; set = set.filter((e) => (run(want ? l : l, e).length > 0) === want); }
      else if (op === "upward") {
        const n = +arg;
        set = [...new Set(set.map((e) => { if (!n) return e.parentElement?.closest(arg); for (let k = n; k && e; k--) e = e.parentElement; return e; }).filter(Boolean))];
      } else if (op === "xpath") {
        set = set.flatMap((e) => { const r = document.evaluate(arg, e, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null); return Array.from({ length: r.snapshotLength }, (_, i) => r.snapshotItem(i)).filter((x) => x.nodeType === 1); });
      } else if (op === "min-text-length") set = set.filter((e) => e.textContent.length >= +arg);
      else if (op === "matches-path") { if (!test(arg)(location.pathname + location.search)) return []; }
      else if (op.startsWith("matches-css")) {
        const [name, value] = arg.split(/:\s*(.*)/s), t = /^\//.test(value) ? test(value) : (v) => v === value, part = op.slice(11).replace("-", "::") || null;
        set = set.filter((e) => t(getComputedStyle(e, part).getPropertyValue(name.trim())));
      } else return [];
      if (!set.length) break;
    }
    return set ?? [];
  };
  const act = {
    hide,
    remove: (e) => e.remove(),
    style: (e, css) => { for (const p of css.split(";")) { const [k, v] = p.split(/:\s*(.*)/s); if (v) e.style.setProperty(k.trim(), v.replace(/!\s*important/, "").trim(), "important"); } },
    "remove-attr": (e, a) => { for (const n of a.split("|")) e.removeAttribute(n.trim()); },
    "remove-class": (e, a) => { for (const n of a.split("|")) e.classList.remove(n.trim()); },
  };
  for (const s of cfg.hide.map(plain)) LATE.test(s) ? late.push([steps(s), "hide"]) : add([s]);
  for (const p of cfg.acts) {
    const { selector, action } = JSON.parse(p), css = plain(selector.map((o) => (o.type === "css-selector" ? o.arg : `:${o.type}(${o.arg})`)).join(""));
    if (!LATE.test(css) && (!action || action.type === "style")) add([css], action ? action.arg.replace(/\s*!important/g, "").replace(/;|$/g, "!important;") : undefined);
    else if (!action || act[action.type]) late.push([steps(css), action?.type ?? "hide", action?.arg]);
  }
  wear();

  // ---- правила по классам и id

  const seen = new Set(), fresh = [[], []];
  const look = (e) => {
    if (e.id && typeof e.id === "string" && !seen.has("#" + e.id)) { seen.add("#" + e.id); fresh[1].push(e.id); }
    for (const c of e.classList) if (!seen.has(c)) { seen.add(c); fresh[0].push(c); }
  };
  const ask = () => { while (fresh[0].length || fresh[1].length) post(`violet:ads:${JSON.stringify(fresh.map((l) => l.splice(0, 4000)))}`); };
  let timer = 0, last = 0;
  const sweep = () => {
    timer = 0;
    last = performance.now();
    wear();
    for (const [l, what, arg] of late) { try { for (const e of run(l)) act[what](e, arg); } catch { /* правило не для этой страницы */ } }
    last = performance.now() * 2 - last + (late.length ? 150 : 0);
  };
  // Тяжёлые правила не должны занимать страницу: чем дольше они идут, тем реже повторяются
  const later = () => { if (!timer && late.length) timer = setTimeout(sweep, Math.max(0, last - performance.now())); };
  const generic = cfg.generic && top === self && post;
  if (generic || late.length) {
    // Быстрая страница успевает нарисовать начало раньше, чем придут правила
    if (generic && document.documentElement) { for (const e of all("*")) look(e); ask(); }
    new MutationObserver((list) => {
      if (generic) {
        for (const m of list) {
          if (m.type === "attributes") look(m.target);
          else for (const n of m.addedNodes) if (n.nodeType === 1) { look(n); if (n.firstElementChild) for (const e of n.getElementsByTagName("*")) look(e); }
        }
        ask();
      }
      later();
    }).observe(document, { childList: true, subtree: true, ...(generic ? { attributes: true, attributeFilter: ["class", "id"] } : {}) });
  }
  addEventListener("DOMContentLoaded", () => { wear(); later(); }, { once: true });

  // Картинку движок запрашивает раньше, чем она появится на странице, поэтому адреса помним
  const lost = new Set(), clear = (e) => { if (lost.has(e.currentSrc || e.src || e.data) || lost.has(e.src)) hide(e); };
  addEventListener("error", (ev) => { if (lost.size && ev.target instanceof HTMLImageElement) clear(ev.target); }, true);

  /** Ответ Lumi: правила для найденных классов или адреса заблокированных картинок и рамок */
  Object.defineProperty(window, Symbol.for(cfg.key), { value: ({ css, gone }) => {
    if (css) { add(css); wear(); }
    if (gone) { for (const u of gone) lost.add(u); all("img[src],iframe[src],object[data],embed[src]").forEach(clear); }
  } });
}
