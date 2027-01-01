/** «Стол»: страница отъезжает, и все вкладки лежат карточками на обоях. Снимок страницы подкладывается точно под неё,
 *  ядро убирает страницу за край окна, и дальше двигается уже снимок. Две страницы рядом — одна карточка из двух половин */
interface Card { key: number; ids: number[]; part: number; e: HTMLElement; x: number; y: number; turn: number }
interface Cam { x: number; y: number; s: number }

const desk = el("section"), plane = el("div", "field");
desk.id = "desk";
desk.hidden = true;
desk.append(plane);
document.body.append(desk);

/** Снимки вкладок лежат сжатыми и раскрываются, только пока открыт стол */
const shots = new Map<number, Blob>();
/** Где карточки лежат: поставленные рукой остаются на месте */
const laid = new Map<number, { x: number; y: number; own: boolean }>();
let cards: Card[] = [], home: Cam = { x: 0, y: 0, s: 1 }, cam: Cam = { x: 0, y: 0, s: 1 }, goal = cam;
/** off — закрыт, wait — снимаем страницу, ready — снимок под страницей, on — открыт, out — возвращаемся к странице */
let deskIs: "off" | "wait" | "ready" | "on" | "out" = "off";
let awaited = new Set<number>(), deskLate = 0, gliding = 0, topCard = 1;
/** Взгляд разгоняется и тормозит мягко: двигается сразу всё окно */
const RIDE = "cubic-bezier(.45,.02,.18,1)";
function ride(e: Element, frames: Keyframe[], duration: number): Animation {
  const a = e.animate(frames, { duration, easing: RIDE, fill: "both" });
  a.onfinish = () => a.cancel();
  return a;
}
const CARD_W = 320, GAP_X = 64, GAP_Y = 84, CAP = 40;

const room = () => { const y = pageTop(); return { y, w: innerWidth, h: innerHeight - y }; };
/** Над парой страниц остаётся место для полоски */
const cardH = () => { const r = room(); return CARD_W * r.h / r.w; };
const tabOf = (id: number) => omni.tabs.find((t) => t.id === id);

// ---- снимки

/** Уменьшенные снимки готовим заранее: раскрывать большие во время движения долго */
const small = new Map<number, { of: Blob; shot: Blob }>();
async function shrink(id: number, of: Blob) {
  if (shots.get(id) !== of) return;
  try {
    const pic = await createImageBitmap(of, { resizeWidth: 960, resizeQuality: "medium" }), c = new OffscreenCanvas(pic.width, pic.height);
    c.getContext("bitmaprenderer")!.transferFromImageBitmap(pic);
    const shot = await c.convertToBlob({ type: "image/jpeg", quality: .85 });
    if (shots.get(id) === of) small.set(id, { of, shot });
  } catch { /* раскроем большой */ }
}
function gotCard(m: { id: number; data: string }) {
  if (m.data) {
    const shot = new Blob([Uint8Array.from(atob(m.data.split(",")[1]), (c) => c.charCodeAt(0))], { type: "image/jpeg" });
    shots.set(m.id, shot);
    setTimeout(() => void shrink(m.id, shot), 900);
  }
  if (awaited.delete(m.id) && !awaited.size && deskIs === "wait") void openDesk();
}
/** Снимок нужной ширины; полный размер нужен только тем, кто сейчас на экране */
async function develop(box: HTMLElement, id: number, full: boolean) {
  const shot = shots.get(id);
  if (!shot) return;
  try {
    const less = small.get(id), pic = await (full ? createImageBitmap(shot) : less?.of === shot ? createImageBitmap(less.shot) : createImageBitmap(shot, { resizeWidth: 960, resizeQuality: "medium" })), c = document.createElement("canvas");
    [c.width, c.height] = [pic.width, pic.height];
    c.getContext("bitmaprenderer")!.transferFromImageBitmap(pic);
    box.append(c);
    if (!full && moving()) play(c, [{ opacity: 0 }, {}], 200);
  } catch { /* останется значок */ }
}

// ---- живые карточки: где звучит видео, там оно идёт и на столе

