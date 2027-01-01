/** Оформление, меню и страницы самого браузера: настройки и история. */
interface Settings {
  theme: string; accent: string; glass: number; wallpaper: string; wall: number; motion: boolean; pages: string; engine: string; bar: boolean; float: boolean; beat: boolean; tunes: Tunes; cookies: boolean; guard: boolean; skips: boolean;
  passwords: boolean; update: boolean; sites: boolean; restore: boolean; history: boolean; sleep: number; tracking: string;
  ads: boolean; dark: string; dark_bright: number; dark_contrast: number; dark_sepia: number;
}
interface Ext { id: string; name: string; on: boolean; dir: string; store: boolean; info: { version?: string; about?: string; popup?: string; options?: string; icon?: string; name?: string; powers?: string[] } }
interface Right { from: string; kind: number; say: string; yes: boolean }
interface Shared { grab: boolean; passes: PassName[]; pass_never: string[]; ask: Talk | null; zoom: number; rights: Right[]; home: boolean; fresh: { on: boolean; ready: string | null; busy: boolean; say: string }; solid: boolean; ads: { n: number; cuts: number; here: boolean; free: string[]; ready: boolean; busy: boolean; failed: boolean; age: number | null }; settings: Settings; extensions: Ext[]; downloads: string; version: string; dark: boolean; lit: boolean; bright: string[]; otp: { id: number; issuer: string; name: string; site: string }[]; otp_lock: boolean; otp_saved: boolean }

type Theme = [id: string, name: string, light?: boolean];
const themes: Theme[] = [
  ["violet", "Фиолетовая"], ["aurora", "Северное сияние"], ["neon", "Неон"], ["ember", "Закат"], ["abyss", "Глубина"], ["cherry", "Вишня"], ["onyx", "Оникс"],
  ["midnight", "Полночь"], ["forest", "Лес"], ["rose", "Роза"], ["graphite", "Графит"],
  ["light", "Светлая", true], ["cream", "Капучино", true], ["sakura", "Сакура", true], ["sky", "Утро", true], ["matcha", "Матча", true],
];
const toneOf = (id: string) => themes.find((t) => t[0] === id)?.[2] ? "light" : "dark";

/** Карточки тем: каждая нарисована своими цветами */
function themePicks(list: Theme[], wide = 4) {
  const grid = el("div", "themes");
  grid.style.setProperty("--cols", String(wide));
  for (const [id, name] of list) {
    const b = el("button", "theme"), mini = el("div", "mini");
    mini.dataset.theme = id;
    mini.dataset.tone = toneOf(id);
    mini.append(el("i"), el("u"), el("u"));
    b.append(mini, el("span", "", name));
    b.dataset.id = id;
    b.onclick = () => set("theme", id);
    grid.append(b);
  }
  return grid;
}
const engines: [string, string][] = [["google", "Google"], ["yandex", "Яндекс"], ["duckduckgo", "DuckDuckGo"], ["bing", "Bing"]];
const engineName = () => engines.find(([id]) => id === shared?.settings.engine)?.[1] ?? "Google";

let shared: Shared | null = null;
let section = "look", shown = "", drawn = "", asked = 0, visitsShown = false;

const set = (key: keyof Settings, value: unknown) => send("set", { key, value });

let wanted: Settings, waving = false, worn = "";

/** Одевает окно. Новая тема или акцент проходят волной; live — сразу, пока ведут ползунок */
function dress(s: Settings, live = false) {
  const root = document.documentElement;
  wanted = s;
  if (waving) return;
  const look = JSON.stringify([s.theme, s.accent, s.tunes[s.theme]]), recolor = worn !== look;
  worn = look;
  if (live || !recolor || !pageKey || !moving()) { wear(s); return; }
  waving = true;
  document.startViewTransition(() => { waving = false; wear(wanted); }).ready.catch(() => {});
}

function wear(s: Settings) {
  const root = document.documentElement;
  root.dataset.theme = s.theme;
  root.dataset.tone = toneOf(s.theme);
  const tune = s.tunes[s.theme] ?? {};
  paint(root, s.theme, tune);
  if (s.accent) {
    root.style.setProperty("--accent", s.accent);
    root.style.setProperty("--accent2", tune.two ?? s.accent);
    // Пятна обоев тоже пойдут от своего цвета, а не от темы
    for (const n of [1, 2, 3, 4]) root.style.setProperty(`--w${n}`, n === 2 && tune.two ? tune.two : "initial");
    // Подпись на акценте: тёмная на светлом цвете, белая на тёмном
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(s.accent.slice(i, i + 2), 16));
    root.style.setProperty("--on-accent", tune.two ? onBoth(s.accent, tune.two) : r * .299 + g * .587 + b * .114 > 150 ? "#14101f" : "#fff");
  } else {
    root.style.removeProperty("--accent");
    if (tune.two) root.style.setProperty("--on-accent", onBoth(plainOf(s.theme)["--accent"], tune.two)); else root.style.removeProperty("--on-accent");
  }
  // Где Windows не умеет размывать фон, окно непрозрачно
  root.style.setProperty("--glass", String(shared?.solid ? 1.04 : s.glass / 100));
  root.classList.toggle("still", !s.motion);
  hangWall(s);
  markLook(s);
  tellLook(s);
}

let told = "";
/** Цвета для инструментов разработчика: их страница рисуется отдельно от окна */
function tellLook(s: Settings) {
  const css = getComputedStyle(document.documentElement), get = (n: string) => css.getPropertyValue(n).trim();
  const look = { light: toneOf(s.theme) === "light", pop: get("--pop"), popline: get("--popline"), ink: get("--ink"), dim: get("--dim"), accent: get("--accent"), on: get("--on-accent") };
  if (told !== (told = JSON.stringify(look))) send("look", { look });
}

