/** Поля ввода адреса и поиска. Печатают прямо в них, подсказки появляются под полем только во время набора. */
interface Row { icon: Element; name: string; hint?: string; key?: string; run: () => void }

const actions: [string, string, string, string, boolean][] = [
  // действие, значок, название, клавиши, нужна ли открытая страница
  ["reopen", "undo", "Вернуть закрытую вкладку", "Ctrl Shift T", false],
  ["private", "mask", "Вкладка инкогнито", "Ctrl Shift N", false],
  ["downloads", "down", "Загрузки", "Ctrl J", false],
  ["find", "search", "Найти на странице", "Ctrl F", true],
  ["grab", "grab", "Скопировать текст рамкой", "", true],
  ["pip", "float", "Видео поверх окон", "", true],
  ["tools", "code", "Инструменты разработчика", "F12", true],
  ["fullscreen", "full", "Во весь экран", "F11", false],
  ["page:bookmarks", "star", "Закладки", "Ctrl Shift O", false],
  ["page:history", "clock", "История", "Ctrl H", false],
  ["page:tasks", "pulse", "Диспетчер задач", "Shift Esc", false],
  ["page:settings", "gear", "Настройки", "Ctrl ,", false],
];

const urlField = $<HTMLInputElement>("url"), findField = $<HTMLInputElement>("find");
const omni = {
  tabs: [] as Tab[], active: null as Tab | null,
  field: null as HTMLInputElement | null, edited: false,
  rows: [] as Row[], picked: 0, asked: 0,
};

/** Адрес открытого сайта; у страниц самого браузера его нет */
const pageUrl = () => omni.active && !omni.active.inner ? omni.active.url : "";

function closeDrop() {
  omni.asked++; // запоздавшие подсказки уже не нужны
  if ($("drop").hidden) return;
  popLeaves("drop");
}

/** Забыть набранное: адрес открыт или выбрана другая вкладка */
function resetFields() {
  omni.edited = false;
  findField.value = "";
  urlField.value = document.activeElement === urlField ? pageUrl() : "";
  $("address").classList.remove("typed");
  closeDrop();
}

function submit(text: string, fresh: boolean) {
  if (!text.trim()) return;
  const field = omni.field;
  send("open", { text, new: fresh });
  field?.blur();
  resetFields();
}

function pick(i: number) {
  omni.picked = i;
  [...$("drop").children].forEach((e, j) => {
    e.classList.toggle("on", i === j);
    e.setAttribute("aria-selected", String(i === j));
  });
}

/** Ставит список под поле; поле при этом может ещё расти */
function placeDrop() {
  const drop = $("drop");
  if (drop.hidden || !omni.field) return;
  const box = omni.field.parentElement!.getBoundingClientRect(), top = Math.round(box.bottom) + 8;
  // Список не вылезает за нижний край окна
  while (drop.children.length > 1 && top + drop.children.length * 32 + 12 > innerHeight - 8) { drop.lastElementChild!.remove(); omni.rows.pop(); }
  Object.assign(drop.style, { left: `${box.left}px`, top: `${top}px`, width: `${box.width}px` });
  hole("drop", { x: box.left, y: top, w: box.width, h: drop.offsetHeight });
}