let liveIds = "", liveSoon = 0;
/** Кадры нужны, только когда стол открыт и уже никуда не едет */
function deskLive() {
  const ids = deskIs !== "on" || !moving() ? [] : cards.flatMap((c) => c.ids).filter((id) => { const t = tabOf(id); return t?.sound && sited(t); }).slice(0, 3), key = ids.join();
  if (key !== liveIds) { liveIds = key; send("desk", { text: "live", list: ids }); }
}
const liveAfter = (ms: number) => { clearTimeout(liveSoon); liveSoon = window.setTimeout(deskLive, ms); };
async function gotLive(m: { id: number; data: string; n: number }) {
  // Около тридцати кадров в секунду (движок шлёт по два сразу): больше карточке не нужно
  const from = performance.now(), half = deskIs === "on" ? plane.querySelector<HTMLElement>(`.half[data-id="${m.id}"]`) : null;
  try {
    if (!half) return;
    const pic = await createImageBitmap(new Blob([Uint8Array.from(atob(m.data), (c) => c.charCodeAt(0))], { type: "image/jpeg" }));
    let c = half.querySelector<HTMLCanvasElement>(":scope > canvas");
    if (!c) { c = document.createElement("canvas"); half.querySelector(".icon")!.after(c); }
    if (c.width !== pic.width || c.height !== pic.height) [c.width, c.height] = [pic.width, pic.height];
    c.getContext("bitmaprenderer")!.transferFromImageBitmap(pic);
  } catch { /* покажем следующий */ } finally { setTimeout(() => send("desk", { text: "seen", id: m.id, n: m.n }), Math.max(0, 60 - (performance.now() - from))); }
}

// ---- карточки

/** Размытый край рисуем один раз картинкой: в увеличенном столе тени CSS были бы размером с экран, и движок рисовал бы их заново на ходу */
const EDGE_OUT = 130;
function halo(kind: string, list: [color: string, blur: number, spread: number, down: number, alpha: number][]): HTMLCanvasElement {
  const k = .5, w = CARD_W, h = cardH(), c = el("canvas", kind) as unknown as HTMLCanvasElement, o = new OffscreenCanvas(Math.round((w + EDGE_OUT * 2) * k), Math.round((h + EDGE_OUT * 2) * k)), g = o.getContext("2d")!;
  for (const [color, blur, spread, down, alpha] of list) {
    g.globalAlpha = alpha;
    g.shadowColor = color; g.shadowBlur = blur * k; g.shadowOffsetX = 4000; g.shadowOffsetY = down * k;
    g.fillStyle = "#000";
    g.beginPath(); g.roundRect((EDGE_OUT - spread) * k - 4000, (EDGE_OUT - spread) * k, (w + spread * 2) * k, (h + spread * 2) * k, (10 + spread) * k); g.fill();
  }
  // Под самой карточкой пусто, как у обычной тени
  g.globalAlpha = 1; g.shadowColor = "transparent"; g.globalCompositeOperation = "destination-out";
  g.beginPath(); g.roundRect((EDGE_OUT + 1) * k, (EDGE_OUT + 1) * k, (w - 2) * k, (h - 2) * k, 10 * k); g.fill();
  [c.width, c.height] = [o.width, o.height];
  c.getContext("bitmaprenderer")!.transferFromImageBitmap(o.transferToImageBitmap());
  return c;
}
const shade = () => halo("shade", [["#000", 30, 0, 10, .38], ["#000", 6, 0, 2, .3]]);

const pairCards = (): { ids: number[]; part: number }[] => {
  const seen = new Set<number>(), list: { ids: number[]; part: number }[] = [];
  for (const t of omni.tabs) {
    if (seen.has(t.id)) continue;
    const p = pairOf(t.id), ids = p && tabOf(p[0]) && tabOf(p[1]) ? [p[0], p[1]] : [t.id];
    ids.forEach((i) => seen.add(i));
    list.push({ ids, part: p?.[2] ?? 1 });
  }
  return list;
};

/** Играющая карточка: внизу та же волна, что во вкладке, вокруг свет в такт, и музыку можно остановить прямо отсюда */
function tuneCard(c: Card) {
  let sounds = "";
  for (const h of c.e.querySelectorAll<HTMLElement>(".half")) {
    const t = tabOf(Number(h.dataset.id)), row = rows.get(Number(h.dataset.id));
    if (!t || !row) continue;
    let sea = h.querySelector<HTMLElement>(".sea"), b = h.querySelector<HTMLElement>(".halt");
    if (t.sound && !sea) { sea = el("div", "sea"); h.append(sea); }
    if (sea) { sea.dataset.tones = row.dataset.tones ?? ""; sea.dataset.loud = row.dataset.loud; soundOn(sea, t.sound); }
    if (t.sound) sounds ||= waveColors(row)[0];
    if (t.played && !b) {
      b = el("button", "halt");
      b.onclick = (e) => { e.stopPropagation(); play1(t.id, "toggle"); };
      h.append(b);
    }
    if (b) {
      const name = t.sound ? "pause" : "play";
      if (b.dataset.icon !== name) { b.dataset.icon = name; b.title = t.sound ? "Пауза" : "Играть"; b.setAttribute("aria-label", b.title); b.replaceChildren(svg(name)); }
      b.hidden = !t.played;
    }
  }
  c.e.classList.toggle("loud", !!sounds);
  const was = c.e.querySelector<HTMLCanvasElement>(".glow");
  if (sounds && was?.dataset.song !== sounds) {
    const glow = halo("glow", [[sounds, 30, 4, 0, 1], [sounds, 110, 26, 0, .55]]);
    glow.dataset.song = sounds;
    if (was) was.replaceWith(glow); else c.e.prepend(glow);
  }
}
let beatNow = 0;
/** Свет вокруг играющих карточек идёт за звуком */
function deskHears(bands: number[]) {
  if (deskIs !== "on" || !moving()) return;
  const want = bands.slice(0, 5).reduce((s, v) => s + v, 0) / 5;
  beatNow += (want - beatNow) * (want > beatNow ? .35 : .12);
  for (const c of cards) if (c.e.classList.contains("loud")) c.e.querySelector<HTMLElement>(".glow")?.style.setProperty("--beat", beatNow.toFixed(3));
}

