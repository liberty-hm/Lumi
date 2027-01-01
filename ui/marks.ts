/** Закладки: панель под вкладками, страница «Закладки» и меню для них. */
interface Mark extends Site { icon: string; folder: string }

let marks: Mark[] = [], folders: string[] = [];
/** Что сейчас переименовывают на странице закладок: адрес или "folder:имя" */
let editing = "", late = false;

const inFolder = (f: string) => marks.filter((m) => m.folder === f);
const putMark = (m: Mark, change: Partial<Mark> = {}, before = "") => { const n = { ...m, ...change }; send("mark", { text: n.url, title: n.title, icon: n.icon, folder: n.folder, before }); };
const openMark = (m: Mark, e?: MouseEvent) => send("open", { text: m.url, new: !!e && (e.ctrlKey || e.button === 1) });

function gotMarks(m: { list: Mark[]; folders: string[] }) {
  marks = m.list;
  folders = m.folders;
  drawBar();
  // Пока вводят имя, список не трогаем: набранное пропало бы
  if (shown === "bookmarks") { if (editing && document.activeElement?.id === "rename") late = true; else drawMarks(); }
}

// ---- перетаскивание

let held: Mark | null = null;

/** Закладку можно взять; на другую закладку — встать перед ней, на папку — лечь внутрь */
function draggable(e: HTMLElement, m: Mark) {
  e.draggable = true;
  e.ondragstart = (ev) => { held = m; ev.dataTransfer!.effectAllowed = "move"; };
  e.ondragend = () => { held = null; };
  landing(e, () => { if (held!.url !== m.url) putMark(held!, { folder: m.folder }, m.url); }, "before");
}

function landing(e: HTMLElement, put: () => void, cls = "into") {
  e.ondragover = (ev) => { if (held) { ev.preventDefault(); ev.stopPropagation(); e.classList.add(cls); } };
  e.ondragleave = () => e.classList.remove(cls);
  e.ondrop = (ev) => { e.classList.remove(cls); if (held) { ev.preventDefault(); ev.stopPropagation(); put(); held = null; } };
}

// ---- меню

function folderMenu(at: HTMLElement, f: string) {
  const list = inFolder(f);
  popMenu(at, list.length ? list.map((m) => {
    const b = item("star", m.title || pretty(m.url), "", () => {});
    b.firstElementChild!.replaceWith(siteIcon(m.url, m.icon));
    b.title = m.url;
    b.onclick = (e) => { closeMenu(); openMark(m, e); };
    b.onauxclick = (e) => { if (e.button === 1) { closeMenu(); openMark(m, e); } };
    b.oncontextmenu = () => markMenu(at, m);
    return b;
  }) : [el("div", "empty", "Папка пуста")]);
}

function markMenu(at: HTMLElement, m: Mark) {
  const to = folders.filter((f) => f !== m.folder);
  popMenu(at, [
    item("plus", "Открыть в новой вкладке", "", () => send("open", { text: m.url, new: true })),
    item("pen", "Переименовать", "", () => rename(m.url)),
    ...(to.length || m.folder ? [el("hr")] : []),
    ...to.map((f) => item("folder", `В папку «${f}»`, "", () => putMark(m, { folder: f }))),
    ...(m.folder ? [item("undo", "Убрать из папки", "", () => putMark(m, { folder: "" }))] : []),
    el("hr"),
    item("stop", "Удалить закладку", "", () => dropMark(m)),
    ...(at.closest("#bar") ? [el("hr"), barItem()] : []),
  ]);
}

function folderActions(at: HTMLElement, f: string) {
  popMenu(at, [
    item("pen", "Переименовать", "", () => rename(`folder:${f}`)),
    item("stop", "Убрать папку, закладки оставить", "", () => send("folder", { text: f, name: "" })),
    ...(at.closest("#bar") ? [el("hr"), barItem()] : []),
  ]);
}

function dropMark(m: Mark) {
  const own = inFolder(m.folder), next = own[own.findIndex((o) => o.url === m.url) + 1]?.url ?? "";
  send("unmark", { text: m.url });
  notice("Закладка удалена", ["Вернуть", () => putMark(m, {}, next)]);
}

/** Переименование идёт прямо в строке на странице закладок */
function rename(key: string) {
  editing = key;
  if (shown === "bookmarks") drawMarks();
  else send("page", { text: "bookmarks" });
}