/** Отмечает выбранные тему и цвет везде, где они показаны */
function markLook(s: Settings) {
  const mark = (sel: string, on: (e: HTMLElement) => boolean) => document.querySelectorAll<HTMLElement>(sel).forEach((e) => { e.classList.toggle("on", on(e)); e.setAttribute("aria-pressed", String(on(e))); });
  mark("#inner .theme", (e) => (e.dataset.wall ? e.dataset.wall === s.wallpaper : e.dataset.id === s.theme));
  mark("#menu .dot", (e) => e.dataset.theme === s.theme);
  mark("#inner .swatches button", (e) => (e as HTMLButtonElement).value === s.accent);
  markTune(s);
  const own = document.querySelector<HTMLElement>("#inner .own"), hue = document.querySelector<HTMLInputElement>("#inner .hue input");
  if (own) own.dataset.theme = s.theme;
  if (hue && !hue.matches(":active")) {
    const now = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim();
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(now.slice(i, i + 2), 16));
    // Округление цвета не должно сдвигать ползунок, который уже стоит на этом оттенке
    if (hueHex(+hue.value) !== now) hue.value = String(Math.round(toHsl(r, g, b)[0]));
  }
}

// ---- меню

function closeMenu() {
  if ($("menu").hidden) return;
  popLeaves("menu");
  unfuse();
}

let menuAt: HTMLElement | null = null, justClosed: HTMLElement | null = null;
/** Щёлкнули по той же кнопке, под которой меню только что закрылось: открывать его снова не нужно */
const menuAgain = (at: HTMLElement) => { const again = justClosed === at; justClosed = null; return again; };

/** Открывает меню с готовыми строками под элементом, а если дано место щелчка — там */
function popMenu(at: HTMLElement, rows: HTMLElement[], x?: number, y?: number) {
  if (!$("menu").hidden) closeMenu();
  const menu = $("menu"), r = at.getBoundingClientRect(), top = Math.round(r.bottom) + 6;
  menu.replaceChildren(...rows);
  menu.hidden = false;
  menu.style.maxHeight = `${Math.max(120, innerHeight - top - 10)}px`;
  menu.style.right = "auto";
  menu.style.left = `${Math.max(6, Math.min(x ?? r.left, innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${y ?? Math.max(46, Math.min(top, innerHeight - menu.offsetHeight - 8))}px`;
  menuAt = at;
  menuShown();
}

function menuShown() {
  const r = $("menu").getBoundingClientRect();
  hole("menu", { x: r.x, y: r.y, w: r.width, h: r.height });
  menuEnters();
}

function item(icon: string, name: string, key: string, run: () => void, off = false): HTMLElement {
  const b = el("button", "row") as HTMLButtonElement;
  b.append(svg(icon), el("span", "name cut", name));
  if (key) b.append(el("kbd", "", key));
  b.disabled = off;
  b.onclick = () => { closeMenu(); run(); };
  return b;
}

function openMenu() {
  if (!shared) return;
  const page = !!omni.active && !omni.active.inner, menu = $("menu"), s = shared;
  const dots = el("div", "dots");
  for (const [id, name] of themes) {
    const d = el("button", `dot${id === s.settings.theme ? " on" : ""}`);
    d.dataset.theme = id; d.dataset.tone = toneOf(id);
    d.title = name;
    d.setAttribute("aria-label", `Тема «${name}»`);
    d.onclick = () => set("theme", id);
    dots.append(d);
  }
  menu.replaceChildren(
    ...(s.fresh.ready ? [item("down", `Обновить до ${s.fresh.ready}`, "", () => send("update", { text: "go" })), el("hr")] : []),
    dots, el("hr"),
    item("plus", "Новая вкладка", "Ctrl T", () => send("new")),
    item("mask", "Вкладка инкогнито", "Ctrl Shift N", () => send("act", { text: "private" })),
    item("star", starred ? "Убрать из закладок" : "Добавить в закладки", "Ctrl D", () => send("act", { text: "bookmark" }), !page),
    ...(s.dark && page ? [item("moon", s.lit ? "Снова затемнять сайт" : "Не затемнять сайт", "", darkSite)] : []),
    item("list", "Все закладки", "", () => send("page", { text: "bookmarks" })),
    item("clock", "История", "Ctrl H", () => send("page", { text: "history" })),
    item("down", "Загрузки", "Ctrl J", () => send("act", { text: "downloads" })),
    taskItem(),
    zoomRow(page),
    el("hr"),
    item("gear", "Настройки", "Ctrl ,", () => send("page", { text: "settings" })),
  );
  menu.hidden = false;
  menu.removeAttribute("style");
  menuAt = null;
  $("more").focus();
  menuShown();
}

/** Значок расширения, а если его нет — первая буква названия */
function extIcon(e: Ext) {
  const box = siteIcon("", e.info.icon);
  if (!e.info.icon) { box.removeAttribute("style"); box.replaceChildren(e.name[0] ?? "?"); }
  return box;
}

