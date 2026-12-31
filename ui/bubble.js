// Всплывающее окно расширения: сообщает браузеру размер содержимого и проигрывает каскад
(calm, edge) => {
  if (top !== self || location.pathname === "/manifest.json") return;
  const web = window.chrome?.webview, post = web?.postMessage.bind(web);
  if (!post) return;
  let last = "", held = [], queued = 0;
  /** Как Chrome: самая узкая ширина, при которой содержимое помещается, и высота при ней */
  const measure = () => {
    queued = 0;
    const html = document.documentElement, body = document.body;
    if (!body) return;
    const { width, height } = html.style;
    html.style.width = "min-content";
    html.style.height = "auto";
    const r = html.getBoundingClientRect(), size = [Math.ceil(r.width), Math.ceil(Math.max(r.height, body.offsetHeight))].join();
    html.style.width = width;
    html.style.height = height;
    high = Math.max(r.height, body.offsetHeight);
    trim();
    if (size !== last) post(`violet:size:${(last = size)}`);
  };
  const soon = () => { queued ||= setTimeout(measure, 40); };
  const blocks = (e, out) => {
    for (const c of e.children) {
      const r = c.getBoundingClientRect();
      if (out.length > 40 || r.width < 2 || r.height < 2) continue;
      if (r.height > 90 && c.children.length) blocks(c, out); else out.push(c);
    }
    return out;
  };
  const CURVE = "cubic-bezier(.16,.84,.24,1)";
  let frame = null, thumb = null, base = null, high = 0, open = calm;
  /** Обрезка по окну, а не по странице: длинная страница прокручивается, а углы стоят на месте. `h` — видимая высота */
  const cut = (h = innerHeight) => {
    const r = document.documentElement.getBoundingClientRect();
    return `inset(${-r.top}px ${r.right - innerWidth}px ${r.bottom - h}px ${-r.left}px round 16px)`;
  };
  const trim = () => {
    if (!frame) return;
    // До показа окно свёрнуто: первый же кадр будет началом раскрытия
    document.documentElement.style.clipPath = open ? cut() : cut(24);
    frame.style.bottom = open ? "0" : `${innerHeight - 24}px`;
    const view = innerHeight, room = view - 28, size = Math.max(28, room * view / high);
    thumb.hidden = high <= view + 1;
    thumb.style.display = thumb.hidden ? "none" : "block";
    thumb.style.height = `${size}px`;
    thumb.style.top = `${13 + (room - size) * Math.min(1, scrollY / (high - view))}px`;
  };
  /** Фон страницы движок красит мимо обрезки, на весь холст. Переносим его на подложку внутри страницы, а холст оставляем прозрачным */
  const ground = () => {
    const html = document.documentElement, body = document.body, css = (e) => getComputedStyle(e), bare = (e) => clear(css(e).backgroundColor) && css(e).backgroundImage === "none";
    html.style.removeProperty("background");
    let from = css(bare(html) ? body : html).background, color = css(bare(html) ? body : html).backgroundColor;
    if (bare(html) && bare(body)) {
      // Страница без своего фона рассчитывает на белый (или тёмный в тёмной схеме). Если почти всё окно закрывает цветной блок, берём его цвет
      const wide = [...body.querySelectorAll("*")].slice(0, 60).find((e) => { const r = e.getBoundingClientRect(); return !clear(css(e).backgroundColor) && r.width > innerWidth * .9 && r.height > body.offsetHeight * .8; });
      html.style.backgroundColor = "Canvas";
      from = color = css(wide ?? html).backgroundColor;
    }
    base.style.background = from;
    base.dataset.color = clear(color) ? "transparent" : color;
    // Пустая картинка: с ней фон body не уходит на холст
    html.style.setProperty("background", "linear-gradient(transparent, transparent)", "important");
  };
  /** Форма окна: гладкие углы, рамка и тонкая полоса прокрутки поверх содержимого */
  const shape = () => {
    const html = document.documentElement;
    html.style.scrollbarWidth = "none";
    frame = document.createElement("div");
    thumb = document.createElement("div");
    base = document.createElement("div");
    base.style.cssText = "all:initial;position:fixed;inset:0;z-index:-1;pointer-events:none";
    frame.style.cssText = `all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none;box-sizing:border-box;border:1px solid ${edge};border-radius:16px`;
    thumb.style.cssText = "all:initial;position:absolute;right:2px;width:6px;border-radius:3px;background:rgb(128 128 128 / .6);pointer-events:auto;touch-action:none";
    thumb.onpointerdown = (e) => {
      const y = e.clientY, from = scrollY;
      e.preventDefault();
      thumb.setPointerCapture(e.pointerId);
      thumb.onpointermove = (m) => scrollTo({ top: from + (m.clientY - y) * (high - innerHeight) / (innerHeight - 28 - thumb.offsetHeight), behavior: "instant" });
      thumb.onpointerup = thumb.onpointercancel = () => { thumb.onpointermove = null; };
    };
    frame.append(thumb);
    html.append(base, frame);
    ground();
    new MutationObserver(ground).observe(html, { attributeFilter: ["class", "data-theme"] });
    new MutationObserver(ground).observe(document.body, { attributeFilter: ["class", "style"] });
    addEventListener("scroll", trim, { passive: true });
    addEventListener("resize", trim);
    trim();
  };
  const roll = (show, timing) => {
    const to = { fill: "both", easing: show ? CURVE : "ease-in", ...timing }, turn = (l) => (show ? l : l.reverse());
    const list = [document.documentElement.animate(turn([{ clipPath: cut(24) }, { clipPath: cut() }]), to),
      frame.animate(turn([{ bottom: `${innerHeight - 24}px` }, { bottom: "0px" }]), to)];
    // Дальше форму держат обычные стили: они следят за размером и прокруткой
    if (show) list.forEach((a) => { a.onfinish = () => a.cancel(); });
    return list;
  };
  const RISE = { opacity: 0, translate: "0 16px" }, clear = (s) => /^(transparent|rgba\(.*, 0\))$/.test(s);
  /** Пелена цвета самой страницы: под ней содержимое появляется и исчезает без скачка цвета */
  const veil = (frames, timing) => {
    const v = document.createElement("div");
    v.style.cssText = `all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none;background:${base.dataset.color}`;
    document.documentElement.insertBefore(v, frame);
    const a = v.animate(frames, { fill: "both", ...timing });
    a.lift = () => v.remove();
    return a;
  };
  const start = () => {
    const body = document.body;
    // Прямая рамка по краю страницы обрывалась бы на скруглённых углах; место под неё остаётся
    body.style.setProperty("border-color", "transparent", "important");
    shape();
    if (!calm) {
      const v = veil([{}, { opacity: 0 }], { duration: 160 });
      v.onfinish = v.lift;
      held = [v,
        ...blocks(body, []).map((e, i) => e.animate([RISE, {}], { duration: 320, delay: 40 + Math.min(i, 14) * 24, easing: CURVE, fill: "backwards" }))];
      held.forEach((a) => a.pause());
    }
    measure();
    new ResizeObserver(soon).observe(body);
    new MutationObserver(soon).observe(body, { childList: true, subtree: true, attributes: true, characterData: true });
    // Содержимое часто дорисовывает скрипт: ждём, пока размер перестанет меняться
    let was = "", calmFor = 0, tries = 0;
    const wait = () => {
      measure();
      calmFor = was === last ? calmFor + 1 : 0;
      was = last;
      if (calmFor >= 2 || ++tries > 20) requestAnimationFrame(() => requestAnimationFrame(() => post("violet:ready")));
      else setTimeout(wait, 40);
    };
    wait();
  };
  window[Symbol.for("violet")] = {
    go: () => {
      if (open) return;
      open = true;
      // Высота окна окончательная только сейчас
      trim();
      roll(true, { duration: 240 });
      held.forEach((a) => a.play());
    },
    leave: () => {
      if (calm) return;
      const list = blocks(document.body, []).reverse(), gap = Math.min(14, 60 / list.length);
      list.forEach((e, i) => e.animate([{}, RISE], { duration: 90, delay: i * gap, easing: "ease-in", fill: "both" }));
      veil([{ opacity: 0 }, {}], { duration: 90, delay: 40 });
      roll(false, { duration: 130, delay: 100 });
      document.documentElement.animate([{}, { opacity: 0 }], { duration: 50, delay: 180, fill: "both" });
    },
  };
  if (document.readyState === "complete") start(); else addEventListener("load", start);
}
