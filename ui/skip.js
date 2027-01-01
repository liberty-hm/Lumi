// Перематывает вставки спонсоров в ролике YouTube. Живёт в отдельном мире: страница его не видит.
// cuts — вставки [начало, конец, длина ролика], video — номер ролика, для которого они верны.
((cuts, video, look, motion) => {
  globalThis.lumiSkip?.();
  globalThis.lumiSkip = undefined;
  if (!cuts.length) return;
  const off = new AbortController(), how = { capture: true, signal: off.signal }, kept = new Set();
  let mine = -1, timer = 0, pill = null;
  const stop = () => { off.abort(); clearTimeout(timer); pill?.(); };
  globalThis.lumiSkip = stop;

  const color = (c, other) => (CSS.supports("color", c) ? c : other);
  const long = (s) => (s < 60 ? `${s} сек` : `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`);
  /** Сообщение над видео. Оно своё, а не окна: во весь экран видно только страницу */
  const say = (v, i, secs) => {
    pill?.();
    const host = document.createElement("div"), root = host.attachShadow({ mode: "closed" }), sheet = new CSSStyleSheet(), r = v.getBoundingClientRect();
    const at = { all: "initial", position: "fixed", inset: "auto", left: `${r.left + r.width / 2}px`, top: `${Math.min(r.bottom, innerHeight) - 118}px`, translate: "-50% 0", margin: "0", padding: "0", border: "0", background: "none", overflow: "visible", display: "block", "z-index": "2147483647" };
    for (const [k, x] of Object.entries(at)) host.style.setProperty(k, x, "important");
    sheet.replaceSync(`div { display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 5px 0 15px; border-radius: 18px; white-space: nowrap; font: 13px "Segoe UI Variable Text", "Segoe UI", sans-serif; color: ${color(look.ink, "#f2effb")}; background: ${color(look.pop, "#1b1729")}; border: 1px solid ${color(look.popline, "#3a3354")}; box-shadow: 0 8px 24px rgb(0 0 0 / .35); }
button { all: unset; height: 26px; padding: 0 12px; border-radius: 13px; cursor: pointer; font-weight: 600; color: ${color(look.on, "#fff")}; background: ${color(look.accent, "#8b7cf6")}; transition: filter .15s; }
button:hover, button:focus-visible { filter: brightness(1.12); }`);
    root.adoptedStyleSheets = [sheet];
    const box = document.createElement("div"), back = document.createElement("button");
    back.textContent = "Вернуть";
    box.append(`Вставка спонсора: пропущено ${long(secs)}`, back);
    root.append(box);
    document.documentElement.append(host);
    try { host.popover = "manual"; host.showPopover(); } catch {}
    const still = !motion || matchMedia("(prefers-reduced-motion: reduce)").matches, far = { opacity: 0, transform: "translateY(12px)" }, near = { opacity: 1, transform: "none" };
    if (!still) box.animate([far, near], { duration: 300, easing: "cubic-bezier(.2,.9,.3,1)" });
    const end = setTimeout(() => pill === hide && hide(), 5000);
    const hide = () => {
      if (pill === hide) pill = null;
      clearTimeout(end);
      if (still) return host.remove();
      box.animate([near, far], { duration: 200, easing: "ease-in", fill: "forwards" }).finished.finally(() => host.remove());
    };
    back.onclick = (e) => { e.stopPropagation(); kept.add(i); mine = v.currentTime = cuts[i][0]; hide(); };
    pill = hide;
  };

  const player = (v) => { const box = document.querySelector("#movie_player"); return v instanceof HTMLVideoElement && (!box || box.contains(v)); };
  // Пока идёт реклама самого YouTube, время в том же видео — её, а не ролика
  const ready = (v) => !document.querySelector("#movie_player.ad-showing, #movie_player.ad-interrupting") && Number.isFinite(v.duration);
  /** Ролик могли перезалить другой длины: тогда метки врут */
  const fits = (v, [, , whole]) => !whole || Math.abs(whole - v.duration) < 3;

  const check = (v) => {
    clearTimeout(timer);
    if (new URL(location.href).searchParams.get("v") !== video) return stop();
    if (v.paused || !ready(v)) return;
    const now = v.currentTime;
    const i = cuts.findIndex((c, i) => !kept.has(i) && fits(v, c) && now >= c[0] - .02 && now < c[1] - .3);
    if (i >= 0) {
      const to = Math.min(cuts[i][1], v.duration);
      mine = v.currentTime = to;
      return say(v, i, Math.max(1, Math.round(to - now)));
    }
    // Время страница сообщает раз в четверть секунды, а начало вставки хочется поймать точно
    const next = cuts.find((c, i) => !kept.has(i) && fits(v, c) && c[0] > now);
    const wait = next ? (next[0] - now) / (v.playbackRate || 1) : 9;
    if (wait < .4) timer = setTimeout(() => check(v), wait * 1000);
  };
  document.addEventListener("timeupdate", (e) => { if (player(e.target)) check(e.target); }, how);
  // Перемотал в середину вставки сам — значит, хочет её посмотреть
  document.addEventListener("seeking", (e) => {
    const v = e.target;
    if (!player(v) || !ready(v)) return;
    const now = v.currentTime, own = Math.abs(now - mine) < .5;
    mine = -1;
    if (!own) cuts.forEach((c, i) => { if (now > c[0] + .5 && now < c[1]) kept.add(i); });
  }, how);
})