const SHOP = "https://chromewebstore.google.com/category/extensions";
type Shop = { id: string; step: "get" | "load" | "have" } | null;
let shopStep = "";
/** Кнопка установки: появляется рядом с пазлом на странице расширения в магазине Chrome */
function drawShop(shop: Shop) {
  const b = $<HTMLButtonElement>("get"), step = shop?.step ?? "";
  if (step === shopStep) return;
  const was = shopStep, from = was ? b.offsetWidth : 0;
  shopStep = step;
  b.getAnimations().forEach((a) => a.cancel());
  if (!step) {
    const hide = () => { b.hidden = true; };
    if (!moving()) { hide(); return; }
    b.animate([{ width: `${from}px` }, { width: "0px", paddingInline: "0px", opacity: 0 }], { duration: 220, easing: EASE }).onfinish = hide;
    return;
  }
  b.hidden = false;
  b.className = step;
  b.disabled = step === "load";
  b.replaceChildren(el("span", "", { get: "Установить", load: "Скачиваю", have: "Установлено" }[step]));
  if (!moving()) return;
  play(b, [{ width: `${from}px`, ...(was ? {} : { paddingInline: "0px", opacity: 0 }) }, { width: `${b.offsetWidth}px` }], 300);
  play(b.firstElementChild!, [{ transform: "translateY(7px)", opacity: 0 }, {}], 240, 60);
}

function extHead(e: Ext) {
  const head = el("div", "offer"), name = el("span", "name");
  name.append(el("b", "cut", e.name), el("small", "", `Версия ${e.info.version}`));
  head.append(extIcon(e), name);
  return head;
}

/** На странице магазина нажали «Удалить» */
function removeMenu(id: string) {
  const e = shared?.extensions.find((e) => e.id === id);
  if (!e) return;
  popMenu($(shopStep ? "get" : "plugins"), [
    extHead(e),
    el("div", "say", "Удалить вместе с его настройками?"),
    el("hr"),
    item("stop", "Удалить", "", () => send("ext_remove", { text: id })),
    item("undo", "Оставить", "", () => {}),
  ]);
}

/** Скачанное расширение спрашивает согласия: видно, к чему оно получит доступ */
function offerMenu(o: { id: string; update: boolean; info: Ext["info"] }) {
  const e: Ext = { id: o.id, name: o.info.name || "Расширение", on: true, dir: "", store: true, info: o.info };
  const head = extHead(e), powers = o.info.powers ?? [];
  popMenu($(shopStep && !o.update ? "get" : "plugins"), [
    head,
    el("div", "say dim", powers.length ? "Сможет:" : "Особых прав не просит"),
    ...powers.map((p) => el("div", "say", p)),
    el("hr"),
    item("plus", o.update ? "Обновить" : "Установить", "", () => send("store_add", { text: o.id })),
    item("stop", "Не сейчас", "", () => {}),
  ]);
}

/** Открывает окно расширения с рамкой, как у меню */
function openExt(id: string) {
  send("ext_open", { text: id, edge: getComputedStyle($("menu")).borderTopColor });
}

/** Место всплывающего окна — под значком расширений; само окно со скруглением и рамкой рисует страница (bubble.js) */
let bubbleOpen = false;
function showBubble(w: number, h: number) {
  bubbleOpen = h > 0;
  if (!bubbleOpen) return;
  const r = $("plugins").getBoundingClientRect(), x = Math.round(Math.max(6, Math.min(r.right - w / 2, innerWidth - w - 8)));
  send("bubble_at", { x, y: Math.max(46, Math.round(r.bottom) + 6), w, h });
}

/** Открывает настройки сразу на нужном разделе */
function openSection(id: string) {
  if (!shown.startsWith("[")) { section = id; send("page", { text: "settings" }); }
  else if (section !== id) changeSection(() => { section = id; drawSettings(); });
}

/** Исключает открытый сайт из тёмного режима или возвращает обратно */
const darkSite = () => send("dark_site", { text: site(omni.active!.url), on: !shared!.lit, private: omni.active!.private });

function drawMoon() {
  const b = $("moon"), s = shared!, page = !!omni.active && !omni.active.inner, part = s.lit && page;
  b.classList.toggle("on", s.dark);
  b.classList.toggle("part", part);
  b.setAttribute("aria-pressed", String(s.dark));
  b.title = !s.dark ? "Тёмный режим сайтов" : part ? "Тёмный режим включён, но этот сайт не затемняется" : "Тёмный режим включён. Правый щелчок — настроить";
}
function moonMenu() {
  if (!shared) return;
  const page = !!omni.active && !omni.active.inner;
  popMenu($("moon"), [
    item("moon", page ? `${shared.lit ? "Снова затемнять" : "Не затемнять"} ${site(omni.active!.url)}` : "Не затемнять сайт", "", darkSite, !page || !shared.dark),
    el("hr"),
    item("gear", "Настройки тёмного режима", "", () => openSection("dark")),
  ]);
}

// ---- блокировщик рекламы

const adsSite = () => send("ads_site", { text: site(omni.active!.url), on: !shared!.ads.here, private: omni.active!.private });
const times = (n: number, [one, few, many]: string[]) => `${n} ${n % 10 === 1 && n % 100 !== 11 ? one : n % 10 > 1 && n % 10 < 5 && (n % 100 < 12 || n % 100 > 14) ? few : many}`;

