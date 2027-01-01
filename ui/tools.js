// Готовит страницу инструментов разработчика: связь с сайтом через браузер, место под сайт, цвета нашей темы.
// Выполняется раньше её собственных скриптов.
(look, secret) => {
  if (secret) {
    // Настройки страниц devtools:// движок хранит общими для обычных вкладок и инкогнито, а среди них история консоли.
    // Поэтому в инкогнито всё живёт в памяти и пропадает вместе с панелью
    const all = new Map();
    try { for (const [k, v] of Object.entries(localStorage)) if (!/history|recent|snippet|breakpoint|watch/i.test(k)) all.set(k, v); } catch {}
    const own = {
      getItem: (k) => all.get(String(k)) ?? null, setItem: (k, v) => void all.set(String(k), String(v)), removeItem: (k) => void all.delete(String(k)),
      clear: () => all.clear(), key: (i) => [...all.keys()][i] ?? null,
    };
    const box = new Proxy({}, {
      get: (_, k) => k === "length" ? all.size : own[k] ?? all.get(k), has: (_, k) => k in own || all.has(k),
      set: (_, k, v) => { all.set(k, String(v)); return true; }, deleteProperty: (_, k) => { all.delete(k); return true; },
      ownKeys: () => [...all.keys()], getOwnPropertyDescriptor: (_, k) => all.has(k) ? { value: all.get(k), writable: true, enumerable: true, configurable: true } : undefined,
    });
    Object.defineProperty(window, "localStorage", { value: box });
  }
  const out = window.violetOut, say = (what, more) => out("violet:" + what + (more ? " " + JSON.stringify(more) : ""));
  window.WebSocket = class {
    constructor() {
      // Сообщений бывают тысячи: разбираем понемногу, чтобы панель успевала рисоваться
      const queue = [], turn = new MessageChannel();
      let at = 0, going = false;
      const pump = () => {
        const end = performance.now() + 8;
        while (at < queue.length && performance.now() < end) { const m = queue[at++]; try { this.onmessage?.({ data: m }); } catch (e) { console.error(e); } }
        if (at < queue.length) return turn.port2.postMessage(0);
        queue.length = at = 0;
        going = false;
      };
      turn.port1.onmessage = pump;
      window.violetIn = (m) => { for (const one of m) queue.push(one); if (!going) { going = true; pump(); } };
      say("hello"); setTimeout(() => this.onopen?.({})); }
    send(m) { out(m); }
    close() {}
  };
  const keep = (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch {} };
  try { if (!/^"(right|bottom|left)"$/.test(localStorage.getItem("currentDockState") ?? "")) keep("currentDockState", "right"); } catch {}
  const ui = () => import("./ui/legacy/legacy.js");
  let style;
  // Цвета берём у окна: фон меню, текст, акцент
  window.violetLook = (l) => {
    const mix = (a, n, b) => `color-mix(in srgb, ${a} ${n}%, ${b})`, base = l.pop, ink = l.ink, up = (n) => mix(ink, n, base);
    const vars = {
      "--sys-color-surface": base, "--sys-color-cdt-base-container": base, "--sys-color-cdt-base": up(5), "--color-background": base, "--app-color-toolbar-background": up(4), "--app-color-menu-background": up(7), "--app-color-card-background": up(5),
      "--color-background-elevation-0": up(4), "--color-background-elevation-1": up(4), "--color-background-elevation-2": up(8), "--color-background-elevation-dark-only": up(4), "--dev-tools-background-readonly": base,
      "--sys-color-surface1": up(3), "--sys-color-surface2": up(5), "--sys-color-surface3": up(7), "--sys-color-surface4": up(8), "--sys-color-surface5": up(10), "--sys-color-surface-variant": up(14), "--sys-color-neutral-container": up(8),
      "--sys-color-on-surface": ink, "--sys-color-on-surface-subtle": l.dim, "--sys-color-on-surface-secondary": l.dim, "--color-text-primary": ink, "--text-primary": ink, "--icon-default": l.dim, "--icon-default-hover": ink,
      "--sys-color-divider": up(12), "--sys-color-on-base-divider": up(12), "--sys-color-divider-prominent": l.popline, "--divider-line": up(12), "--divider-color": up(12), "--sys-color-neutral-outline": l.popline,
      "--sys-color-primary": l.accent, "--sys-color-primary-bright": l.accent, "--color-primary": l.accent, "--icon-primary": l.accent, "--icon-toggled": l.accent, "--sys-color-state-focus-ring": l.accent, "--sys-color-on-primary": l.on,
      "--sys-color-tonal-container": mix(l.accent, 34, base), "--sys-color-on-tonal-container": ink, "--sys-color-tonal-outline": l.popline, "--sys-color-state-hover-on-subtle": mix(ink, 9, "transparent"), "--sys-color-state-focus-select": mix(l.accent, 34, base),
      "--neutral-layer-l1": base, "--neutral-layer-l2": up(5), "--neutral-layer-l3": up(4), "--neutral-layer-l4": base, "--neutral-fill-rest": up(14), "--neutral-fill-hover": up(18), "--neutral-fill-active": up(12), "--neutral-fill-rest-l1": up(10), "--neutral-foreground-rest": ink,
      "--neutral-stroke-rest": l.popline, "--neutral-stroke-divider-rest": up(12), "--neutral-divider-rest": up(12), "--dev-tools-editor-selection": mix(l.accent, 24, base),
      "--accent-fill-rest": l.accent, "--accent-fill-hover": l.accent, "--accent-fill-active": l.accent, "--accent-foreground-rest": l.accent, "--accent-foreground-hover": l.accent, "--accent-foreground-active": l.accent, "--tabbed-pane-tab-selected-fill": base, "--tabbed-pane-highlight": l.accent,
    };
    style ??= document.createElement("style");
    style.textContent = `:root, body, .theme-with-dark-background, .-theme-with-dark-background { ${Object.entries(vars).map(([k, v]) => `${k}: ${v} !important;`).join(" ")} accent-color: ${l.accent}; }
      ::-webkit-scrollbar { width: 10px; height: 10px; } ::-webkit-scrollbar-thumb { background: ${up(22)}; border-radius: 5px; border: 2px solid ${base}; } ::-webkit-scrollbar-corner, ::-webkit-scrollbar-track { background: transparent; }
      html, body { background: ${base} !important; }`;
    (document.head ?? document.documentElement)?.append(style);
    const want = l.light ? "default" : "dark";
    keep("uiTheme", want);
    // Уже открытым инструментам светлую или тёмную тему меняем на ходу
    if (window.violetSet) import("./core/common/common.js").then((c) => c.Settings.Settings.instance().moduleSetting("ui-theme").set(want)).catch(() => {});
  };
  window.violetDo = (what) => {
    const api = window.InspectorFrontendAPI ?? window.DevToolsAPI;
    if (what === "pick") api?.enterInspectElementMode?.();
    if (what === "console") api?.showPanel?.("console");
  };
  const begin = () => {
    window.violetLook(look);
    const host = window.InspectorFrontendHost;
    if (!host) return;
    const after = (name, run) => { const own = host[name]; host[name] = function (...a) { const r = own?.apply(this, a); run(...a); return r; }; };
    after("setInspectedPageBounds", (r) => say("place", [r.x, r.y, r.width, r.height]));
    host.closeWindow = () => say("close");
    after("readyForTest", () => {
      window.violetSet = true;
      let picked = () => true;
      const known = ui().then(async (u) => {
        // Отдельного окна у инструментов нет: «открепить» ставит их справа
        const dock = u.DockController.DockController.instance(), side = dock.setDockSide;
        dock.setDockSide = (s) => side.call(dock, s === "undocked" ? "right" : s);
        const sdk = await import("./core/sdk/sdk.js");
        picked = () => !!u.Context.Context.instance().flavor(sdk.DOMModel.DOMNode);
        // Приветствие Edge не нужно
        const pane = u.InspectorView.InspectorView.instance().tabbedPane; for (const id of ["welcome", "home"]) if (pane?.hasTab?.(id)) pane.closeTab(id);
      }).catch(() => {});
      // Ждём дерево страницы, а потом — пока нарисованное дойдёт до экрана: так же, как soon в motion.ts
      const dot = document.body.appendChild(document.createElement("i"));
      dot.style.cssText = "position:fixed;left:0;top:0;width:1px;height:1px;z-index:-1;pointer-events:none;will-change:transform";
      const step = (n) => requestAnimationFrame(() => { if (!n) { dot.remove(); say("ready"); return; } dot.style.transform = `translateX(${n}px)`; step(n - 1); });
      const wait = (n) => picked() || !n ? step(2) : setTimeout(wait, 25, n - 1);
      known.then(() => wait(32));
    });
  };
  document.addEventListener("DOMContentLoaded", begin);
}