function nameCard(c: Card) {
  tuneCard(c);
  const cap = c.e.querySelector<HTMLElement>(".cap")!, key = JSON.stringify(c.ids.map((id) => { const t = tabOf(id); return t && [t.title, t.url, t.icon]; }));
  if (cap.dataset.key === key) return;
  cap.dataset.key = key;
  cap.replaceChildren(...c.ids.map((id) => {
    const t = tabOf(id)!, name = el("span", "who");
    name.append(siteIcon(t.url, t.icon), el("span", "cut", t.title || pretty(t.url) || "Новая вкладка"));
    return name;
  }));
  c.e.querySelectorAll<HTMLElement>(".half").forEach((h, i) => { const t = tabOf(c.ids[i])!; h.querySelector(".icon")?.replaceWith(siteIcon(t.url, t.icon)); });
}

function makeCard(ids: number[], part: number, full: boolean): { card: Card; ready: Promise<unknown> } {
  const e = el("div", "photo"), pic = el("div", "pic"), cap = el("div", "cap"), x = el("button", "x");
  e.tabIndex = 0;
  const halves = ids.map((id, i) => {
    const h = el("div", "half"), t = tabOf(id)!;
    h.dataset.id = String(id);
    h.classList.toggle("bare", t.inner);
    // Доли те же, что у страниц на экране, вместе с зазором
    const gap = 8 / innerWidth * 100, left = (100 - gap) * part;
    if (ids.length > 1) Object.assign(h.style, i ? { left: `${left + gap}%`, width: `${100 - gap - left}%` } : { left: "0", width: `${left}%` });
    h.append(siteIcon(t.url, t.icon));
    pic.append(h);
    return h;
  });
  x.title = "Закрыть вкладку";
  x.setAttribute("aria-label", x.title);
  x.append(svg("stop"));
  e.append(shade(), pic, cap, x);
  const card: Card = { key: ids[0], ids, part, e, x: 0, y: 0, turn: ((ids[0] * 37) % 7 - 3) * .5 };
  x.onclick = (ev) => { ev.stopPropagation(); ids.forEach((id) => send("close", { id })); };
  e.oncontextmenu = (ev) => tabMenu(e, halfAt(card, ev));
  e.onauxclick = (ev) => { if (ev.button === 1) send("close", { id: halfAt(card, ev) }); };
  e.onkeydown = (ev) => { if (ev.key === "Enter" && ev.target === e) goTo(card, ids[0]); };
  nameCard(card);
  holdCard(card);
  return { card, ready: Promise.all(halves.map((h, i) => develop(h, ids[i], full))) };
}
const halfAt = (c: Card, ev: Event) => Number((ev.target as HTMLElement).closest<HTMLElement>(".half")?.dataset.id ?? c.ids[0]);

function putCard(c: Card) {
  Object.assign(c.e.style, { left: `${c.x}px`, top: `${c.y}px`, width: `${CARD_W}px`, height: `${cardH()}px`, rotate: `${c.turn}deg` });
}