/** Что блокировщик делает на открытой странице */
function adsSay() {
  const { ads, settings } = shared!, page = !!omni.active && !omni.active.inner;
  if (!settings.ads) return "Реклама не блокируется";
  if (!ads.ready) return ads.busy ? "Готовлю списки рекламы…" : "Списки рекламы не скачались";
  if (!page) return "Блокировщик рекламы включён";
  return ads.here ? "На этом сайте реклама разрешена" : ads.n ? `Заблокировано на странице: ${ads.n}` : "На этой странице блокировать нечего";
}
function drawShield() {
  const b = $("shield"), page = !!omni.active && !omni.active.inner;
  b.classList.toggle("off", !shared!.settings.ads || (page && shared!.ads.here));
  b.title = adsSay();
  const say = document.getElementById("adsay");
  if (say) say.textContent = adsSay();
  const cuts = document.getElementById("cutsay");
  if (cuts) { cuts.textContent = cutSay(); cuts.hidden = !cutSay(); }
}
/** Сколько в открытом ролике вставок спонсоров */
const cutSay = () => shared!.ads.cuts ? `Спонсорских вставок: ${shared!.ads.cuts}` : "";
function adsMenu() {
  if (!shared) return;
  const page = !!omni.active && !omni.active.inner, { ads, settings } = shared, say = el("div", "say", adsSay()), all = el("div", "extra");
  say.id = "adsay";
  const label = item("noads", "Блокировать рекламу", "", () => set("ads", !settings.ads));
  all.append(label, toggle("Блокировать рекламу", settings.ads, (v) => { set("ads", v); }));
  const cuts = el("div", "say dim", cutSay()), skip = el("div", "extra");
  cuts.id = "cutsay";
  cuts.hidden = !cutSay();
  skip.append(item("next", "Пропускать спонсоров", "", () => set("skips", !settings.skips)), toggle("Пропускать рекламу в роликах", settings.skips, (v) => { set("skips", v); }));
  skip.title = "Вставки спонсоров, о которых говорит сам автор ролика на YouTube";
  popMenu($("shield"), [
    say, cuts, el("hr"), all, skip,
    item("shield", page && ads.here ? "Снова блокировать на этом сайте" : "Разрешить на этом сайте", "", adsSite, !page || !settings.ads),
    el("hr"),
    item("gear", "Настройки рекламы", "", () => openSection("ads")),
  ]);
}
/** Меню под значком расширений: щелчок по названию открывает окно расширения, переключатель включает и выключает */
function extMenu(at: HTMLElement) {
  if (!shared) return;
  const list = shared.extensions.map((e) => {
    const page = e.info.popup || e.info.options, row = el("div", "extra");
    const b = item("puzzle", e.name, "", () => e.info.popup ? openExt(e.id) : send("ext_open", { text: e.id, options: true }), !e.on || !page) as HTMLButtonElement;
    b.firstElementChild!.replaceWith(extIcon(e));
    b.title = page ? e.info.about || e.name : "Работает само, своего окна у него нет";
    b.classList.toggle("quiet", e.on && !page);
    row.append(b, toggle(e.name, e.on, (v) => { b.disabled = !v || !page; b.classList.toggle("quiet", v && !page); send(v ? "ext_on" : "ext_off", { text: e.id }); }));
    return row;
  });
  popMenu(at, [
    ...(list.length ? list : [el("div", "empty", "Расширений пока нет")]),
    el("hr"),
    item("search", "Магазин Chrome", "", () => send("open", { text: SHOP, new: true })),
    item("plus", "Добавить из папки", "", () => send("ext_add")),
    item("gear", "Управление расширениями", "", () => openSection("ext")),
  ]);
}

// ---- элементы настроек

function line(title: string, about: string, ...side: HTMLElement[]): HTMLElement {
  const l = el("div", "line"), text = el("div"), right = el("div", "side");
  text.append(el("b", "", title));
  if (about) text.append(el("small", "", about));
  right.append(...side);
  l.append(text, right);
  return l;
}
function card(...lines: HTMLElement[]) { const c = el("div", "card"); c.append(...lines); return c; }
function button(text: string, run: () => void, cls = "") { const b = el("button", `btn ${cls}`, text); b.onclick = run; return b; }
function toggle(name: string, on: boolean, change: (on: boolean) => void) {
  const b = el("button", "switch");
  b.setAttribute("role", "switch");
  b.setAttribute("aria-label", name);
  b.setAttribute("aria-checked", String(on));
  b.onclick = () => { const next = b.getAttribute("aria-checked") !== "true"; b.setAttribute("aria-checked", String(next)); b.dataset.at = String(Date.now()); change(next); };
  return b;
}
/** Строка, которая нужна не всегда: раскрывается и сворачивается на месте */
function fold(l: HTMLElement, open: boolean) {
  const f = el("div", "fold"), box = el("div"), put = (on: boolean) => { f.classList.toggle("shut", !on); f.inert = !on; };
  box.append(l);
  f.append(box);
  put(open);
  return { f, put };
}
/** Меняет настройку, не перерисовывая страницу: элемент уже показывает новое значение и доигрывает движение */
function setHere(key: keyof Settings, value: unknown) {
  set(key, value);
  (shared!.settings as any)[key] = value;
  if (shown.startsWith("[")) shown = settingsKey();
}

/** Выбор из нескольких: подсветка переезжает к выбранному */
const choice = (key: keyof Settings, options: [string | number, string][], then = (_: string | number) => {}) => either(() => shared!.settings[key], options, (v) => { setHere(key, v); then(v); });
function either(now: () => unknown, options: [string | number, string][], then: (v: string | number) => void) {
  const s = el("div", "seg"), pill = el("i");
  const mark = (value: unknown) => s.querySelectorAll("button").forEach((b, i) => {
    const on = options[i][0] === value;
    b.classList.toggle("on", on);
    b.setAttribute("aria-pressed", String(on));
    if (on) Object.assign(pill.style, { left: `${b.offsetLeft}px`, top: `${b.offsetTop}px`, width: `${b.offsetWidth}px` });
  });
  s.append(pill);
  for (const [value, name] of options) {
    const b = el("button", "", name);
    b.onclick = () => { mark(value); then(value); };
    s.append(b);
  }
  // Место подсветки известно, только когда элемент на странице; оно меняется и вместе с шириной окна
  new ResizeObserver(() => mark(now())).observe(s);
  return s;
}