/** Скрыть или вернуть панель закладок */
function barItem() {
  const on = shared!.settings.bar;
  return item("eye", on ? "Скрыть панель" : "Показать панель", "Ctrl Shift B", () => {
    set("bar", !on);
    if (on) notice("Панель закладок скрыта", ["Вернуть", () => set("bar", true)]);
    else if (!marks.length && !folders.length) notice("Панель появится с первой закладкой");
  });
}

/** Меню самой панели; по полосе вкладок открывается такое же, иначе спрятанную панель было бы не вернуть */
function barMenu(at: HTMLElement, x: number) {
  if (!shared) return;
  const page = !!omni.active && !omni.active.inner;
  popMenu(at, [
    item("star", starred ? "Убрать из закладок" : "Добавить в закладки", "Ctrl D", () => send("act", { text: "bookmark" }), !page),
    item("list", "Все закладки", "Ctrl Shift O", () => send("page", { text: "bookmarks" })),
    el("hr"),
    barItem(),
    taskItem(),
  ], x);
}
$("bar").oncontextmenu = (e) => { if (!(e.target as Element).closest(".chip")) barMenu($("bar"), e.clientX); };
$("strip").oncontextmenu = (e) => { if (!(e.target as Element).closest("button, a, label, input, .tab")) barMenu($("strip"), e.clientX); };

// ---- панель и стартовый экран

function chip(m: Mark) {
  const b = el("button", "chip");
  b.append(siteIcon(m.url, m.icon), el("span", "cut", m.title || site(m.url)));
  b.title = `${m.title}\n${m.url}`;
  b.dataset.key = m.url;
  b.onclick = (e) => openMark(m, e);
  b.onauxclick = (e) => { if (e.button === 1) openMark(m, e); };
  b.oncontextmenu = () => markMenu(b, m);
  draggable(b, m);
  return b;
}

function folderChip(f: string) {
  const b = el("button", "chip"), icon = el("span", "icon");
  icon.style.background = "none";
  icon.append(svg("folder"));
  b.append(icon, el("span", "cut", f));
  b.dataset.key = `folder:${f}`;
  b.setAttribute("aria-haspopup", "menu");
  b.onclick = () => { if (!menuAgain(b)) folderMenu(b, f); };
  b.oncontextmenu = () => folderActions(b, f);
  landing(b, () => putMark(held!, { folder: f }));
  return b;
}

const markChips = () => [...folders.map(folderChip), ...inFolder("").map(chip)];

function drawBar() {
  const box = $("chips"), look = () => snap(box, ".chip:not([inert])", (e) => e.dataset.key!), before = look();
  box.replaceChildren(...markChips());
  if (!$("bar").classList.contains("off") && before.spots.length) settle(box, before, look());
}

/** Показывает или прячет панель */
function showBar(on: boolean) {
  const bar = $("bar"), was = !bar.classList.contains("off");
  if (on === was) return;
  bar.classList.toggle("off", !on);
  bar.inert = !on;
  if (on && moving() && pageKey) cascade($("chips").children, [{ transform: "translateY(12px)", opacity: 0 }, {}], 320, 26, 80);
}

$("chips").addEventListener("wheel", (e) => { $("chips").scrollLeft += e.deltaY || e.deltaX; }, { passive: true });
landing($("bar"), () => putMark(held!, { folder: "" }), "none");
$("allmarks").onclick = () => send("page", { text: "bookmarks" });

// ---- страница

/** Поле вместо названия: Enter или уход из поля сохраняет, Esc отменяет */
function nameField(value: string, save: (v: string) => void) {
  const q = document.createElement("input");
  let done = false;
  const end = (keep: boolean) => {
    if (done) return;
    done = true;
    editing = "";
    const v = q.value.trim();
    if (keep && v && v !== value) save(v);
    if (late || !keep || !v || v === value) { late = false; drawMarks(); }
  };
  Object.assign(q, { id: "rename", type: "text", value, spellcheck: false, autocomplete: "off", maxLength: 200 });
  q.setAttribute("aria-label", "Новое название");
  q.onblur = () => end(true);
  q.onkeydown = (e) => { if (e.key === "Enter") end(true); else if (e.key === "Escape") end(false); };
  return q;
}

function tool(icon: string, name: string, run: () => void) {
  const b = el("button", "x");
  b.title = name;
  b.setAttribute("aria-label", name);
  b.append(svg(icon));
  b.onclick = run;
  return b;
}