/** Раскладывает карточки: пока их не трогали — ровными рядами, потом новые ложатся на свободные места */
function layCards() {
  for (const c of cards) { const at = tabOf(c.key)?.spot; if (at && !laid.has(c.key)) laid.set(c.key, { x: at[0], y: at[1], own: true }); }
  const h = cardH(), list = cards, all = list.length + 1, per = Math.ceil(Math.sqrt(all));
  const own = list.some((c) => laid.get(c.key)?.own);
  // Неполный последний ряд стоит по центру
  const full = Math.floor(all / per) * per, shift = (i: number) => (!own && i >= full ? (per - (all - full)) / 2 : 0);
  const slot = (i: number, key: number) => ({ x: (i % per + shift(i)) * (CARD_W + GAP_X) + (key * 53 % 21) - 10, y: Math.floor(i / per) * (h + GAP_Y) + (key * 31 % 21) - 10 });
  const taken: { x: number; y: number }[] = [];
  if (own) for (const c of list) { const at = laid.get(c.key); if (at) taken.push(at); }
  let n = 0;
  for (const c of list) {
    let at = own ? laid.get(c.key) : undefined;
    while (!at) {
      const s = slot(n++, c.key);
      if (own && taken.some((t) => Math.abs(t.x - s.x) < CARD_W && Math.abs(t.y - s.y) < h + CAP)) continue;
      at = { ...s, own: false };
      taken.push(at);
      laid.set(c.key, at);
    }
    [c.x, c.y] = [at.x, at.y];
    putCard(c);
  }
  do [plus.x, plus.y] = Object.values(slot(n++, 0)); while (cards.some((c) => Math.abs(c.x - plus.x) < CARD_W && Math.abs(c.y - plus.y) < h + CAP));
  putCard(plus);
  keepSpots();
}
/** Места переживают перезапуск, как только хоть одну карточку подвинули */
function keepSpots() {
  if (cards.some((c) => laid.get(c.key)?.own)) send("desk", { text: "spots", list: cards.map((c) => [c.key, Math.round(c.x), Math.round(c.y)]) });
}
/** Раскладывает всё заново ровными рядами */
function tidyDesk() {
  const was = new Map([...cards, plus].map((c) => [c, { left: c.e.style.left, top: c.e.style.top }]));
  send("desk", { text: "spots", list: cards.flatMap((c) => c.ids.map((id) => [id])) });
  omni.tabs.forEach((t) => { t.spot = null; });
  laid.clear();
  layCards();
  if (moving()) for (const [c, from] of was) play(c.e, [from, { left: c.e.style.left, top: c.e.style.top }], 420);
  home = goal = camAll();
  glide();
}

/** Пустая карточка: новая вкладка прямо со стола */
const plus: Card = { key: 0, ids: [], part: 1, e: el("div", "photo blank"), x: 0, y: 0, turn: 0 };
plus.e.append(svg("plus"));
plus.e.tabIndex = 0;
plus.e.title = "Новая вкладка";
plus.e.setAttribute("role", "button");
plus.e.onclick = () => {
  if (deskIs !== "on") return;
  deskIs = "out";
  const from = cam, to = camOn(plus), done = () => send("new");
  sinkWall();
  look(to);
  if (!moving()) { done(); return; }
  plus.e.animate([{}, { opacity: 0 }], { duration: 300, easing: RIDE, fill: "both" });
  ride(plane, [{ transform: camCss(from) }, { transform: camCss(to) }], 360).addEventListener("finish", done);
};
plus.e.onkeydown = (e) => { if (e.key === "Enter" && !query) plus.e.click(); };

// ---- взгляд на стол

const camCss = (c: Cam) => `translate(${c.x}px, ${c.y}px) scale(${c.s})`;
/** Карточка занимает ровно место страницы */
const camOn = (c: Card): Cam => { const s = innerWidth / CARD_W; return { s, x: -c.x * s, y: -c.y * s }; };
const camAll = () => camFor([...cards, plus]);
function camFor(cards: Card[], most = 1.5): Cam {
  const r = room(), h = cardH();
  const x0 = Math.min(...cards.map((c) => c.x)), x1 = Math.max(...cards.map((c) => c.x)) + CARD_W, y0 = Math.min(...cards.map((c) => c.y)), y1 = Math.max(...cards.map((c) => c.y)) + h + CAP;
  const s = Math.max(.2, Math.min(most, (r.w - 120) / (x1 - x0), (r.h - 80) / (y1 - y0)));
  return { s, x: (r.w - (x0 + x1) * s) / 2, y: (r.h - (y0 + y1) * s) / 2 };
}
/** Обои лежат глубже карточек: сдвигаются и приближаются слабее */
function wallCss(c: Cam): string {
  const r = room(), lag = (size: number, a: number, b: number) => Math.max(-.045, Math.min(.045, ((size / 2 - b) / home.s - (size / 2 - a) / c.s) * home.s * .14 / size)) * 100;
  return `translate(${lag(r.w, c.x, home.x).toFixed(3)}%, ${lag(r.h, c.y, home.y).toFixed(3)}%) scale(${Math.max(1.1, Math.min(1.3, 1.12 * (c.s / home.s) ** .18)).toFixed(4)})`;
}
function look(c: Cam) { cam = c; plane.style.transform = camCss(c); if (deskIs === "on" && moving()) $("wall").style.transform = wallCss(c); }
/** Возвращает обои на место */
function sinkWall() {
  const wall = $("wall"), from = wall.style.transform;
  if (!from) return;
  wall.style.transform = "";
  if (moving()) ride(wall, [{ transform: from }, { transform: "none" }], 400);
}
function glide() {
  if (gliding) return;
  const step = () => {
    gliding = 0;
    if (deskIs !== "on") return;
    const near = Math.abs(goal.x - cam.x) + Math.abs(goal.y - cam.y) < .5 && Math.abs(goal.s - cam.s) < .001, k = near || !moving() ? 1 : .24;
    look({ x: cam.x + (goal.x - cam.x) * k, y: cam.y + (goal.y - cam.y) * k, s: cam.s + (goal.s - cam.s) * k });
    if (k < 1) gliding = requestAnimationFrame(step);
  };
  gliding = requestAnimationFrame(step);
}
desk.addEventListener("wheel", (e) => {
  e.preventDefault();
  if (deskIs !== "on") return;
  closeMenu();
  const s = Math.max(.15, Math.min(2.2, goal.s * Math.exp(-e.deltaY * .0014))), y = e.clientY - room().y, k = s / goal.s;
  goal = { s, x: e.clientX - (e.clientX - goal.x) * k, y: y - (y - goal.y) * k };
  glide();
}, { passive: false });
desk.onpointerdown = (e) => {
  if (e.button || deskIs !== "on" || (e.target as HTMLElement).closest(".photo")) return;
  const from = { x: e.clientX - goal.x, y: e.clientY - goal.y };
  desk.setPointerCapture(e.pointerId);
  desk.classList.add("held");
  desk.onpointermove = (m) => { goal = { ...goal, x: m.clientX - from.x, y: m.clientY - from.y }; glide(); };
  desk.onpointerup = desk.onpointercancel = () => { desk.onpointermove = desk.onpointerup = desk.onpointercancel = null; desk.classList.remove("held"); };
};
// Двойной щелчок по пустому месту показывает всё
desk.ondblclick = (e) => { if (deskIs === "on" && !(e.target as HTMLElement).closest(".photo")) { goal = camAll(); glide(); } };