/** Ползунок в виде капсулы, как наш переключатель */
function slider(name: string, min: number, max: number, step: number, value: number, move: (v: number) => void, done: (v: number) => void, unit = "%") {
  const box = el("div", "slide"), fill = el("i"), text = el("output"), input = document.createElement("input"), all = el("div", "side");
  Object.assign(input, { type: "range", min: String(min), max: String(max), step: String(step), value: String(value) });
  input.setAttribute("aria-label", name);
  const show = () => { box.style.setProperty("--p", String((+input.value - min) / (max - min))); text.textContent = input.value + unit; };
  input.oninput = () => { show(); move(+input.value); };
  input.onchange = () => done(+input.value);
  show();
  box.append(fill, input);
  all.append(...(unit ? [text] : []), box);
  return all;
}

/** Цвет акцента: из темы, готовые и любой оттенок */
const accents: [string, string][] = [["#8b7cff", "Фиолетовый"], ["#4d9fff", "Синий"], ["#2fbf8f", "Зелёный"], ["#f6b73c", "Янтарный"], ["#ff7d5c", "Коралловый"], ["#ff6b9d", "Розовый"]];
const hueHex = (h: number) => "#" + [0, 8, 4].map((n) => {
  const k = (n + h / 30) % 12, v = .67 - .3 * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  return Math.round(v * 255).toString(16).padStart(2, "0");
}).join("");

function accentLines(s: Settings): HTMLElement[] {
  const row = el("div", "swatches");
  for (const [color, name] of [["", "Цвет из темы"], ...accents]) {
    const b = el("button") as HTMLButtonElement;
    b.value = color;
    b.title = name;
    b.setAttribute("aria-label", name);
    if (color) b.style.background = color; else { b.dataset.theme = s.theme; b.className = "own"; }
    b.onclick = () => set("accent", color);
    row.append(b);
  }
  const hue = slider("Свой оттенок", 0, 359, 1, 0, (h) => dress({ ...shared!.settings, accent: hueHex(h) }, true), (h) => set("accent", hueHex(h)), "");
  hue.querySelector(".slide")!.classList.add("hue");
  return [line("Цвет акцента", "Первый — из темы", row), line("Свой оттенок", "Любой другой цвет", hue)];
}

/** Кнопка с переспросом: удалить безвозвратно можно только вторым щелчком */
function risky(text: string, run: () => void) {
  const b = button(text, () => {
    const calmDown = () => morph(b, () => { b.className = "btn"; b.textContent = text; });
    if (b.classList.contains("sure")) { calmDown(); run(); return; }
    morph(b, () => { b.className = "btn sure"; b.textContent = "Точно удалить?"; });
    setTimeout(() => { if (b.classList.contains("sure")) calmDown(); }, 3500);
  });
  return b;
}

