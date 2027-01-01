/** Анимация «Каскад»: элементы появляются по очереди. Содержимое сайтов так же проявляет site.js. */
// Пустой кадр {} — обычный вид элемента: бледные и недоступные не вспыхивают до полной яркости
const EASE = "cubic-bezier(.16,.84,.24,1)", RISE = [{ transform: "translateY(22px)", opacity: 0 }, {}];
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const moving = () => !!shared?.settings.motion && !calm.matches;

/** Проигрывает и возвращает элемент к обычным стилям */
function play(e: Element, frames: Keyframe[], duration: number, delay = 0): Animation {
  const a = e.animate(frames, { duration, delay, easing: EASE, fill: "both" });
  a.onfinish = () => a.cancel();
  return a;
}
const cascade = (list: Iterable<Element>, frames = RISE, duration = 420, step = 38, from = 0) =>
  [...list].forEach((e, i) => play(e, frames, duration, from + Math.min(i, 14) * step));

/** Обратный каскад: с последнего к первому, вниз и быстрее появления. Возвращает анимации, они остаются на последнем кадре */
const FALL = [{}, { transform: "translateY(22px)", opacity: 0 }], GONE = 180;
function cascadeOut(list: Iterable<Element>, frames: Keyframe[] = FALL): Animation[] {
  const all = [...list].filter((e) => { const r = e.getBoundingClientRect(); return r.bottom > 0 && r.top < innerHeight; }).reverse();
  const step = Math.min(16, 70 / all.length);
  return all.map((e, i) => e.animate(frames, { duration: 110, delay: i * step, easing: "ease-in", fill: "both" }));
}

/** Копия уходящего содержимого: доигрывает и исчезает, не мешая новому */
function leaveGhost(e: HTMLElement, cls: string, parts: (g: HTMLElement) => Iterable<Element>, frames?: Keyframe[], life = GONE): HTMLElement {
  const g = e.cloneNode(true) as HTMLElement;
  g.hidden = false;
  g.inert = true;
  g.classList.add("ghost", cls);
  // Место запоминаем сейчас: у новой страницы верх может быть ниже из-за панели закладок
  if (cls === "under") g.style.top = `${e.getBoundingClientRect().top}px`;
  document.body.append(g);
  g.scrollTop = e.scrollTop;
  cascadeOut(parts(g), frames);
  setTimeout(() => g.remove(), life);
  return g;
}

// ---- вкладки

/** Вкладки без тех, что доигрывают закрытие */
const liveTabs = () => [...$("tabs").children].filter((e) => !e.classList.contains("gone"));

function tabEnters(row: HTMLElement) {
  if (!moving() || !pageKey) return;
  const min = row.classList.contains("on") ? "76px" : "32px";
  play(row, [{ flexBasis: "0px", minWidth: "0px", paddingInline: "0px" }, { flexBasis: "168px", minWidth: min, paddingInline: "8px" }], 300)
    .finished.then(() => { if (row.classList.contains("on")) row.scrollIntoView({ block: "nearest", inline: "nearest" }); }, () => {});
  cascade([...row.children].slice(0, 2), [{ transform: "translateY(12px)", opacity: 0 }, {}], 300, 70, 90);
}

function tabLeaves(row: HTMLElement) {
  if (!moving()) { row.remove(); return; }
  row.classList.add("gone");
  row.inert = true;
  // Как появлялась, только наоборот: сначала уходит содержимое, затем сжимается место
  cascadeOut([...row.children].slice(0, 2), [{}, { transform: "translateY(12px)", opacity: 0 }]);
  row.animate([{ flexBasis: `${row.offsetWidth}px`, minWidth: "0px" }, { flexBasis: "0px", minWidth: "0px", paddingInline: "0px", marginRight: "-2px" }], { duration: 220, delay: 60, easing: EASE, fill: "both" })
    .onfinish = () => row.remove();
}

// ---- стартовый экран, настройки, история

let pageKey = "", waiting = 0;
const keyOf = (t: Tab | null) => !t || t.blank ? `${t?.id}:start` : t.inner ? `${t.id}:${t.url}` : "site";
const panel = () => ["start", "inner"].map((id) => $(id)).find((e) => !e.hidden);

const parts = (p: HTMLElement): Element[] => p.id === "start"
  ? [...p.children].flatMap((e) => (e.id === "sites" ? [...e.children] : [e]))
  : [...p.querySelectorAll("nav button, h1, h2, .head .btn, #hq, .step, .theme, .card")];

/** Закрываемая вкладка: её содержимое уходит на месте, ядро закроет её следом */
let left: Animation[] = [];
function pageCloses() {
  const p = panel();
  if (p && moving() && !left.length) left = cascadeOut(parts(p));
}

