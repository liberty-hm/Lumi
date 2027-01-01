/** Диспетчер задач: сколько памяти и процессора занимает каждая вкладка и сам браузер. Живёт в своём окне. */
type Load = [mem: number, cpu: number];
interface Loads { here: (number | null)[]; tabs: { id: number; use: Load; both: boolean }[]; rest: Record<string, Load>; total: Load }

const REST: [string, string, string, string][] = [
  ["core", "app", "Сам Lumi", "Окно, вкладки и настройки"], ["gpu", "image", "Видеокарта", "Рисует страницы и видео"], ["help", "globe", "Сеть и звук", "Общие для всех вкладок"],
  ["ext", "code", "Расширения", "Работают в фоне"], ["spare", "clock", "Запас", "Готов заранее, чтобы следующая вкладка открылась быстрее"],
];
const LONG = 40;
let loads: Loads | null = null, taskSort = "mem";
const trail: [number[], number[]] = [[], []];

const percent = (n: number) => `${n.toLocaleString("ru", { maximumFractionDigits: n < 10 ? 1 : 0 })}%`;

/** Плитка с числом и живой линией */
function gauge(id: string, name: string) {
  const ns = "http://www.w3.org/2000/svg", box = el("div", "card gauge"), s = document.createElementNS(ns, "svg");
  box.id = id;
  s.setAttribute("viewBox", `0 0 ${LONG - 1} 30`);
  s.setAttribute("preserveAspectRatio", "none");
  s.setAttribute("aria-hidden", "true");
  for (const c of ["fill", "edge"]) { const p = document.createElementNS(ns, "path"); p.setAttribute("class", c); s.append(p); }
  box.append(el("small", "", name), el("b", "", "…"), s);
  return box;
}

function drawGauge(id: string, text: string, list: number[], floor: number) {
  const box = $(id), high = Math.max(floor, ...list) * 1.15, from = LONG - list.length;
  box.querySelector("b")!.textContent = text;
  const line = list.map((v, i) => `${i ? "L" : "M"}${from + i} ${(29 - v / high * 27).toFixed(2)}`).join("");
  const [fill, edge] = box.querySelectorAll("path");
  edge.setAttribute("d", line);
  fill.setAttribute("d", list.length > 1 ? `${line}L${LONG - 1} 30L${from} 30Z` : "");
}

/** Строка меню, которая открывает диспетчер */
const taskItem = () => item("pulse", "Диспетчер задач", "Shift Esc", () => send("page", { text: "tasks" }));

/** Кнопки и клавиши отдельного окна */
function soloWindow() {
  const close = () => { if (!moving()) return send("quit"); windowCloses(); setTimeout(() => send("quit"), GONE); };
  $("quit").onclick = close;
  addEventListener("keydown", (e) => { if (e.key === "Escape" || (e.ctrlKey && e.code === "KeyW")) close(); });
  const name = el("b", "title", "Диспетчер задач");
  name.prepend(svg("pulse"));
  $("strip").prepend(name);
}

/** Окну нужны только тема, список вкладок и замеры */
function soloHears(m: any) {
  if (m.t === "tasks") return gotTasks(m);
  if (m.t !== "state") return;
  const first = !shared;
  shared = m;
  omni.tabs = m.tabs;
  dress(m.settings);
  if (!first) return fillTasks();
  $("start").hidden = true;
  $("inner").hidden = false;
  drawTasks();
  if (moving()) cascade([...document.querySelectorAll(".title, .island"), ...parts($("inner"))], RISE, 420, 38);
  pageKey = "solo";
}

function drawTasks() {
  const sheet = el("div", "sheet one"), head = el("div", "head"), pair = el("div", "gauges"), list = el("div", "card"), rest = el("div", "card");
  const sort = either(() => taskSort, [["mem", "По памяти"], ["cpu", "По процессору"]], (v) => { taskSort = String(v); fillTasks(true); });
  head.append(el("h2", "", "Вкладки"), sort);
  pair.append(gauge("g-mem", "Память"), gauge("g-cpu", "Процессор"));
  list.id = "jobs";
  rest.id = "jobs-rest";
  sheet.append(pair, head, list, el("h2", "", "Браузер"), rest);
  $("inner").replaceChildren(sheet);
  fillTasks();
}

function gotTasks(m: Loads) {
  loads = m;
  m.total.forEach((v, i) => { trail[i].push(v); if (trail[i].length > LONG) trail[i].shift(); });
  drawGauge("g-mem", size(m.total[0]), trail[0], 3e8);
  drawGauge("g-cpu", percent(m.total[1]), trail[1], 10);
  fillTasks();
}

function jobRow(key: string) {
  const row = el("div", "job"), go = el("button", "go"), name = el("span", "name");
  row.dataset.key = key;
  name.append(el("b", "cut"), el("small", "cut"));
  go.append(el("span", "icon"), name);
  row.append(go, el("i", "bar"), el("span", "mem"), el("span", "cpu"), el("span", "acts"));
  return row;
}

