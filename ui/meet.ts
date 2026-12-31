/** Знакомство: четыре коротких шага при первом запуске. Всё выбранное видно сразу на самом окне. */
let step = 0, helloHome = false;

/** Обои на выбор: на образце — те же рисунки, что и на окне */
function wallPicks() {
  const grid = el("div", "themes two");
  for (const [id, name] of [["doodles", "Дудлы"], ["none", "Без рисунка"]]) {
    const b = el("button", "theme"), mini = el("div", "mini wide");
    b.dataset.wall = id;
    if (id === "doodles") mini.innerHTML = [5, 9, 3, 7, 10, 1, 17, 0].map((n, i) => `<svg viewBox="-24 -24 48 48" style="rotate:${i % 2 ? 12 : -10}deg">${doodles[n][1]}</svg>`).join("");
    b.append(mini, el("span", "", name));
    b.onclick = () => { set("wallpaper", id); picked?.(id !== "none"); };
    grid.append(b);
  }
  return grid;
}
let picked: ((on: boolean) => void) | null = null;

const homeLine = (g: Shared) => g.home
  ? line("Lumi — браузер по умолчанию", "Ссылки из почты и мессенджеров откроются здесь", svgSpan("check"))
  : line("Сделать браузером по умолчанию", "Откроются параметры Windows: нажми там «По умолчанию» и вернись сюда", button("Выбрать Lumi", () => send("home"), "main"));

const steps: [title: string, about: string, draw: (g: Shared) => HTMLElement[]][] = [
  ["Привет! Это Lumi", "Несколько быстрых вопросов, и можно пользоваться. Потом всё это меняется в настройках.", () => {
    const grid = el("div", "themes");
    for (const [id, name] of themes) {
      const b = el("button", "theme"), mini = el("div", "mini");
      mini.dataset.theme = id;
      mini.append(el("i"), el("u"), el("u"));
      b.append(mini, el("span", "", name));
      b.dataset.id = id;
      b.onclick = () => set("theme", id);
      grid.append(b);
    }
    return [grid];
  }],
  ["Выбери фон", "Он виден на стартовом экране и в настройках.", ({ settings: s }) => {
    const wall = fold(line("Яркость рисунка", "", slider("Яркость рисунка", 20, 100, 5, s.wall, (v) => dress({ ...shared!.settings, wall: v }, true), (v) => setHere("wall", v))), s.wallpaper !== "none");
    picked = wall.put;
    const glass = shared!.solid ? [] : [line("Плотность стекла", "Левее — сильнее просвечивает рабочий стол", slider("Плотность стекла", 60, 100, 2, s.glass, (v) => dress({ ...shared!.settings, glass: v }, true), (v) => setHere("glass", v)))];
    return [wallPicks(), card(...glass, wall.f)];
  }],
  ["Как тебе удобнее", "Готовые ответы подойдут почти всем.", ({ settings: s }) => [card(
    line("Поиск", "Куда уходят запросы из адресной строки", choice("engine", engines)),
    line("Блокировать рекламу", "Баннеры, ролики и слежка", toggle("Блокировать рекламу", s.ads, (v) => setHere("ads", v))),
    line("Затемнять сайты", "Светлые страницы станут тёмными", choice("dark", [["off", "Выкл"], ["on", "Всегда"], ["auto", "Как в Windows"]])),
    line("Открывать прошлые вкладки", "При запуске вернуть всё, что было открыто", toggle("Открывать прошлые вкладки", s.restore, (v) => setHere("restore", v))),
  )]],
  ["Последнее", "Сделать это можно и позже, в основных настройках.", (g) => {
    const home = card(homeLine(g)), keys = card(...([["Найти или открыть сайт", "Ctrl T"], ["Найти на странице", "Ctrl F"], ["Вкладка инкогнито", "Ctrl Shift T"]]).map(([name, key]) => line(name, "", el("kbd", "", key))));
    home.id = "homecard";
    return [home, el("h2", "", "Пригодится"), keys];
  }],
];

function drawHello() {
  if (!shared) return;
  if (shown === "hello") {
    // Вернулись из параметров Windows
    const c = document.getElementById("homecard");
    if (c && helloHome !== shared.home) { c.replaceChildren(homeLine(shared)); swapIn(c.firstElementChild!); }
    helloHome = shared.home;
    return;
  }
  shown = "hello";
  helloHome = shared.home;
  const sheet = el("div", "sheet one hello"), body = el("div", "body"), foot = el("div", "foot step"), dots = el("div", "steps");
  const back = button("Назад", () => goStep(step - 1)), next = button("Далее", () => (step < steps.length - 1 ? goStep(step + 1) : leaveHello()), "main"), skip = button("Пропустить", leaveHello, "bare");
  back.id = "hback"; next.id = "hnext"; skip.id = "hskip";
  dots.append(...steps.map(() => el("i")));
  foot.append(back, dots, skip, next);
  sheet.append(body, foot);
  $("inner").replaceChildren(sheet);
  $("inner").scrollTop = 0;
  fillStep();
}

function fillStep() {
  const [title, about, draw] = steps[step], last = step === steps.length - 1;
  picked = null;
  document.querySelector("#inner .body")!.replaceChildren(el("h1", "", title), el("p", "step", about), ...draw(shared!));
  document.querySelectorAll("#inner .steps i").forEach((e, i) => e.classList.toggle("on", i === step));
  document.querySelector("#inner .steps")!.setAttribute("aria-label", `Шаг ${step + 1} из ${steps.length}`);
  for (const [id, off] of [["hback", !step], ["hskip", last]] as [string, boolean][]) { $(id).classList.toggle("off", off); $(id).inert = off; }
  const next = $("hnext"), text = last ? "Начать" : "Далее";
  if (next.textContent !== text) morph(next, () => { next.textContent = text; });
  markLook(shared!.settings);
}

/** Прежний шаг уходит обратным каскадом, кнопки внизу стоят на месте */
function goStep(to: number) {
  const body = (g: Element) => g.querySelectorAll(".body h1, .body h2, .body .step, .body .theme, .body .card"), inner = $("inner");
  document.querySelectorAll(".ghost.under").forEach((g) => g.remove());
  if (moving()) leaveGhost(inner, "under", body).querySelector<HTMLElement>(".foot")!.style.visibility = "hidden";
  step = to;
  inner.scrollTop = 0;
  fillStep();
  if (moving()) cascade(body(inner), RISE, 360, 34, 100);
}

function leaveHello() {
  const id = omni.active?.id;
  if (id && omni.active?.url === "violet:hello") send("close", { id });
  step = 0;
}