/** Карточку берут и кладут; брошенная на другую встаёт рядом с ней */
function holdCard(c: Card) {
  c.e.onpointerdown = (e) => {
    if (e.button || deskIs !== "on" || (e.target as HTMLElement).closest(".x, .halt")) return;
    const from = { x: e.clientX, y: e.clientY, cx: c.x, cy: c.y }, id = halfAt(c, e);
    let held = false, over: Card | null = null, swing = 0, last = e.clientX, sways = 0;
    // Взятая карточка отстаёт от руки, как лист бумаги
    const sway = () => { swing *= .9; c.e.style.transform = `rotate(${Math.max(-10, Math.min(10, swing)).toFixed(2)}deg)`; sways = requestAnimationFrame(sway); };
    c.e.setPointerCapture(e.pointerId);
    const end = () => {
      c.e.onpointermove = c.e.onpointerup = c.e.onpointercancel = null;
      cancelAnimationFrame(sways);
      c.e.style.transform = "";
      c.e.classList.remove("held");
      over?.e.classList.remove("under");
    };
    c.e.onpointermove = (m) => {
      const dx = m.clientX - from.x, dy = m.clientY - from.y;
      if (!held && Math.hypot(dx, dy) < 5) return;
      if (!held) { held = true; closeMenu(); c.e.classList.add("held"); c.e.style.zIndex = String(++topCard); if (moving()) sway(); }
      swing += (m.clientX - last) * .22;
      last = m.clientX;
      [c.x, c.y] = [from.cx + dx / cam.s, from.cy + dy / cam.s];
      putCard(c);
      const px = (m.clientX - cam.x) / cam.s, py = (m.clientY - room().y - cam.y) / cam.s, h = cardH();
      const now = c.ids.length > 1 || !sited(tabOf(c.ids[0])) ? null : cards.find((o) => o !== c && o.ids.length === 1 && sited(tabOf(o.ids[0])) && px > o.x + 40 && px < o.x + CARD_W - 40 && py > o.y + 25 && py < o.y + h - 25) ?? null;
      if (now !== over) { over?.e.classList.remove("under"); now?.e.classList.add("under"); over = now; }
    };
    c.e.onpointerup = () => {
      const to = over;
      end();
      if (!held) goTo(c, id);
      else if (to) join(to, c);
      else { laid.set(c.key, { x: c.x, y: c.y, own: true }); keepSpots(); }
    };
    c.e.onpointercancel = end;
  };
  // Под мышью карточка наклоняется к ней
  c.e.onmousemove = (e) => {
    if (deskIs !== "on" || e.buttons || !moving()) return;
    const r = c.e.getBoundingClientRect(), x = (e.clientX - r.left) / r.width - .5, y = (e.clientY - r.top) / r.height - .5;
    c.e.style.transform = `perspective(700px) rotateX(${(-y * 8).toFixed(2)}deg) rotateY(${(x * 10).toFixed(2)}deg)`;
  };
  c.e.onmouseleave = () => { if (!c.e.classList.contains("held")) c.e.style.transform = ""; };
}

