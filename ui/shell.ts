interface State {
  tabs: Tab[]; active: number | null; back: boolean; forward: boolean;
  maximized: boolean; top: (Site & { icon: string })[]; tiles: string[]; closed: (Site & { icon: string })[]; bar: boolean; reopen: boolean; starred: boolean; shop: Shop;
  pairs: [left: number, right: number, part: number][]; beside: number | null; desk: boolean;
}
let state: State | null = null;

const rows = new Map<number, HTMLElement>();
let dragged = 0;
let loading = false;
let starred = false;

// ---- значок сайта рядом с адресом копирует ссылку
let linked = 0, linkShown = "";
function drawLink(tab: Tab | null | undefined, switched: boolean) {
  const b = $("link"), page = !!tab && !tab.inner;
  if (switched && linked) { clearTimeout(linked); linked = 0; $("where").classList.remove("said"); }
  b.classList.toggle("off", !page);
  b.inert = !page;
  // Уходя, кнопка сворачивается с прежним значком
  const key = linked ? "ok" : page ? tab.icon || tab.url.split("/")[2] : linkShown;
  if (key === linkShown) return;
  const first = !linkShown;
  linkShown = key;
  b.replaceChildren(linked ? svg("check") : siteIcon(tab!.url, tab!.icon));
  if (!first) swapIn(b.firstElementChild!);
}
function linkCopied() {
  const where = $("where"), put = (text: string) => { where.textContent = text; where.classList.toggle("said", !!linked); swapIn(where); drawLink(omni.active, false); };
  clearTimeout(linked);
  linked = window.setTimeout(() => { linked = 0; if (omni.active && !omni.active.inner) put(site(omni.active.url)); }, 1600);
  put("Скопировано");
}

function makeRow(id: number): HTMLElement {
  const row = el("div", "tab");
  row.tabIndex = 0;
  row.draggable = true;
  const x = el("button", "x");
  x.setAttribute("aria-label", "Закрыть вкладку");
  x.append(svg("stop"));
  x.onclick = (e) => { e.stopPropagation(); send("close", { id }); };
  const mute = el("button", "mute");
  mute.title = "Включить звук";
  mute.setAttribute("aria-label", "Включить звук");
  mute.append(svg("mute"));
  mute.onclick = (e) => { e.stopPropagation(); send("tab", { id, text: "mute" }); };
  const mask = el("span", "mask");
  mask.append(svg("mask"));
  row.append(el("span", "icon"), el("span", "cut"), x, mute, mask);
  row.oncontextmenu = () => tabMenu(row, id);
  row.onclick = () => send("select", { id });
  row.onkeydown = (e) => { if (e.key === "Enter" && e.target === row) send("select", { id }); };
  row.onmousedown = (e) => { if (e.button === 1) e.preventDefault(); };
  row.onauxclick = (e) => { if (e.button === 1) send("close", { id }); };
  row.ondragstart = () => { dragged = id; };
  row.ondragover = () => row.classList.toggle("over", dragged !== id);
  row.ondragleave = () => row.classList.remove("over");
  row.ondragend = () => { dragged = 0; offerSides(false); };
  row.ondrop = () => {
    row.classList.remove("over");
    if (!dragged || dragged === id) return;
    const list = liveTabs();
    const from = list.indexOf(rows.get(dragged)!), to = list.indexOf(row);
    send("move", { id: dragged, to: from < to ? to - 1 : to });
  };
  playerOn(row, id);
  return row;
}

let reopen = false;

/** Меню вкладки по правому щелчку */
function tabMenu(row: HTMLElement, id: number) {
  const at = omni.tabs.findIndex((t) => t.id === id), t = omni.tabs[at];
  if (!t) return;
  const act = (text: string) => () => send("tab", { id, text }), loose = (list: Tab[]) => list.some((o) => o.id !== id && !o.pinned);
  const saved = marks.some((m) => m.url === t.url);
  popMenu(row, [
    item("plus", "Новая вкладка справа", "", act("right")),
    el("hr"),
    ...(pairOf(id)
      ? [...(state!.beside === id || (state!.beside !== null && state!.active === id) ? [item("swap", "Поменять местами", "", () => send("pair", { id, text: pairOf(id)![0] === id ? "right" : "left" }))] : []), item("full", "Развести вкладки", "", () => send("unpair", { id }))]
      : []),
    item("split", "Параллельный просмотр", "", () => pairMenu(id), !sited(t)),
    item("reload", "Обновить", "", act("reload"), t.inner),
    item("copy", "Дублировать", "", act("duplicate"), t.inner),
    item("pin", t.pinned ? "Открепить" : "Закрепить", "", act("pin"), t.inner || t.private),
    item(t.muted ? "sound" : "mute", t.muted ? "Включить звук" : "Выключить звук", "", act("mute"), t.inner),
    item("star", saved ? "Убрать из закладок" : "Добавить в закладки", "", act("mark"), t.inner),
    el("hr"),
    item("stop", "Закрыть", "", () => send("close", { id })),
    item("stop", "Закрыть другие вкладки", "", act("others"), !loose(omni.tabs)),
    item("stop", "Закрыть вкладки справа", "", act("after"), !loose(omni.tabs.slice(at + 1))),
    item("undo", "Вернуть закрытую вкладку", "Ctrl Shift T", () => send("act", { text: "reopen" }), !reopen),
  ]);
}