/** Меняет в строке только то, что изменилось: за список можно держаться мышкой, он не мигает */
function fillJob(row: HTMLElement, name: string, hint: string, use: Load | null, top: number) {
  const say = (q: string, text: string) => { const e = row.querySelector(q)!; if (e.textContent !== text) e.textContent = text; };
  say("b", name);
  say("small", hint);
  say(".mem", use ? size(use[0]) : "—");
  say(".cpu", use ? percent(use[1]) : "—");
  row.style.setProperty("--part", String(use ? Math.min(1, use[taskSort === "cpu" ? 1 : 0] / top) : 0));
  row.classList.toggle("hot", !!use && use[1] >= 10);
}

function fillTasks(now = false) {
  const box = document.getElementById("jobs"), rest = document.getElementById("jobs-rest");
  if (!box || !rest) return;
  const by = new Map(loads?.tabs.map((t) => [t.id, t])), list = omni.tabs.filter((t) => !t.inner && !t.blank && !t.closing);
  const here = loads?.here ?? [];
  const at = taskSort === "cpu" ? 1 : 0, heavy = (t: Tab) => by.get(t.id)?.use[at] ?? -1;
  // Полоски показывают то, что выбрано. У процессора есть порог: доли процента не должны выглядеть полной нагрузкой
  const top = Math.max(at ? 5 : 1, ...[...by.values()].map((t) => t.use[at]), ...Object.values(loads?.rest ?? {}).map((u) => u[at]));
  $("inner").dataset.sort = taskSort;
  const old = new Map([...box.querySelectorAll<HTMLElement>(".job:not([inert])")].map((e) => [e.dataset.key!, e])), was = [...old.keys()];
  const look = () => snap(box, ".job:not([inert]), .empty:not([inert])", (e) => e.dataset.key ?? "empty");
  // Под мышкой строки не переезжают: иначе закроешь не ту вкладку
  const still = !now && box.matches(":hover") && was.length > 0, place = (t: Tab) => { const i = was.indexOf(String(t.id)); return i < 0 ? 1e6 : i; };
  list.sort(still ? (a, b) => place(a) - place(b) : (a, b) => heavy(b) - heavy(a) || a.id - b.id);
  const moved = list.map((t) => String(t.id)).join() !== was.join(), before = moved && was.length ? look() : null;
  const rows = list.map((t) => {
    const u = by.get(t.id), e = old.get(String(t.id)) ?? jobRow(String(t.id));
    fillJob(e, t.title || pretty(t.url), t.asleep ? "Спит" : !u && loads ? "Ещё не открывалась" : u?.both ? `${site(t.url)} · один процесс на несколько вкладок` : site(t.url), u?.use ?? null, top);
    const face = t.icon || t.url;
    if (e.dataset.face !== face) { e.dataset.face = face; e.querySelector(".icon")!.replaceWith(siteIcon(t.url, t.icon)); }
    e.querySelector<HTMLElement>(".go")!.onclick = () => send("select", { id: t.id });
    e.querySelector<HTMLElement>(".go")!.title = `Перейти: ${t.title || t.url}`;
    e.classList.toggle("asleep", t.asleep);
    e.classList.toggle("here", here.includes(t.id));
    const can = u && !t.asleep && !here.includes(t.id) ? "nap" : "";
    if (e.dataset.can !== can) {
      e.dataset.can = can;
      const shut = mini("stop", "Закрыть вкладку", () => send("close", { id: t.id })), nap = mini("moon", "Усыпить: не тратит процессор, проснётся, когда откроешь", () => send("nap", { id: t.id }));
      e.querySelector(".acts")!.replaceChildren(...(can ? [nap] : []), shut);
    }
    return e;
  });
  if (moved || !box.children.length) {
    box.replaceChildren(...(rows.length ? rows : [el("div", "empty", "Открытых сайтов нет")]));
    if (before) settle(box, before, look());
  }
  for (const [key, icon, name, hint] of REST) {
    const use = loads?.rest[key], e = rest.querySelector<HTMLElement>(`[data-key="${key}"]`);
    if (!use) { if (e || key !== "core") { e?.remove(); continue; } }
    const row = e ?? jobRow(key);
    if (!e) {
      const pic = row.querySelector<HTMLElement>(".icon")!;
      pic.style.background = "none";
      pic.append(svg(icon));
      (row.querySelector(".go") as HTMLButtonElement).disabled = true;
      const next = REST.slice(REST.findIndex((r) => r[0] === key) + 1).map((r) => rest.querySelector(`[data-key="${r[0]}"]`)).find(Boolean);
      rest.insertBefore(row, next ?? null);
      if (loads && moving()) play(row, RISE, 360);
    }
    fillJob(row, name, hint, use ?? null, top);
  }
}