// ---- поиск: на столе просто печатают

const hunt = el("div", "hunt off");
hunt.setAttribute("role", "status");
desk.append(hunt);
let query = "", found: { c: Card; id: number; at: number }[] = [], chosen = 0;
const EN = "qwertyuiop[]asdfghjkl;'zxcvbnm,.", RU = "йцукенгшщзхъфывапролджэячсмитьбю";
/** То же, набранное в другой раскладке */
const otherKeys = (s: string) => [...s].map((c) => { const e = EN.indexOf(c), r = RU.indexOf(c); return e >= 0 ? RU[e] : r >= 0 ? EN[r] : c; }).join("");
function fits(t: Tab, q: string): number {
  const name = t.title.toLowerCase(), at = pretty(t.url).toLowerCase(), words = q.split(" ").filter(Boolean);
  if (!words.length || !words.every((w) => name.includes(w) || at.includes(w))) return 0;
  return site(at).startsWith(words[0]) ? 4 : name.startsWith(words[0]) ? 3 : ` ${name}`.includes(` ${words[0]}`) ? 2 : 1;
}
function seekCards(q: string) {
  query = q;
  const low = q.toLowerCase(), best = (t?: Tab) => (t ? Math.max(fits(t, low), fits(t, otherKeys(low))) : 0);
  found = !q ? [] : cards.flatMap((c) => { const [id, at] = c.ids.map((id) => [id, best(tabOf(id))]).sort((a, b) => b[1] - a[1])[0]; return at ? [{ c, id, at }] : []; }).sort((a, b) => b.at - a.at);
  chosen = 0;
  hunt.classList.toggle("off", !q);
  if (q) hunt.replaceChildren(svg("search"), el("b", "cut", q), el("span", "", found.length ? "Enter — открыть" : "Enter — найти в интернете"));
  for (const c of [...cards, plus]) c.e.classList.toggle("dim", !!q && !found.some((f) => f.c === c));
  choose(0);
  goal = found.length ? camFor(found.map((f) => f.c), 1.7) : camAll();
  glide();
}
function choose(by: number) {
  if (found.length) chosen = (chosen + by + found.length) % found.length;
  cards.forEach((c) => c.e.classList.toggle("chosen", found[chosen]?.c === c));
}
document.addEventListener("keydown", (e) => {
  if (deskIs !== "on" || !$("menu").hidden || e.ctrlKey || e.altKey || e.metaKey || e.isComposing || (e.target as HTMLElement).matches?.("input, textarea")) return;
  if (e.key.length === 1 && (query || e.key !== " ")) seekCards((query + e.key).slice(0, 60));
  else if (e.key === "Backspace" && query) seekCards(query.slice(0, -1));
  else if (e.key === "Escape") { if (query) seekCards(""); else deskBack(); }
  else if (e.key === "Enter" && query) { const f = found[chosen]; if (f) goTo(f.c, f.id); else send("open", { text: query, new: true }); }
  else if (/^Arrow/.test(e.key) && found.length) choose(/Right|Down/.test(e.key) ? 1 : -1);
  else return;
  e.preventDefault();
  e.stopPropagation();
}, true);
desk.oncontextmenu = (e) => {
  if (deskIs !== "on" || (e.target as HTMLElement).closest(".photo")) return;
  popMenu(desk, [
    item("plus", "Новая вкладка", "", () => plus.e.click()),
    item("full", "Показать все карточки", "", () => { goal = camAll(); glide(); }),
    item("desk", "Разложить ровно", "", tidyDesk),
  ], e.clientX, Math.min(e.clientY, innerHeight - 130));
};

// ---- открыть и закрыть

function gotDesk(m: { go: string; ids?: number[] }) {
  if (m.go === "back") { const c = cards.find((c) => c.ids.includes(omni.active?.id ?? 0)); if (deskIs === "on" && c) goTo(c, omni.active!.id); return; }
  if (deskIs !== "off") return;
  closeMenu();
  deskIs = "wait";
  awaited = new Set(m.ids);
  clearTimeout(deskLate);
  // Занятая страница может не отдать снимок: открываемся с прежним
  deskLate = window.setTimeout(() => { if (deskIs === "wait") void openDesk(); }, awaited.size ? 450 : 0);
}