function render(s: State & Shared) {
  shared = s;
  state = s;
  reopen = s.reopen;
  dress(s.settings);
  const list = $("tabs"), next = s.tabs.find((t) => t.id === s.active) ?? null;
  const changed = beforePage(next);
  // Закрываемая вкладка уходит из полосы сразу, а её содержимое ещё доигрывает
  const shown = s.tabs.filter((t) => !t.closing);
  if (next?.closing) pageCloses();
  for (const [id, row] of rows) if (!shown.some((t) => t.id === id)) { tabLeaves(row); rows.delete(id); }
  // Те же вкладки в другом порядке: переезжают на новые места
  const order = liveTabs() as HTMLElement[], moved = order.length === shown.length && shown.some((t, i) => rows.get(t.id) !== order[i]) && shown.every((t) => rows.has(t.id));
  const was = moved ? order.map((e) => e.offsetLeft) : [];
  shown.forEach((t, i) => {
    let row = rows.get(t.id);
    const fresh = !row;
    if (!row) rows.set(t.id, (row = makeRow(t.id)));
    const name = t.title || pretty(t.url) || (t.private ? "Инкогнито" : "Новая вкладка");
    const on = t.id === s.active;
    const appeared = on && !row.classList.contains("on");
    row.className = `tab${on ? " on" : ""}${t.id === s.beside ? " mate" : ""}${t.waiting ? " loading" : ""}${t.asleep ? " asleep" : ""}${t.pinned ? " pin" : ""}${t.muted ? " muted" : ""}${t.asks ? " asks" : ""}${t.sound && moving() ? " sounds" : ""}${t.id === fused ? " fused" : ""}${t.private && !t.blank ? " private" : ""}`;
    // У вкладки с музыкой вместо подсказки пульт
    row.title = t.played ? "" : name;
    row.dataset.loud = String(loudOf(t.id));
    soundOn(row, t.sound);
    row.children[1].textContent = name;
    const key = t.icon || t.url || (t.private ? "mask" : "");
    if (row.dataset.icon !== key) {
      row.dataset.icon = key;
      const box = siteIcon(t.url, t.icon);
      if (key === "mask") box.replaceChildren(svg("mask"));
      row.children[0].replaceWith(box);
      tint(row, t.icon);
    }
    const at = liveTabs()[i];
    if (at !== row) list.insertBefore(row, at ?? null);
    if (fresh) tabEnters(row);
    if (appeared) row.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  { const box = playerBox(); if (box) { if (shown.some((t) => t.id === playerId)) setTimeout(() => { const b = playerBox(); if (b) drawPlayer(b); }); else closeMenu(); } }

  if (moved && moving()) order.forEach((e, i) => { if (e.offsetLeft !== was[i]) play(e, [{ transform: `translateX(${was[i] - e.offsetLeft}px)` }, { transform: "none" }], 320); });

  const tab = next;
  const switched = tab?.id !== omni.active?.id;
  if (pageKey && shown.length > omni.tabs.length) turnWall();
  omni.tabs = shown;
  omni.active = tab;
  $("grab").classList.toggle("on", shared!.grab);
  if (switched) { resetFields(); closeMenu(); }
  loading = !!tab?.loading;
  document.body.className = `${s.maximized ? "maximized " : ""}${loading ? "loading" : ""}${tab?.private ? " private" : ""}${tab && !tab.inner && !s.desk ? " paged" : ""}${deskIs !== "off" && !desk.hidden ? " desk" : ""}`;
  drawPair(s);
  if (changed) greet();
  $<HTMLButtonElement>("back").disabled = !s.back;
  $<HTMLButtonElement>("forward").disabled = !s.forward;
  $<HTMLButtonElement>("reload").disabled = !tab || tab.inner;
  icon("reload", loading ? "stop" : "reload");
  drawMoon();
  drawShield();
  icon("max", s.maximized ? "restore" : "max");

  drawLink(tab, switched);
  const where = $("where"), said = where.textContent;
  const page = tab && !tab.inner;
  urlField.placeholder = page ? "" : tab?.private ? "Инкогнито" : "Адрес или запрос";
  if (page) {
    where.textContent = linked ? "Скопировано" : site(tab.url);
    $("address").title = tab.url;
  } else {
    where.textContent = $("address").title = "";
    if (tab?.inner && !tab.blank) { where.textContent = tab.title; urlField.placeholder = ""; }
  }

  if (where.textContent !== said) swapIn(where);
  if (s.starred !== starred && !switched) swapIn($("star").firstElementChild!);
  starred = s.starred;
  $("star").hidden = !page;
  $("star").classList.toggle("on", starred);
  $("star").title = starred ? "Убрать из закладок (Ctrl+D)" : "Добавить в закладки (Ctrl+D)";
  $("start").hidden = !!tab && !tab.blank;
  // Под сайтом обоев не видно: к приходу страницы браузера они уже такие, какими должны быть, а уходя, не меняются
  if (!page) {
    const wall = $("wall");
    wall.classList.toggle("now", pageKey === "site");
    wall.classList.toggle("calm", !$("start").hidden || tab?.url === "violet:hello");
    wall.classList.toggle("quiet", !!tab?.inner && !tab.blank && tab.url !== "violet:hello");
  }
  showBar(s.bar);
  drawShop(s.shop);
  drawAsks(s, switched);
  drawInner(tab?.inner ? tab.url : "");
  drawSites(s, changed);
  afterPage(tab, changed);
  deskState(s);
}

/** Меняет значок кнопки, только если он другой */
function icon(id: string, name: string) {
  const b = $(id);
  if (b.dataset.icon === name) return;
  const first = !b.dataset.icon;
  b.dataset.icon = name;
  b.replaceChildren(svg(name));
  if (!first) swapIn(b.firstElementChild!);
}

const TILES = 8, MOST = 16;

/** Плитка стартового экрана: крупный значок на стекле и подпись под ним */
function tile(b: HTMLElement, icon: string) {
  b.classList.add("tile");
  b.draggable = false; // плитки носит tiles.ts
  b.dataset.icon = icon;
  tint(b, icon);
  return b;
}

/** На плитке папки видны значки того, что внутри */
function folderTile(f: string) {
  const b = tile(folderChip(f), ""), list = inFolder(f).slice(0, 4);
  if (list.length) { const box = b.querySelector(".icon")!; box.classList.add("few"); box.replaceChildren(...list.map((m) => siteIcon(m.url, m.icon))); }
  return b;
}

/** Частый сайт; в папке он становится закладкой */
function siteTile(p: Mark) {
  const b = el("button", "chip");
  b.append(siteIcon(p.url, p.icon), el("span", "cut", p.title));
  b.title = p.url;
  b.dataset.key = p.url;
  b.onclick = (e) => openMark(p, e);
  b.onauxclick = (e) => { if (e.button === 1) openMark(p, e); };
  b.oncontextmenu = () => popMenu(b, [
    item("plus", "Открыть в новой вкладке", "", () => send("open", { text: p.url, new: true })),
    item("star", "Добавить в закладки", "", () => putMark(p)),
    el("hr"),
    item("stop", "Не показывать здесь", "", () => {
      send("hide", { text: p.title, on: true });
      notice(`${p.title} больше не показывается`, ["Вернуть", () => send("hide", { text: p.title, on: false })]);
    }),
  ]);
  return tile(b, p.icon);
}

let sitesShown = "", closedShown = "", latest: State | null = null;
/** Стартовый экран: папки и закладки, а если их мало — ещё и частые сайты; ниже недавно закрытые вкладки */
function drawSites(s: State, changed = false) {
  if ($("start").hidden) { dropTile(); return; }
  latest = s;
  if (lifted) return; // дорисуем, когда плитку отпустят
  const slide = changed ? null : slideStart();
  const refill = (box: HTMLElement, first: boolean, fill: () => HTMLElement[]) => {
    const look = () => snap(box, ".chip:not([inert])", (e) => e.dataset.key!), before = first ? null : look();
    box.replaceChildren(...fill());
    if (before) settle(box, before, look());
  };
  const key = JSON.stringify([marks, folders, s.top, s.tiles]);
  if (key !== sitesShown) {
    const first = changed || !sitesShown;
    sitesShown = key;
    refill($("sites"), first, () => {
      // Расставленные вручную стоят как поставили, остальные — после них
      const rank = (...keys: string[]) => { const i = keys.map((k) => s.tiles.indexOf(k)).filter((i) => i >= 0); return i.length ? Math.min(...i) : Infinity; };
      const sort = (list: [number, HTMLElement][]) => list.sort((a, b) => (a[0] === b[0] ? 0 : a[0] - b[0])).map(([, e]) => e);
      const place = (key: string, at: number, e: HTMLElement): [number, HTMLElement] => { e.dataset.place = key; return [at, e]; };
      const own = [
        ...folders.map((f) => place(`folder:${f}`, rank(`folder:${f}`), folderTile(f))),
        ...inFolder("").map((m) => place(m.url, rank(m.url, site(m.url)), tile(chip(m), m.icon))),
      ];
      if (own.length > MOST) {
        const all = el("button", "chip"), icon = el("span", "icon");
        icon.append(svg("list"));
        all.append(icon, el("span", "cut", "Все закладки"));
        all.dataset.key = "all";
        all.onclick = () => send("page", { text: "bookmarks" });
        return [...sort(own).slice(0, MOST - 1), tile(all, "")];
      }
      // Сайт, который уже есть в закладках, второй раз не показываем
      const known = new Set(marks.map((m) => site(m.url)));
      const often = s.top.filter((p) => !known.has(p.title)).map((p) => ({ p, at: rank(p.title) })).sort((a, b) => (a.at === b.at ? 0 : a.at - b.at));
      return sort([...own, ...often.slice(0, Math.max(0, TILES - own.length)).map(({ p, at }) => place(p.title, at, siteTile({ ...p, folder: "" })))]);
    });
  }
  const closed = JSON.stringify(s.closed);
  if (closed !== closedShown) {
    const first = changed || !closedShown || $("again").hidden || !s.closed.length;
    closedShown = closed;
    $("again").hidden = !s.closed.length;
    refill($("closed"), first, () => s.closed.map((p) => {
      const b = el("button", "chip"), open = (fresh: boolean) => send("again", { text: p.url, new: fresh });
      b.append(siteIcon(p.url, p.icon), el("span", "cut", p.title || pretty(p.url)));
      b.title = `${p.title}\n${p.url}`;
      b.dataset.key = p.url;
      b.onclick = (e) => open(e.ctrlKey);
      b.onauxclick = (e) => { if (e.button === 1) open(true); };
      return b;
    }));
  }
  slide?.();
}

function clock() {
  const d = new Date();
  $("clock").textContent = d.toLocaleTimeString("ru", { hour: "2-digit", minute: "2-digit" });
  greet();
  setTimeout(clock, 60_000 - (d.getTime() % 60_000));
}
function greet() {
  const d = new Date(), h = d.getHours();
  const hello = h < 5 ? "Доброй ночи" : h < 12 ? "Доброе утро" : h < 18 ? "Добрый день" : "Добрый вечер";
  $("hello").textContent = omni.active?.private ? "Инкогнито: закроешь эти вкладки — не останется ни истории, ни данных сайтов" : `${hello} · ${d.toLocaleDateString("ru", { weekday: "long", day: "numeric", month: "long" })}`;
}
clock();

for (const a of ["back", "forward"]) $(a).onclick = () => send("act", { text: a });
$("reload").onclick = () => send("act", { text: loading ? "stop" : "reload" });
// Колесо мыши листает вкладки, когда они не помещаются
$("tabs").addEventListener("wheel", (e) => { $("tabs").scrollLeft += e.deltaY || e.deltaX; }, { passive: true });
$("star").onclick = (e) => { e.preventDefault(); send("act", { text: "bookmark" }); };
$("get").onclick = () => { if (menuAgain($("get"))) return; if (shopStep === "have") extMenu($("plugins")); else send("store_get"); };
$("grab").onclick = () => { closeMenu(); send("act", { text: "grab", color: getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() }); };
$("codes").onclick = () => { if (!menuAgain($("codes"))) send("otp"); };
$("moon").onclick = () => { closeMenu(); send("dark"); };
$("moon").oncontextmenu = moonMenu;
$("shield").onclick = () => { if (!menuAgain($("shield"))) adsMenu(); };
$("plugins").onclick = () => { if (!menuAgain($("plugins"))) extMenu($("plugins")); };
let menuWasOpen = false;
$("more").onmousedown = () => { menuWasOpen = !$("menu").hidden; };
$("more").onclick = () => { if (menuWasOpen) closeMenu(); else openMenu(); menuWasOpen = false; };
document.addEventListener("mousedown", (e) => {
  const t = e.target as HTMLElement;
  justClosed = !$("menu").hidden && e.button === 0 && menuAt?.contains(t) ? menuAt : null;
  if (!t.closest("#menu, #more")) closeMenu();
  if (bubbleOpen) send("bubble_close");
}, true);
addEventListener("blur", closeMenu);
addEventListener("resize", closeMenu);
document.addEventListener("keydown", (e) => {
  if ($("menu").hidden) return;
  const all = [...$("menu").querySelectorAll<HTMLButtonElement>(".row:not(:disabled)")], i = all.indexOf(document.activeElement as HTMLButtonElement);
  if (e.key === "Escape") { closeMenu(); send("unfocus"); }
  else if (!all.length) return;
  else if (e.key === "ArrowDown") all[(i + 1) % all.length].focus();
  else if (e.key === "ArrowUp") all[(i <= 0 ? all.length : i) - 1].focus();
  else return;
  e.preventDefault();
});
$("link").onclick = () => send("copy_link");
$("new").onclick = () => send("new");
for (const a of ["min", "max", "quit"]) $(a).onclick = () => send(a);
if (solo) soloWindow();

// Окно двигается за любое пустое место интерфейса
document.addEventListener("mousedown", (e) => {
  const t = e.target as HTMLElement;
  if (e.button !== 0) return;
  if (t.dataset.edge) send("resize", { text: t.dataset.edge });
  else if (!t.closest("button, label, .tab, #drop, #menu, #inner, #talk, #seek, #split, .side-drop, #desk")) send(e.detail === 2 ? "max" : "drag");
});

host.addEventListener("message", (e: any) => {
  const m = e.data;
  if (solo) return soloHears(m);
  if (m.t === "state") render(m);
  else if (m.t === "marks") gotMarks(m);
  else if (m.t === "results") results(m);
  else if (m.t === "history") visits(m);
  else if (m.t === "blocked") { shared!.ads.n = m.n; drawShield(); }
  else if (m.t === "downs") gotDowns(m);
  else if (m.t === "fly") aimDown();
  else if (m.t === "landed") catchDown();
  else if (m.t === "card") gotCard(m);
  else if (m.t === "desk") gotDesk(m);
  else if (m.t === "desk_gone") deskGone();
  else if (m.t === "find") { if (m.next === undefined) openSeek(); else seekNext(m.next); }
  else if (m.t === "found") { if (seeking()) hits(m.n, m.at); }
  else if (m.t === "fresh") notice(`Готова новая версия Lumi: ${m.version}`, ["Обновить", () => send("update", { text: "go" })]);
  else if (m.t === "stay") stayMenu(m.n);
  else if (m.t === "bye") windowCloses();
  else if (m.t === "notice") notice(m.text);
  else if (m.t === "stray") notice(`Остановил лишнюю вкладку${m.site ? `: ${m.site}` : ""}`, [m.open ? "Открыть" : "Разрешать", () => send("let_in", { id: m.n })], 6500);
  else if (m.t === "live") gotLive(m);
  else if (m.t === "linked") linkCopied();
  else if (m.t === "otp") gotCodes(m);
  else if (m.t === "play") gotPlay(m);
  else if (m.t === "art") gotArt(m);
  else if (m.t === "sound") { gotSound(m); wallHears(); deskHears(m.bands); }
  else if (m.t === "tr") gotTranslated(m);
  else if (m.t === "logins") gotLogins(m);
  else if (m.t === "pass") gotPass(m);
  else if (m.t === "otp_no") { notice(m.text); if (shown.startsWith("[") && section === "otp") redraw(); }
  else if (m.t === "otp_shut") closeMenu();
  else if (m.t === "qr") qrReady?.();
  else if (m.t === "shot") m.cut ? gotCut(m.data, m.cut) : gotShot(m.data);
  else if (m.t === "read") gotRead(m);
  else if (m.t === "read_lib") readerCame?.(m.parts);
  else if (m.t === "offer") offerMenu(m);
  else if (m.t === "bubble") showBubble(m.w, m.h);
  else if (m.t === "remove") removeMenu(m.id);
  else if (m.t === "focus") {
    const field = m.field === "find" && !$("start").hidden ? findField : urlField;
    // Повторное Ctrl+L снова выделяет адрес
    if (document.activeElement === field) field.select();
    else field.focus();
  }
});
send("ready");