/** Окно закрывается */
function windowCloses() {
  const p = panel();
  if (moving()) cascadeOut([...document.querySelectorAll(".island"), ...(p && !left.length ? parts(p) : [])]);
}

/** Вызывается до перерисовки; возвращает, сменится ли содержимое окна */
function beforePage(next: Tab | null): boolean {
  if (!pageKey || keyOf(next) === pageKey) return false;
  document.querySelectorAll(".ghost.under").forEach((g) => g.remove());
  const old = panel();
  waiting = 0;
  if (old && moving() && !left.length) { leaveGhost(old, "under", parts); waiting = 100; }
  left.forEach((a) => a.cancel());
  left = [];
  return true;
}

function afterPage(now: Tab | null, changed: boolean) {
  pageKey = keyOf(now);
  const p = panel();
  // Прежняя страница растворится, когда эта уже нарисована под ней
  if (changed && p) soon(() => send("drawn"));
  if (!changed || !p || !moving()) return;
  // Новое начинает появляться, когда прежнее уже почти ушло
  cascade(parts(p), RISE, 420, 38, waiting);
}

/** Смена раздела настроек: прежний уходит обратным каскадом, меню слева остаётся, подсветка в нём переезжает */
function changeSection(draw: () => void) {
  const inner = $("inner"), body = (g: Element) => g.querySelectorAll("h1, h2, .theme, .card");
  document.querySelectorAll(".ghost.under").forEach((g) => g.remove());
  if (!moving()) { draw(); return; }
  const place = () => { const i = inner.querySelector<HTMLElement>("nav i")!; return { left: i.style.left, top: i.style.top, width: i.style.width }; };
  const before = place();
  leaveGhost(inner, "under", body).querySelector("nav")!.style.visibility = "hidden";
  draw();
  play(inner.querySelector("nav i")!, [before, place()], 340);
  cascade(body(inner), RISE, 360, 34, 100);
}

// ---- перестановки: что-то добавилось, исчезло или сдвинулось

interface Spot { e: HTMLElement; key: string; x: number; y: number; w: number }
interface Snap { high: number; spots: Spot[] }

/** Запоминает места элементов внутри блока (блок должен иметь position) */
const snap = (box: HTMLElement, sel: string, key: (e: HTMLElement) => string): Snap => ({
  high: box.offsetHeight,
  spots: [...box.querySelectorAll<HTMLElement>(sel)].map((e) => ({ e, key: key(e), x: e.offsetLeft, y: e.offsetTop, w: e.offsetWidth })),
});

/** Оставшиеся плавно переезжают, новые поднимаются по очереди, лишние опускаются и тают */
function settle(box: HTMLElement, old: Snap, now: Snap) {
  if (!moving()) return;
  const was = new Map(old.spots.map((s) => [s.key, s])), fresh: Element[] = [];
  for (const s of now.spots) {
    const o = was.get(s.key);
    was.delete(s.key);
    if (!o) fresh.push(s.e);
    else if (o.x !== s.x || o.y !== s.y) play(s.e, [{ transform: `translate(${o.x - s.x}px, ${o.y - s.y}px)` }, { transform: "none" }], 360);
  }
  cascade(fresh, RISE, 360, 34, 60);
  const gone = [...was.values()].map((o) => {
    const g = o.e.cloneNode(true) as HTMLElement;
    g.inert = true;
    Object.assign(g.style, { position: "absolute", left: `${o.x}px`, top: `${o.y}px`, width: `${o.w}px` });
    if (g.matches(".line")) g.style.border = "0";
    box.append(g);
    return g;
  });
  if (gone.length) { cascadeOut(gone); setTimeout(() => gone.forEach((g) => g.remove()), GONE); }
  if (old.high !== now.high) play(box, [{ height: `${old.high}px`, overflow: "clip" }, { height: `${now.high}px`, overflow: "clip" }], 360);
}

/** Стартовый экран стоит по центру: когда строка появилась или ушла, остальное плавно съезжает на новое место */
function slideStart(): () => void {
  const list = [...$("start").children] as HTMLElement[], again = $("again");
  const was = list.map((e) => (e.hidden ? null : e.getBoundingClientRect()));
  const ghost = again.hidden || !moving() ? null : (again.cloneNode(true) as HTMLElement);
  return () => {
    if (!moving() || !pageKey) return;
    list.forEach((e, i) => {
      const o = was[i];
      if (e.hidden) {
        if (!o || !ghost || e !== again) return;
        ghost.inert = true;
        Object.assign(ghost.style, { position: "fixed", margin: "0", left: `${o.left}px`, top: `${o.top}px`, width: `${o.width}px` });
        document.body.append(ghost);
        cascadeOut([ghost]);
        setTimeout(() => ghost.remove(), GONE);
      } else if (!o) play(e, RISE, 360, 60);
      else {
        const y = o.top - e.getBoundingClientRect().top;
        if (Math.abs(y) > .5) play(e, [{ transform: `translateY(${y}px)` }, { transform: "none" }], 360);
      }
    });
  };
}