function markRow(m: Mark) {
  const row = el("div", "visit mark");
  row.dataset.key = m.url;
  if (editing === m.url) { row.append(siteIcon(m.url, m.icon), nameField(m.title, (title) => { const own = inFolder(m.folder); putMark(m, { title }, own[own.findIndex((o) => o.url === m.url) + 1]?.url ?? ""); })); return row; }
  const a = el("a");
  a.tabIndex = 0;
  a.title = m.url;
  a.append(siteIcon(m.url, m.icon), el("span", "name cut", m.title || pretty(m.url)), el("span", "hint cut", site(m.url)));
  a.onclick = (e) => send("open", { text: m.url, new: true });
  a.onkeydown = (e) => { if (e.key === "Enter") a.click(); };
  row.oncontextmenu = () => markMenu(a, m);
  row.append(a, tool("pen", "Переименовать", () => rename(m.url)), tool("stop", "Удалить закладку", () => dropMark(m)));
  draggable(row, m);
  return row;
}

function newFolder() {
  let name = "Новая папка";
  for (let i = 2; folders.includes(name); i++) name = `Новая папка ${i}`;
  editing = `folder:${name}`;
  send("folder", { text: "", name });
}

let markQuery = "";
function drawMarks() {
  const opening = shown !== "bookmarks";
  if (opening) {
    shown = "bookmarks";
    markQuery = "";
    const sheet = el("div", "sheet one"), head = el("div", "head"), q = document.createElement("input"), list = el("div");
    Object.assign(q, { id: "hq", type: "text", placeholder: "Найти в закладках", spellcheck: false, autocomplete: "off" });
    q.setAttribute("aria-label", "Найти в закладках");
    q.oninput = () => { markQuery = q.value; drawMarks(); };
    list.id = "marks";
    head.append(el("h1", "", "Закладки"), button("Новая папка", newFolder));
    sheet.append(head, q, list);
    $("inner").replaceChildren(sheet);
  }
  const list = $("marks"), words = markQuery.toLowerCase().split(/\s+/).filter(Boolean);
  const fits = (m: Mark) => words.every((w) => `${m.title} ${m.url} ${m.folder}`.toLowerCase().includes(w));
  const groups = () => [...list.children].filter((g) => !(g as HTMLElement).inert) as HTMLElement[];
  const rowsOf = (g: HTMLElement) => snap(g.querySelector<HTMLElement>(".card")!, ".visit:not([inert]), .empty:not([inert])", (e) => e.dataset.key ?? "empty");
  const whole = () => snap(list, ".group:not([inert])", (e) => e.dataset.key!);
  const old = whole(), oldRows = new Map(groups().map((g) => [g.dataset.key, rowsOf(g)]));

  const make = (f: string) => {
    const found = inFolder(f).filter(fits), g = el("div", "group"), c = el("div", "card"), key = `folder:${f}`;
    if (words.length ? !found.length : !f && !found.length && folders.length) return [];
    g.dataset.key = key;
    if (f) {
      const h = el("div", "head");
      if (editing === key) h.append(nameField(f, (name) => send("folder", { text: f, name })));
      else h.append(el("h2", "", f), tool("pen", "Переименовать папку", () => rename(key)), tool("stop", "Убрать папку, закладки останутся", () => send("folder", { text: f, name: "" })));
      g.append(h);
    }
    c.append(...found.map(markRow));
    if (!found.length) { const e = el("div", "empty", f ? "Перетащите сюда закладку" : "Закладок пока нет. Откройте сайт и нажмите Ctrl D или звёздочку в адресной строке"); c.append(e); }
    landing(g, () => putMark(held!, { folder: f }));
    g.append(c);
    return [g];
  };
  list.replaceChildren(...["", ...folders].flatMap(make));
  if (!list.children.length) { const g = el("div", "group"), c = el("div", "card"); g.dataset.key = "none"; c.append(el("div", "empty", "Ничего не нашлось")); g.append(c); list.append(g); }

  const field = document.getElementById("rename") as HTMLInputElement | null;
  if (field) { field.focus(); field.select(); field.scrollIntoView({ block: "nearest" }); }
  if (opening || !moving()) return;
  const now = whole(), nowRows = new Map(groups().map((g) => [g.dataset.key, rowsOf(g)]));
  // Набор папок изменился — едут целые группы, иначе меняется высота карточек
  const same = old.spots.length === now.spots.length && old.spots.every((s, i) => s.key === now.spots[i].key);
  for (const g of groups()) {
    const was = oldRows.get(g.dataset.key), is = nowRows.get(g.dataset.key)!;
    if (was) settle(g.querySelector<HTMLElement>(".card")!, was, same ? is : { ...is, high: was.high });
  }
  if (!same) settle(list, { ...old, high: now.high }, now);
}
