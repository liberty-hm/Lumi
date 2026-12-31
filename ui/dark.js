// Тёмный режим сайтов. Выполняется внутри страницы до её загрузки. Сайт, который тёмный сам, не трогает,
// остальные перекрашивает Dark Reader (vendor/darkreader.js): `lib` запускает его, только когда он нужен.
(cfg, lib) => {
  try {
    if (!/^(https?|file|about|blob|data):$/.test(location.protocol) || !/html/.test(document.contentType)) return;
    const KEY = Symbol.for("violet.dark"), framed = top !== self;
    // Новая вкладка, открытая ссылкой, получает окно от пустой страницы вместе с прежней меткой: сверяем и документ
    const page = document;
    if (window[KEY]?.page === page) { window[KEY](cfg); return; }
    const get = window.fetch.bind(window), Answer = window.Response, web = window.chrome?.webview;
    // В таком переиспользованном окне сообщения до браузера не доходят
    const ask = window[KEY] ? null : web?.postMessage?.bind(web);
    const site = (() => {
      const up = location.ancestorOrigins;
      try { return new URL(up?.length ? up[up.length - 1] : location.href).host.replace(/^www\./, ""); } catch { return ""; }
    })();
    const wanted = (c) => c.want ?? (c.on && !c.skip.includes(site));
    // `live`: режим включили на уже открытой странице, начинаем с её обычного вида
    let want = !cfg.live && wanted(cfg), theme = cfg.theme, calm = cfg.calm, reader = null, on = false;

    const sheet = (text) => {
      const s = new CSSStyleSheet();
      s.replaceSync(text);
      const at = () => document.adoptedStyleSheets.indexOf(s);
      return { put: () => { if (at() < 0) document.adoptedStyleSheets.push(s); }, drop: () => { const i = at(); if (i >= 0) document.adoptedStyleSheets.splice(i, 1); } };
    };
    // Пока неясно, какой это сайт, фон уже тёмный: белой вспышки нет. Встроенные окна прозрачны, им он не нужен
    const shade = sheet("html{background-color:#181a1b!important;color-scheme:dark!important}");
    const still = sheet("*,*::before,*::after{transition:none!important}");

    // Простая перекраска для сайтов, которые запрещают встроенные стили: цвета наоборот, фото и видео как были
    const flip = sheet(":where(html){background-color:#fff}html{filter:invert(.93) hue-rotate(180deg)!important}img,video,canvas,iframe,embed,object,svg image,[style*='url(']{filter:invert(1) hue-rotate(180deg)!important}");
    let flat = false;

    // ---- чужие стили страница прочитать не может, их приносит браузер
    const waits = new Map();
    let asked = 0;
    web?.addEventListener?.("message", ({ data }) => { const done = waits.get(data?.violetCss); if (done) { waits.delete(data.violetCss); done(data.text); } });
    const pull = async (url) => {
      if (framed || !ask || new URL(url).origin === location.origin || /\.(png|jpe?g|gif|webp|svg|avif|ico)([?#]|$)/i.test(url)) return get(url, { cache: "force-cache" });
      const css = await new Promise((done) => {
        const n = ++asked;
        waits.set(n, done);
        ask(`violet:css:${n}:${url}`);
        setTimeout(() => { if (waits.delete(n)) done(null); }, 9000);
      });
      return css === null ? get(url, { credentials: "omit" }) : new Answer(css, { headers: { "content-type": "text/css" } });
    };
    const load = () => {
      if (!reader) { reader = lib(); reader.setFetchMethod(pull); }
      return reader;
    };

    // ---- тёмный ли сайт сам по себе
    let dot = null;
    /** Яркость фона от 0 до 1; `null` — фон прозрачный */
    const light = (e) => {
      const c = getComputedStyle(e).backgroundColor;
      let v = /^rgba?\(/.test(c) ? c.match(/[\d.]+/g).map(Number) : null;
      if (!v) {
        dot ??= new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true });
        dot.clearRect(0, 0, 1, 1);
        dot.fillStyle = c;
        dot.fillRect(0, 0, 1, 1);
        v = [...dot.getImageData(0, 0, 1, 1).data];
        v[3] /= 255;
      }
      return (v[3] ?? 1) < .5 ? null : (v[0] * .299 + v[1] * .587 + v[2] * .114) / 255;
    };
    const measure = () => {
      const html = document.documentElement, body = document.body, own = getComputedStyle(html).colorScheme;
      const scheme = own && own !== "normal" ? own : document.querySelector('meta[name="color-scheme"]')?.content ?? "";
      const canvas = light(html) ?? light(body) ?? (/dark/.test(scheme) && (!/light/.test(scheme) || matchMedia("(prefers-color-scheme: dark)").matches) ? 0 : null);
      // Фон часто красит не сама страница, а блок во весь экран: смотрим, что видно в пяти точках
      const spots = [[.5, .2], [.5, .5], [.5, .8], [.15, .5], [.85, .5]].map(([x, y]) => {
        for (let e = document.elementFromPoint(innerWidth * x, innerHeight * y); e && e !== body && e !== html; e = e.parentElement ?? e.getRootNode().host) {
          const l = light(e);
          if (l !== null) return l;
        }
        return null;
      });
      if (canvas === null) return spots.filter((l) => l !== null && l < .4).length >= 4;
      return canvas < .4 && spots.filter((l) => l > .5).length < 3;
    };
    const isDark = () => {
      // Меряем без нашей краски и без плавных переходов: иначе увидим не цвет сайта, а его полпути
      const ours = [...document.querySelectorAll("style.darkreader")].map((e) => e.sheet)
        .concat([...document.adoptedStyleSheets].filter((s) => s.cssRules[0]?.selectorText?.startsWith("#__darkreader"))).filter((s) => s && !s.disabled);
      still.put();
      if (flat) flip.drop();
      for (const s of ours) s.disabled = true;
      try { return measure(); } finally {
        for (const s of ours) s.disabled = false;
        if (ours.length) void getComputedStyle(document.body).backgroundColor;
        if (flat) flip.put();
        still.drop();
      }
    };

    // ---- краска
    /** Чёрные надписи-картинки, которые на тёмном не видны: логотип Википедии */
    const LOGOS = [".mw-logo-wordmark", ".mw-logo-tagline"];
    const paint = () => {
      if (flat) return;
      load().enable(theme, { invert: LOGOS, css: "", ignoreInlineStyle: [], ignoreImageAnalysis: [], ignoreCSSUrl: [], disableStyleSheetsProxy: false });
      const style = document.querySelector("style.darkreader");
      if (style && !style.sheet) { reader.disable(); flat = true; flip.put(); }
    };
    const put = (next) => {
      shade.drop();
      if (next === on) return;
      on = next;
      if (next) paint(); else if (flat) { flip.drop(); flat = false; } else reader.disable();
    };
    const judge = () => {
      if (document !== page) return;
      if (!want) { put(false); return; }
      if (!document.body || (framed && (innerWidth < 60 || innerHeight < 40))) return;
      shade.drop();
      put(!isDark());
    };

    // Сайт может сменить тему сам: это видно по меткам на <html> и <body>
    let marks = "", late = 0, times = 0, watching = false;
    const signs = () => [document.documentElement, document.body].map((e) => e && [e.className, e.style.backgroundColor, e.style.colorScheme, ...[...e.attributes].filter((a) => a.name.startsWith("data-") && !a.name.startsWith("data-darkreader")).map((a) => a.name + a.value)].join()).join();
    const watch = () => {
      if (watching || !document.body) return;
      watching = true;
      marks = signs();
      const seen = new MutationObserver(() => {
        if (!want || late) return;
        // Частые перемены (прокрутка, меню) проверяем всё реже
        late = setTimeout(() => {
          late = 0;
          const now = signs();
          if (now === marks) return;
          marks = now;
          times++;
          judge();
        }, Math.min(20000, 80 * 2 ** times));
      });
      for (const e of [document.documentElement, document.body]) seen.observe(e, { attributes: true });
    };
    const start = () => {
      let done = false;
      const first = () => { if (done || !document.body) return; done = true; judge(); watch(); };
      // Первый кадр движок отдаёт, когда готовы стили: решаем до того, как что-то нарисуется
      const tick = () => { first(); if (!done && document === page) requestAnimationFrame(tick); };
      requestAnimationFrame(tick);
      addEventListener("DOMContentLoaded", () => { if (done) judge(); else first(); });
      addEventListener("load", () => { judge(); setTimeout(judge, 1500); });
    };

    // ---- переключение на открытой странице
    const settled = async () => { for (let i = 0; i < 20 && document.querySelector(".darkreader--fallback")?.textContent; i++) await new Promise((r) => setTimeout(r, 30)); };
    const change = (c) => {
      const next = wanted(c), same = JSON.stringify(c.theme) === JSON.stringify(theme);
      calm = c.calm;
      if (next === want && same) return;
      const act = async () => {
        want = next;
        theme = c.theme;
        for (let i = 0; i < frames.length; i++) frames[i].postMessage({ violetDark: { want, theme, calm } }, "*");
        judge();
        if (on && !same) paint();
        watch();
        await settled();
      };
      if (calm || framed || document.hidden || !document.body || !document.startViewTransition) { act(); return; }
      const v = document.startViewTransition(act);
      for (const p of [v.ready, v.finished, v.updateCallbackDone]) p.catch(() => {});
    };
    change.page = page;
    Object.defineProperty(window, KEY, { value: change, configurable: true });
    if (framed) addEventListener("message", (e) => {
      if (!e.data?.violetDark || e.source !== parent) return;
      e.stopImmediatePropagation();
      change(e.data.violetDark);
    }, true);

    if (want && !framed) shade.put();
    if (cfg.live) change(cfg); else start();
  } catch { /* тёмный режим не должен мешать сайту */ }
}
