// Каскад для содержимого сайтов. Выполняется внутри страницы: до её загрузки ("open"),
// при возвращении на вкладку ("again") и перед закрытием ("close"). Ничего в странице не меняет, только проигрывает анимацию.
(mode, sent) => {
  try {
    if (top !== self) return;
    const again = mode === "again";
    // Первой странице вкладки браузер шлёт скрипт дважды (см. Ev::Arrived), играем один раз
    if (mode === "open") {
      const KEY = Symbol.for("violet.cascade");
      if (window[KEY] === document) return;
      Object.defineProperty(window, KEY, { value: document, configurable: true });
    }
    // Сообщает браузеру, что первый кадр каскада нарисован и страницу можно показывать
    const web = window.chrome?.webview, post = web?.postMessage?.bind(web);
    let told = false;
    const painted = (first) => {
      if (told) return;
      told = true;
      // Кадр доходит до экрана позже, чем его посчитала страница: с двумя кадрами запаса изредка мелькал старый
      // Возвращаясь на вкладку, старого кадра не боимся: на нём то же самое, а ждать человеку незачем
      let frames = again ? 2 : 5;
      const wait = () => { if (--frames) requestAnimationFrame(wait); else post?.("violet:painted"); };
      // Новый документ движок выводит не сразу. Анимация трогается только вместе с первым настоящим кадром — его и ждём
      if (first) first.ready.then(() => { frames = 1; requestAnimationFrame(wait); }, () => requestAnimationFrame(wait));
      else requestAnimationFrame(wait);
    };
    // Файлы и служебные страницы не анимируем, но о первом кадре сообщаем
    if (!/^https?:$/.test(location.protocol) || !/html/.test(document.contentType) || matchMedia("(prefers-reduced-motion: reduce)").matches) {
      if (mode !== "close") painted();
      return;
    }
    const seen = new WeakSet(), skip = /^(SCRIPT|STYLE|LINK|META|NOSCRIPT|TEMPLATE|BR|HEAD)$/;
    const closing = mode === "close", leaving = [];
    const [duration, step, rise, late] = again ? [170, 5, 9, 60] : [280, 16, 16, 200];
    let next = 0, count = 0, visited = 0, first = null;

    const show = (e, now, still) => {
      if (closing) { count++; leaving.push([e, still]); return; }
      next = Math.min(Math.max(next, now), now + late);
      // На открытой раньше странице всё видно сразу, блоки только подтягиваются на место
      if (again && still) return;
      const from = still ? { opacity: 0 } : again ? { translate: `0 ${rise}px` } : { opacity: 0, translate: `0 ${rise}px` };
      const a = e.animate([from, {}], { duration, delay: next - now, easing: "cubic-bezier(.16,.84,.24,1)", fill: "backwards" });
      first ??= a;
      next += step;
      count++;
    };
    const walk = (e, now) => {
      if (count >= 70 || ++visited > 900 || skip.test(e.tagName)) return;
      const r = e.getBoundingClientRect(), kids = e.shadowRoot ? [...e.shadowRoot.children, ...e.children] : e.children;
      const empty = r.width < 2 || r.height < 2;
      if (!empty && (r.top >= innerHeight || r.bottom <= 0 || r.left >= innerWidth || r.right <= 0)) return;
      // Крупные блоки раскрываем до мелких: каждый мелкий появляется в свою очередь
      if (!empty && (r.height <= innerHeight * .34 || !kids.length)) {
        if (seen.has(e)) return;
        seen.add(e);
        // То, что уже показано вместе с блоком, второй раз не проявляем
        for (const c of e.querySelectorAll("*")) seen.add(c);
        const media = /^(VIDEO|CANVAS|IFRAME|EMBED|OBJECT)$/.test(e.tagName) || !!e.querySelector("video, canvas, iframe");
        if ((again && media) || (!closing && r.height > innerHeight * .8)) return;
        show(e, now, media || getComputedStyle(e).position === "fixed");
        return;
      }
      for (const c of kids) walk(c, now);
    };
    const pass = () => {
      visited = 0;
      if (document.body) for (const c of document.body.children) walk(c, performance.now());
    };
    if (again) {
      painted();
      // Страница была занята и ответила поздно: она уже на экране, дёргать её нечего
      return Date.now() - sent < 80 ? pass() : undefined;
    }
    if (closing) {
      pass();
      // Обратный порядок, вниз и быстро: вкладка закроется примерно через 0,2 с
      const gap = Math.min(16, 70 / leaving.length);
      leaving.reverse().forEach(([e, still], i) => e.animate([{}, still ? { opacity: 0 } : { opacity: 0, translate: "0 22px" }],
        { duration: 100, delay: i * gap, easing: "ease-in", fill: "both" }));
      return;
    }

    // Пока страница открывается, проявляем блоки по мере появления — до их первой отрисовки
    let end = 0, loaded = false;
    const tick = () => {
      try { pass(); } catch { return; }
      const now = performance.now();
      if (count || document.readyState === "complete") painted(first);
      if (count && !end) end = now + 2500;
      if (!loaded && document.readyState === "complete") { loaded = true; end = Math.min(end || Infinity, now + 300); }
      if (count < 70 && (!end || now < end)) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  } catch { /* анимация не должна мешать сайту */ }
}