function showDrop(history: Site[], url: string | null) {
  const field = omni.field!, text = field.value.trim();
  const words = text.toLowerCase().split(/\s+/);
  const matches = (s: string) => words.every((w) => s.toLowerCase().includes(w));
  const rows: Row[] = [{
    icon: svg(url ? "globe" : "search"), name: url ? pretty(url) : text,
    hint: url ? "Открыть сайт" : `Искать в ${engineName()}`, run: () => submit(text, false),
  }];
  const other = omni.tabs.filter((t) => t !== omni.active && !t.blank);
  for (const t of other.filter((t) => matches(`${t.title} ${t.url}`)).slice(0, 3)) {
    rows.push({ icon: siteIcon(t.url, t.icon), name: t.title || pretty(t.url), hint: "Перейти на вкладку", run: () => { field.blur(); resetFields(); send("select", { id: t.id }); } });
  }
  const saved = marks.filter((m) => matches(`${m.title} ${m.url}`) && !other.some((t) => t.url === m.url)).slice(0, 3);
  for (const m of saved) rows.push({ icon: siteIcon(m.url, m.icon), name: m.title || pretty(m.url), hint: `Закладка · ${pretty(m.url)}`, run: () => submit(m.url, false) });
  for (const p of history.filter((p) => !other.some((t) => t.url === p.url) && !saved.some((m) => m.url === p.url)).slice(0, 5 - saved.length)) {
    rows.push({ icon: siteIcon(p.url), name: p.title || pretty(p.url), hint: pretty(p.url), run: () => submit(p.url, false) });
  }
  for (const [act, icon, name, key, page] of actions) {
    if (text.length < 3 || !matches(name) || (page && (!omni.active || omni.active.inner))) continue;
    rows.push({ icon: svg(icon), name, key, run: () => { resetFields(); act.startsWith("page:") ? send("page", { text: act.slice(5) }) : act === "grab" ? $("grab").click() : send("act", { text: act }); } });
  }
  omni.rows = rows;
  const drop = $("drop");
  drop.replaceChildren(...rows.map((r, i) => {
    const e = el("div", "row");
    e.setAttribute("role", "option");
    e.append(r.icon, el("span", "name cut", r.name), el("span", "hint cut", r.hint ?? ""));
    if (r.key) e.append(el("kbd", "", r.key));
    e.onmousemove = () => { if (omni.picked !== i) pick(i); };
    e.onmousedown = (ev) => ev.preventDefault(); // фокус остаётся в поле
    e.onclick = r.run;
    return e;
  }));
  const opening = drop.hidden;
  drop.hidden = false;
  placeDrop();
  if (opening) dropEnters();
  pick(Math.min(omni.picked, rows.length - 1));
}

function ask() {
  if (omni.field?.value.trim()) send("query", { n: ++omni.asked, text: omni.field.value });
  else closeDrop();
}

function results(m: { n: number; url: string | null; history: Site[] }) {
  if (m.n === omni.asked && omni.field && document.activeElement === omni.field) showDrop(m.history, m.url);
}

for (const field of [urlField, findField]) {
  field.onfocus = () => {
    omni.field = field;
    if (omni.edited) { omni.picked = 0; ask(); return; }
    if (field === urlField) field.value = pageUrl();
    field.select();
  };
  field.onblur = () => {
    closeDrop();
    if (field === urlField && !omni.edited) field.value = "";
    $("address").classList.toggle("typed", !!urlField.value);
  };
  field.oninput = () => { omni.edited = true; omni.picked = 0; ask(); };
  field.onkeydown = (e) => {
    const n = omni.rows.length, open = !$("drop").hidden;
    if (e.key === "Escape") {
      if (omni.edited) { resetFields(); field.select(); }
      else if (field === urlField) { field.blur(); send("unfocus"); }
    } else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && open) {
      pick((omni.picked + (e.key === "ArrowDown" ? 1 : -1) + n) % n);
    } else if (e.key === "Enter" && !e.isComposing) {
      // Первая строка — ровно то, что набрано, даже если подсказки ещё не пришли
      if (open && omni.picked > 0) omni.rows[omni.picked].run();
      else submit(field.value, e.altKey);
    } else return;
    e.preventDefault();
  };
}
// Первый щелчок по адресной строке выделяет адрес целиком, следующий ставит курсор
$("address").addEventListener("mousedown", (e) => {
  if ((e.target as HTMLElement).closest("button")) return;
  if (e.button === 0 && document.activeElement !== urlField) { e.preventDefault(); urlField.focus(); }
});
addEventListener("resize", closeDrop);
const growth = new ResizeObserver(placeDrop);
growth.observe($("address"));
growth.observe($("ask"));
document.addEventListener("contextmenu", (e) => { if (!(e.target instanceof HTMLInputElement)) e.preventDefault(); });