const sections: [string, string, string, (s: Shared) => HTMLElement[]][] = [
  ["look", "palette", "Оформление", ({ settings: s }) => {
    const glass = slider("Плотность стекла", 60, 100, 2, s.glass, (v) => dress({ ...shared!.settings, glass: v }, true), (v) => setHere("glass", v));
    const wall = slider("Яркость обоев", 20, 100, 5, s.wall, (v) => dress({ ...shared!.settings, wall: v }, true), (v) => setHere("wall", v));
    const bright = fold(line("Яркость обоев", "", wall), !["none", "glow"].includes(s.wallpaper));
    const beat = fold(line("Фон под музыку", "Пока играет песня, цветные пятна мягко дышат вместе с ней", toggle("Фон под музыку", s.beat, (v) => setHere("beat", v))), s.wallpaper !== "none");
    const sites = fold(line("Анимация сайтов", "Содержимое сайтов появляется по очереди, пока страница открывается", toggle("Анимация сайтов", s.sites, (v) => setHere("sites", v))), s.motion);
    return [el("h2", "", "Тёмные темы"), themePicks(themes.filter((t) => !t[2])), el("h2", "", "Светлые темы"), themePicks(themes.filter((t) => t[2]), 5), el("h2", "", "Свои цвета"), card(...accentLines(s), ...tuner(s)), el("h2", "", "Обои"), wallPicks((on) => { bright.put(on); beat.put(shared!.settings.wallpaper !== "none"); }), card(bright.f, beat.f), el("h2", "", "Детали"), card(
      ...(shared!.solid ? [] : [line("Плотность стекла", "Левее — сильнее просвечивает рабочий стол", glass)]),
      line("Анимация", "Вкладки, меню и страницы браузера", toggle("Анимация", s.motion, (v) => { setHere("motion", v); dress(shared!.settings, true); sites.put(v); })),
      sites.f,
      line("Оформление сайтов", "Для сайтов, у которых есть тёмная версия. Тёмный режим всегда просит тёмную", choice("pages", [["auto", "Как в Windows"], ["light", "Светлое"], ["dark", "Тёмное"]])),
    )];
  }],
  ["dark", "moon", "Тёмный режим", (g) => {
    const s = g.settings, tune = [
      line("Яркость", "", slider("Яркость", 50, 150, 5, s.dark_bright, () => {}, (v) => setHere("dark_bright", v))),
      line("Контраст", "", slider("Контраст", 50, 150, 5, s.dark_contrast, () => {}, (v) => setHere("dark_contrast", v))),
      line("Тёплые тона", "Глазам мягче вечером", slider("Тёплые тона", 0, 100, 5, s.dark_sepia, () => {}, (v) => setHere("dark_sepia", v))),
    ].map((l) => fold(l, s.dark !== "off"));
    return [
      card(line("Затемнять сайты", "Если у сайта есть своя тёмная тема, откроется она. Остальные Lumi перекрасит", choice("dark", [["off", "Выкл"], ["on", "Всегда"], ["auto", "Как в Windows"]], (v) => tune.forEach((t) => t.put(v !== "off")))), ...tune.map((t) => t.f)),
      el("h2", "", "Не затемнять"),
      g.bright.length
        ? card(...g.bright.map((h) => line(h, "", button("Убрать", () => send("dark_site", { text: h, on: false })))))
        : card(el("div", "empty", "Если сайт выглядит криво, открой его и щёлкни правой кнопкой по луне вверху")),
      card(el("div", "empty", "Перекраску делает Dark Reader — открытый проект с лицензией MIT, встроенный в Lumi. Отдельное расширение Dark Reader вместе с ним не нужно.")),
    ];
  }],
  ["ads", "noads", "Реклама", (g) => {
    const s = g.ads, age = s.age === null ? "Ещё не скачаны" : s.age < 1 ? "Обновлены только что" : s.age < 24 ? `Обновлены ${times(s.age, ["час", "часа", "часов"])} назад` : `Обновлены ${times(Math.floor(s.age / 24), ["день", "дня", "дней"])} назад`;
    const b = button(s.busy ? "Обновляю…" : "Обновить", () => send("ads_update"));
    (b as HTMLButtonElement).disabled = s.busy || !g.settings.ads;
    return [
      card(
        line("Блокировать рекламу", "Баннеры, ролики, рекламные окна и слежка. Открытые страницы изменятся после обновления", toggle("Блокировать рекламу", g.settings.ads, (v) => set("ads", v))),
        line("Останавливать лишние вкладки", "Те, что сайт открывает сам или подсовывает вместо того, по чему ты щёлкнул. Нужную можно открыть из сообщения внизу", toggle("Останавливать лишние вкладки", g.settings.guard, (v) => setHere("guard", v))),
        line("Убирать окна про cookies", "Просто прячет их. Lumi ничего не принимает за тебя", toggle("Убирать окна про cookies", g.settings.cookies, (v) => setHere("cookies", v))),
        line("Пропускать рекламу в роликах", "Место на YouTube, где автор рассказывает о спонсоре, перемотается само. Метки ставят зрители, поэтому есть они не везде", toggle("Пропускать рекламу в роликах", g.settings.skips, (v) => setHere("skips", v))),
        line("Списки рекламы", s.failed && !s.busy ? `${age}. В последний раз скачалось не всё` : `${age}. Обновляются сами раз в сутки`, b),
      ),
      el("h2", "", "Разрешена на сайтах"),
      s.free.length
        ? card(...s.free.map((h) => line(h, "", button("Убрать", () => send("ads_site", { text: h, on: false })))))
        : card(el("div", "empty", "Если сайт сломался или его хочется поддержать, открой его и щёлкни по щиту вверху")),
      card(el("div", "empty", "Списки: EasyList, EasyPrivacy, EasyList Cookie, RU AdList и uBlock Origin. Движок — adblock-rust из браузера Brave. Метки вставок в роликах: SponsorBlock, sponsor.ajay.app (CC BY-NC-SA 4.0).")),
    ];
  }],
  ["pass", "lock", "Пароли", passSettings],
  ["otp", "key", "Коды входа", codeSettings],
  ["general", "gear", "Основные", (g) => [card(
    line("Браузер по умолчанию", g.home ? "Ссылки из программ открывает Lumi" : "Чтобы ссылки из программ открывались здесь. Windows попросит подтвердить выбор", ...(g.home ? [svgSpan("check")] : [button("Выбрать Lumi", () => send("home"), "main")])),
    line("Поиск", "Куда уходят запросы из адресной строки", choice("engine", engines)),
    line("Открывать прошлые вкладки", "При запуске вернуть всё, что было открыто", toggle("Открывать прошлые вкладки", g.settings.restore, (v) => setHere("restore", v))),
    line("Видео в окошке", "Переключился на другую вкладку — видео играет дальше в углу экрана", toggle("Видео в окошке", g.settings.float, (v) => setHere("float", v))),
    line("Панель закладок", "Полоска под вкладками; появляется с первой закладкой", toggle("Панель закладок", g.settings.bar, (v) => setHere("bar", v))),
    line("Усыплять фоновые вкладки", "Освобождает память; вкладки со звуком не трогает", choice("sleep", [[5, "5 мин"], [15, "15 мин"], [60, "Час"], [0, "Никогда"]])),
    line("Папка загрузок", g.downloads, button("Изменить", () => send("downloads_dir"))),
  )]],
  ["ext", "puzzle", "Расширения", (g) => {
    const list = g.extensions.map((e) => {
      const l = line(e.name, [e.info.version && `Версия ${e.info.version}`, e.info.about].filter(Boolean).join(" · ") || e.dir,
        ...(e.on && e.info.popup ? [button("Открыть", () => openExt(e.id))] : []),
        ...(e.on && e.info.options ? [button("Параметры", () => send("ext_open", { text: e.id, options: true }))] : []),
        ...(e.store ? [button("Обновить", () => send("ext_update", { text: e.id }))] : []),
        risky("Удалить", () => send("ext_remove", { text: e.id })),
        toggle(e.name, e.on, (v) => send(v ? "ext_on" : "ext_off", { text: e.id })));
      l.prepend(extIcon(e));
      l.title = e.dir;
      return l;
    });
    return [
      list.length ? card(...list) : card(el("div", "empty", "Пока ничего не установлено")),
      el("h2", "", "Установка"),
      card(line("Магазин Chrome", "Открой страницу расширения — вверху появится кнопка «Установить»", button("Открыть магазин", () => send("open", { text: SHOP, new: true }), "main")), line("Добавить из папки", "Подходят расширения Chrome в распакованном виде: папка, где лежит manifest.json. Не удаляй её после установки", button("Выбрать папку", () => send("ext_add")))),
      card(el("div", "empty", "Работают не все расширения: боковых панелей и значков со счётчиком у движка нет. Сами они не обновляются — для этого есть кнопка «Обновить». Ставь только те, которым доверяешь: они видят страницы, которые ты открываешь.")),
    ];
  }],
  ["privacy", "shield", "Приватность", (g) => [card(
    line("Защита от слежки", "Блокирует известные трекеры. Строгая может ломать некоторые сайты", choice("tracking", [["none", "Выкл"], ["basic", "Базовая"], ["balanced", "Средняя"], ["strict", "Строгая"]])),
    line("Запоминать историю", "Нужна для подсказок в адресной строке", toggle("Запоминать историю", g.settings.history, (v) => setHere("history", v))),
  ), el("h2", "", "Доступ сайтов"), g.rights.length
    ? card(...g.rights.map((r) => { const l = line(site(r.from), `${r.say}: ${r.yes ? "разрешено" : "запрещено"}`, button("Забыть", () => send("right", { text: r.from, kind: r.kind }))); l.title = `${r.from} ${r.kind}`; return l; }))
    : card(el("div", "empty", "Здесь появятся сайты, которым ты разрешишь или запретишь камеру, уведомления и другое")),
  el("h2", "", "Очистка"), card(
    line("История", "Список посещённых страниц", risky("Удалить", () => send("clear", { text: "history" }))),
    line("Кэш", "Сохранённые картинки и файлы сайтов", button("Очистить", () => send("clear", { text: "cache" }))),
    line("Данные сайтов", "Cookie и хранилища. Вы выйдете из всех аккаунтов", risky("Удалить", () => send("clear", { text: "sites" }))),
  )]],
  ["keys", "keys", "Клавиши", () => [card(...([
    ["Новая вкладка", "Ctrl T"], ["Адресная строка", "Ctrl L"], ["Закрыть вкладку", "Ctrl W"], ["Вернуть закрытую", "Ctrl Shift T"], ["Вкладка инкогнито", "Ctrl Shift N"],
    ["Следующая вкладка", "Ctrl Tab"], ["Вкладка по номеру", "Ctrl 1…9"], ["Открыть набранное в новой вкладке", "Alt Enter"], ["Добавить закладку", "Ctrl D"], ["Все закладки", "Ctrl Shift O"], ["Панель закладок", "Ctrl Shift B"],
    ["История", "Ctrl H"], ["Диспетчер задач", "Shift Esc"], ["Поиск на странице", "Ctrl F"], ["Масштаб", "Ctrl + −"], ["Назад и вперёд", "Alt ← →"], ["Обновить", "Ctrl R"], ["Во весь экран", "F11"], ["Настройки", "Ctrl ,"],
    ["Код страницы", "F12"], ["Код элемента: выбрать мышью", "Ctrl Shift C"], ["Консоль", "Ctrl Shift J"],
  ] as [string, string][]).map(([name, key]) => line(name, "", el("kbd", "", key))))]],
  ["about", "info", "О браузере", (g) => [card(
    line(`Lumi ${g.version}`, "Rust и WebView2 — движок Chromium, который обновляется вместе с Windows", ...freshSide(g)),
    ...(g.fresh.on ? [line("Искать новые версии", "Lumi сам скачает обновление и предложит поставить", toggle("Искать новые версии", g.settings.update, (v) => setHere("update", v)))] : []),
    line("Знакомство", "Тема, фон и главное за минуту", button("Показать", () => send("page", { text: "hello" }))),
    line("Данные", "История, вкладки и настройки хранятся только на этом компьютере"),
  )]],
];