/** Карточки всех вкладок на своих местах; открытая — с большим снимком */
function spread(here: number, waits: Promise<unknown>[]): Card | undefined {
  plane.replaceChildren();
  cards = pairCards().map(({ ids, part }) => {
    const full = ids.includes(here), { card, ready } = makeCard(ids, part, full);
    if (full) waits.push(ready);
    return card;
  });
  topCard = 1;
  layCards();
  plus.e.getAnimations().forEach((a) => a.cancel());
  plus.e.classList.remove("dim");
  plane.append(...cards.map((c) => c.e), plus.e);
  desk.style.top = `${room().y}px`;
  return cards.find((c) => c.ids.includes(here));
}
/** Открытая карточка встаёт ровно под страницу */
function tuck(first?: Card) {
  if (first) { look(camOn(first)); first.e.style.zIndex = String(++topCard); first.e.classList.add("full"); } else look(camAll());
  desk.hidden = false;
  desk.classList.add("now");
}
/** Взгляд отъезжает от открытой карточки ко всему столу */
function pullBack(first: Card | undefined, from: Cam, to: Cam) {
  if (first) first.e.classList.remove("full");
  if (!moving()) return;
  ride(plane, [{ transform: camCss(from) }, { transform: camCss(to) }], 540);
  if (first) {
    ride(first.e, [{ rotate: "0deg" }, { rotate: `${first.turn}deg` }], 540);
    ride(first.e.querySelector(".pic")!, [{ borderRadius: "0px", ...(first.e.querySelector(".bare") ? { opacity: 0 } : {}) }, {}], 540);
  }
  cascade(cards.map((c) => c.e.querySelector(".cap")!), [{ opacity: 0 }, {}], 260, 20, 300);
}

/** Первое движение после запуска дёргалось: видеокарта готовила всё новое прямо на ходу.
 *  Поэтому один раз проезжаем стол заранее, пока его целиком закрывает открытая страница */
let practised = false, practiceSoon = 0, practiceEnd: (() => void) | null = null;
const covered = () => { const t = omni.active; return deskIs === "off" && !!t && sited(t) && !t.loading && !t.asleep && !pairOf(t.id) && $("menu").hidden && !document.hidden; };
function practise() {
  practiceSoon = 0;
  if (practised || !covered()) return;
  practised = true;
  const waits: Promise<unknown>[] = [], first = spread(omni.active!.id, waits);
  let over = false, sea: HTMLElement | null = null;
  const end = practiceEnd = () => {
    if (over) return;
    over = true;
    practiceEnd = null;
    if (sea) soundOn(sea, false);
    desk.inert = false;
    document.body.classList.remove("practise");
    if (deskIs === "off" || deskIs === "wait") { desk.hidden = true; cards = []; plane.replaceChildren(); }
  };
  if (!first) { end(); return; }
  desk.inert = true;
  first.e.prepend(halo("glow", [["#888", 30, 4, 0, 1]]));
  first.e.classList.add("loud");
  sea = el("div", "sea");
  first.e.querySelector(".half")!.append(sea);
  soundOn(sea, true);
  void Promise.all(waits).then(() => {
    if (over) return;
    if (!covered()) { end(); return; }
    tuck(first);
    soon(() => {
      if (over) return;
      document.body.classList.add("practise");
      desk.classList.remove("now");
      const from = cam, to = camAll();
      plane.style.transform = camCss(to);
      pullBack(first, from, to);
      setTimeout(end, 1000);
    });
  });
}

async function openDesk() {
  practiceEnd?.();
  practised = true;
  clearTimeout(deskLate);
  awaited.clear();
  deskIs = "ready";
  const here = omni.active?.id ?? 0, waits: Promise<unknown>[] = [];
  const first = spread(here, waits);
  query = ""; found = [];
  hunt.classList.add("off");
  await Promise.all(waits);
  tuck(first);
  const p = panel();
  if (p && moving()) leaveGhost(p, "under", parts);
  // Страницу уводим, только когда снимок под ней уже на экране
  soon(() => send("desk", { text: "on" }));
}