/** Меняет содержимое кнопки, и её ширина плавно подстраивается */
function morph(b: HTMLElement, change: () => void) {
  const from = b.offsetWidth;
  change();
  if (moving() && b.isConnected && b.offsetWidth !== from) play(b, [{ width: `${from}px`, overflow: "clip" }, { width: `${b.offsetWidth}px`, overflow: "clip" }], 300);
}

/** Значок или подпись сменились: новое коротко поднимается на место */
function swapIn(e: Element) {
  if (moving() && pageKey) play(e, [{ transform: "translateY(7px)", opacity: 0 }, {}], 240);
}

// ---- меню и подсказки

/** Выполняет, когда нарисованное сейчас уже дошло до экрана. Сам по себе requestAnimationFrame опережает экран: тяжёлая страница
 *  ещё красится, а он уже сработал. Но если менять что-то в каждом кадре, следующий ждёт, пока покажут предыдущий */
function soon(run: () => void, frames = 4) {
  const dot = el("i", "beat");
  document.body.append(dot);
  const step = (n: number) => requestAnimationFrame(() => {
    if (!n) { dot.remove(); run(); return; }
    dot.style.transform = `translateX(${n}px)`;
    step(n - 1);
  });
  step(frames);
}

type Pop = "menu" | "drop" | "toast" | "talk" | "left" | "right";
const holes = new Map<Pop, { x: number; y: number; w: number; h: number }>();
/** Место окошка поверх сайта: страница под ним вырезается. Растёт вырез только после того, как окошко нарисовано */
function hole(key: Pop, r?: { x: number; y: number; w: number; h: number }) {
  const old = holes.get(key);
  if (!r) { if (holes.delete(key)) send("hole", { text: key, h: 0 }); return; }
  holes.set(key, r);
  const put = () => { if (holes.get(key) === r) send("hole", { text: key, ...r }); };
  if (old && r.h <= old.h && r.w <= old.w) put(); else soon(put);
}

/** Окошко видно только сквозь вырез: разворачивает и сворачивает его вырез, а само оно стоит непрозрачным */
const throughHole = () => document.body.classList.contains("paged") && $("bar").classList.contains("off");
const SHUT = "inset(0 0 100% 0 round 16px)", OPEN = "inset(0 0 0 0 round 16px)";

function menuEnters() {
  if (!moving()) return;
  if (!throughHole()) play($("menu"), [{ clipPath: SHUT }, { clipPath: OPEN }], 170);
  cascade($("menu").querySelectorAll(".dot, .offer, .say, .row, .extra .switch, .tiny"), [{ transform: playerBox() ? "translateY(-12px)" : "translateX(18px)", opacity: 0 }, {}], 260, 22, throughHole() ? 30 : 0);
}

/** Прячет меню или подсказки. Сначала сворачивается вырез в странице, потом исчезает само окошко */
function popLeaves(id: "menu" | "drop" | "talk") {
  const e = $(id);
  if (moving()) {
    const side = playerBox() && id === "menu" ? "translateY(-12px)" : id !== "drop" ? "translateX(18px)" : "translateY(-6px)";
    const g = leaveGhost(e, "over", (g) => g.querySelectorAll(".dot, .offer, .say, .row, .extra .switch, .tiny, .part, hr"), [{}, { transform: side, opacity: 0 }], 240);
    if (!throughHole()) g.animate([{ clipPath: OPEN }, { clipPath: SHUT }], { duration: 130, delay: document.body.classList.contains("paged") ? 60 : 30, easing: "ease-in", fill: "both" });
  }
  e.hidden = true;
  hole(id);
}

/** Строка истории удалена: уходит, и список смыкается */
function rowLeaves(row: HTMLElement, done: () => void) {
  if (!moving()) { done(); return; }
  row.inert = true;
  row.style.overflow = "hidden";
  row.animate(FALL, { duration: 110, easing: "ease-in", fill: "both" });
  row.animate([{ height: `${row.offsetHeight}px` }, { height: "0px" }], { duration: 160, delay: 70, easing: EASE, fill: "both" }).onfinish = done;
}

function dropEnters() {
  if (moving() && !throughHole()) play($("drop"), [{ clipPath: SHUT }, { clipPath: OPEN }], 170);
}