/** Всё, от чего зависит вид страницы настроек; тему и цвет отмечает markLook без перерисовки */
const settingsKey = () => JSON.stringify([section, { ...shared!.settings, theme: 0, accent: 0, tunes: 0 }, shared!.extensions, shared!.downloads, shared!.bright, { ...shared!.ads, n: 0, cuts: 0, here: false }, shared!.otp, shared!.otp_lock, shared!.otp_saved, shared!.passes, shared!.pass_never, shared!.rights, shared!.home, shared!.fresh]);

function drawSettings() {
  if (!shared) return;
  const key = settingsKey();
  if (shown === key) return;
  // Тот же раздел перерисовывается на месте, без прыжка к началу
  const again = shown.startsWith("[") && drawn === section;
  shown = key;
  drawn = section;
  const scroll = again ? $("inner").scrollTop : 0;
  const cards = () => [...$("inner").querySelectorAll<HTMLElement>(".card")], look = (c: HTMLElement) => snap(c, ".line, .empty", (e) => e.title || (e.querySelector("b") ?? e).textContent!);
  const before = again && moving() ? cards().map(look) : [];
  const nav = el("nav"), body = el("div"), sheet = el("div", "sheet");
  for (const [id, icon, name, draw] of sections) {
    const b = el("button", id === section ? "on" : "", name);
    b.prepend(svg(icon));
    b.onclick = () => { if (section !== id) changeSection(() => { section = id; drawSettings(); }); };
    nav.append(b);
    if (id === section) body.append(el("h1", "", name), ...draw(shared));
  }
  const pill = el("i");
  nav.prepend(pill);
  sheet.append(nav, body);
  $("inner").replaceChildren(sheet);
  $("inner").scrollTop = scroll;
  const mark = () => { const b = nav.querySelector<HTMLElement>(".on")!; Object.assign(pill.style, { left: `${b.offsetLeft}px`, top: `${b.offsetTop}px`, width: `${b.offsetWidth}px`, height: `${b.offsetHeight}px` }); };
  mark();
  new ResizeObserver(mark).observe(nav);
  markLook(shared.settings);
  const after = cards();
  if (before.length !== after.length) return;
  // Сначала все замеры, потом движение: иначе начатое сбило бы следующие замеры
  const now = after.map(look);
  after.forEach((c, i) => {
    settle(c, before[i], now[i]);
    // Переключатель, который только что нажали, доигрывает движение и на новой строке
    for (const s of now[i].spots) {
      const old = before[i].spots.find((o) => o.key === s.key)?.e.querySelector<HTMLElement>(".switch"), b = s.e.querySelector<HTMLElement>(".switch");
      if (!old || !b || Date.now() - +(old.dataset.at ?? 0) > 400) continue;
      const on = b.getAttribute("aria-checked")!;
      b.setAttribute("aria-checked", String(on !== "true"));
      getComputedStyle(b, "::after").transform;
      b.setAttribute("aria-checked", on);
    }
  });
}