/** Ядро убрало страницу: отъезжаем от её снимка */
function deskState(s: State) {
  if (practiceEnd && !covered()) practiceEnd();
  if (!practised && moving() && !practiceSoon && covered()) practiceSoon = window.setTimeout(practise, 1500);
  if (deskIs === "ready" && s.desk) {
    deskIs = "on";
    desk.classList.remove("now");
    const first = cards.find((c) => c.ids.includes(omni.active?.id ?? 0)), from = cam;
    // Печатать можно сразу, даже если курсор оставался в поле или на кнопке
    (document.activeElement as HTMLElement | null)?.blur();
    home = goal = camAll();
    look(goal);
    if (moving()) ride($("wall"), [{ transform: "none" }, { transform: wallCss(goal) }], 540);
    pullBack(first, from, goal);
    liveIds = "";
    liveAfter(moving() ? 750 : 0);
    return;
  }
  if (deskIs !== "on") return;
  if (!s.desk) { deskIs = "out"; return; }
  // Вкладку закрыли, открыли или разделили прямо со стола
  const want = pairCards(), same = (c: Card, w: { ids: number[] }) => c.ids.join() === w.ids.join();
  for (const c of cards.filter((c) => !want.some((w) => same(c, w)))) {
    cards.splice(cards.indexOf(c), 1);
    c.e.inert = true;
    const gone = () => c.e.remove();
    if (moving()) c.e.animate([{}, { scale: .8, opacity: 0 }], { duration: 170, easing: "ease-in", fill: "both" }).onfinish = gone; else gone();
  }
  const fresh = want.filter((w) => !cards.some((c) => same(c, w))).map((w) => makeCard(w.ids, w.part, false).card);
  if (fresh.length) {
    cards.push(...fresh);
    for (const c of cards) if (!fresh.includes(c)) laid.set(c.key, { x: c.x, y: c.y, own: true });
    layCards();
    plane.append(...fresh.map((c) => c.e));
    if (moving()) cascade(fresh.map((c) => c.e), [{ scale: .85, opacity: 0 }, {}], 300);
  }
  cards.forEach(nameCard);
  if (!plane.getAnimations().length) liveAfter(150);
  if (query) { found = found.filter((f) => cards.includes(f.c)); choose(0); }
}

/** Приближаемся к карточке, пока она не станет страницей */
function goTo(c: Card, id: number) {
  if (deskIs !== "on") return;
  closeMenu();
  deskIs = "out";
  sinkWall();
  c.e.style.transform = "";
  c.e.classList.remove("chosen");
  hunt.classList.add("off");
  const done = () => send("desk", { text: "off", id }), from = cam, to = camOn(c);
  c.e.style.zIndex = String(++topCard);
  c.e.classList.add("full");
  look(to);
  c.e.style.rotate = "0deg";
  if (!moving()) { done(); return; }
  ride(c.e, [{ rotate: `${c.turn}deg` }, { rotate: "0deg" }], 400);
  const pic = c.e.querySelector(".pic")!, bare = !!c.e.querySelector(".bare");
  pic.animate([{ borderRadius: "10px", opacity: 1 }, { borderRadius: "0px", opacity: bare ? 0 : 1 }], { duration: 400, easing: RIDE, fill: "both" });
  ride(plane, [{ transform: camCss(from) }, { transform: camCss(to) }], 400).addEventListener("finish", done);
}

/** Вторая карточка ложится справа от первой, и обе становятся страницами рядом */
function join(left: Card, right: Card) {
  deskIs = "out";
  sinkWall();
  const r = room(), gap = 8, w = (r.w - gap) / 2;
  const done = () => send("pair", { id: right.key, text: "right", with: left.key });
  [left, right].forEach((c, i) => {
    c.e.style.zIndex = String(++topCard);
    c.e.classList.add("full");
    const at = (x: number, y: number, w: number, h: number) => ({ left: `${(x - cam.x) / cam.s}px`, top: `${(y - cam.y) / cam.s}px`, width: `${w / cam.s}px`, height: `${h / cam.s}px`, rotate: "0deg" });
    const from = { left: c.e.style.left, top: c.e.style.top, width: c.e.style.width, height: c.e.style.height, rotate: c.e.style.rotate }, to = at(i ? w + gap : 0, 3, w, r.h - 3);
    Object.assign(c.e.style, to);
    if (moving()) play(c.e, [from, to], 420);
  });
  setTimeout(done, moving() ? 420 : 0);
}

/** Страница уже на своём месте над столом */
function deskGone() {
  if (desk.hidden || deskIs === "wait" || deskIs === "ready") return;
  deskIs = "off";
  sinkWall();
  const end = () => { desk.hidden = true; cards = []; plane.replaceChildren(); for (const id of [...shots.keys()]) if (!tabOf(id)) { shots.delete(id); small.delete(id); laid.delete(id); } };
  const p = panel();
  document.body.classList.remove("desk");
  if (p && moving()) {
    cascade(parts(p));
    plane.animate([{}, { opacity: 0 }], { duration: 160, easing: "ease-in", fill: "both" }).onfinish = (e) => { end(); (e.target as Animation).cancel(); };
  } else end();
}

const deskBack = () => { if (deskIs === "on") gotDesk({ go: "back" }); };
addEventListener("resize", () => { if (deskIs === "on") { desk.style.top = `${room().y}px`; [...cards, plus].forEach(putCard); home = goal = camAll(); look(goal); } });
$("table").onclick = () => send("desk", { text: "toggle" });
// Сейчас, возможно, уйдут на другую вкладку: снимок этой пригодится столу
$("strip").addEventListener("pointerenter", () => send("desk", { text: "snap" }));