// ---- история

function drawHistory() {
  if (shown === "history") return;
  shown = "history";
  visitsShown = false;
  const sheet = el("div", "sheet one"), q = document.createElement("input"), list = el("div");
  Object.assign(q, { id: "hq", type: "text", placeholder: "Найти в истории", spellcheck: false, autocomplete: "off" });
  q.setAttribute("aria-label", "Найти в истории");
  list.id = "visits";
  q.oninput = () => send("history", { n: ++asked, text: q.value });
  sheet.append(el("h1", "", "История"), q, list);
  $("inner").replaceChildren(sheet);
  q.oninput(new Event("input") as InputEvent);
}

function visits(m: { n: number; rows: (Site & { at: number })[] }) {
  if (m.n !== asked || shown !== "history") return;
  const list = $("visits"), day = (d: Date) => d.toLocaleDateString("ru", { weekday: "long", day: "numeric", month: "long" });
  const had = new Set([...list.querySelectorAll<HTMLElement>(".visit")].map((e) => e.dataset.key));
  list.replaceChildren();
  if (!m.rows.length) { list.append(el("div", "empty", $<HTMLInputElement>("hq").value ? "Ничего не нашлось" : "История пуста")); return; }
  const today = day(new Date()), yesterday = day(new Date(Date.now() - 864e5));
  let last = "", box: HTMLElement;
  const first = !visitsShown;
  visitsShown = true;
  for (const v of m.rows) {
    const at = new Date(v.at * 1000), d = day(at);
    if (d !== last) { last = d; list.append(el("h2", "", d === today ? "Сегодня" : d === yesterday ? "Вчера" : d), (box = el("div", "card"))); }
    const row = el("div", "visit");
    row.dataset.key = `${v.at} ${v.url}`;
    const a = el("a"), x = el("button", "x");
    a.tabIndex = 0;
    a.title = v.url;
    a.append(siteIcon(v.url), el("span", "name cut", v.title || pretty(v.url)), el("span", "hint cut", site(v.url)));
    a.onclick = () => send("open", { text: v.url, new: true });
    a.onkeydown = (e) => { if (e.key === "Enter") a.click(); };
    x.setAttribute("aria-label", "Удалить из истории");
    x.append(svg("stop"));
    x.onclick = () => { send("forget", { text: v.url }); rowLeaves(row, () => { const c = row.parentElement; row.remove(); if (c && !c.children.length) { c.previousElementSibling!.remove(); c.remove(); } }); };
    row.append(el("time", "", at.toLocaleTimeString("ru", { hour: "2-digit", minute: "2-digit" })), a, x);
    box!.append(row);
  }
  if (first && moving()) cascade(list.querySelectorAll("h2, .visit"), RISE, 360, 30, 80);
  else if (moving()) cascade([...list.querySelectorAll<HTMLElement>(".visit")].filter((e) => !had.has(e.dataset.key)), RISE, 260, 16);
}

let toastTimer = 0;
/** Подсказка внизу видна и поверх сайта: страница под ней вырезается */
function toastPlace() {
  const t = $("toast"), r = { w: t.offsetWidth, h: t.offsetHeight };
  if (!t.classList.contains("off")) hole("toast", { x: (innerWidth - r.w) / 2, y: innerHeight - 22 - r.h, ...r });
}
addEventListener("resize", toastPlace);
function notice(text: string, act?: [string, () => void], stay = 4000) {
  $("toast").textContent = text;
  const hide = () => {
    clearTimeout(toastTimer);
    hole("toast");
    // Над сайтом сначала сворачивается вырез
    toastTimer = window.setTimeout(() => $("toast").classList.add("off"), document.body.classList.contains("paged") ? 180 : 0);
  };
  if (act) $("toast").append(button(act[0], () => { act[1](); hide(); }));
  $("toast").classList.remove("off");
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(hide, stay);
  toastPlace();
  // История могла только что очиститься
  if (shown === "history") { shown = ""; drawHistory(); }
}

/** Показывает страницу браузера, если открыта она, а не сайт */
function drawInner(url: string) {
  const view = $("inner"), page = url.replace("violet:", "");
  view.hidden = !url;
  if (page === "settings") drawSettings();
  else if (page === "history") drawHistory();
  else if (page === "bookmarks") { if (shown !== "bookmarks") drawMarks(); }
  else if (page === "hello") drawHello();
  else shown = "";
  if (page !== "bookmarks") editing = "";
}
