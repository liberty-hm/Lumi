/** Вопросы сайтов, поиск по странице, масштаб и обновление. */
interface Talk { n: number; kind: "allow" | "alert" | "confirm" | "prompt" | "leave" | "login" | "save" | "draft"; from: string; known?: boolean; say?: string; text?: string; open?: boolean; many?: boolean }

const svgSpan = (name: string) => { const s = el("span", "good"); s.append(svg(name)); return s; };

// ---- вопросы сайтов

let talking: Talk | null = null;

/** Показывает вопрос открытой вкладки. Щелчок мимо его не закрывает: страница ждёт ответа */
function drawTalk(a: Talk | null) {
  if (a?.n === talking?.n) return;
  const box = $<HTMLFormElement>("talk"), was = talking;
  talking = a;
  if (was) popLeaves("talk");
  if (!a) return;
  const reply = (yes: boolean, more: object = {}) => { if (talking?.n !== a.n) return; talking = null; popLeaves("talk"); send("ask", { id: a.n, yes, hush: !!hush?.checked, ...more }); };
  const go = (text: string, run: () => void, main = false) => { const b = button(text, run, main ? "main part" : "part") as HTMLButtonElement; b.type = "button"; return b; };
  const head = el("div", "from part"), side = el("div", "acts"), fields: HTMLInputElement[] = [];
  head.append(siteIcon(omni.active?.url ?? "", omni.active?.icon), el("b", "cut", a.from || "Эта страница"));
  let hush: HTMLInputElement | null = null, yes = () => reply(true), no = () => reply(false);
  const say = el("p", "part", { draft: a.open ? "Здесь остался недописанный текст. Если закрыть Lumi, он пропадёт." : "Здесь остался недописанный текст. Если закрыть вкладку, он пропадёт.", save: a.known ? "Пароль изменился. Обновить сохранённый?" : "Сохранить пароль для этого сайта?", allow: `Просит доступ: ${a.say}`, leave: "Уйти со страницы? Введённое на ней может не сохраниться", login: a.open ? "Просит имя и пароль. Соединение не защищено, пароль могут увидеть по дороге" : "Просит имя и пароль" }[a.kind as string] ?? a.say);
  const parts: HTMLElement[] = [head, say];
  if (a.kind === "prompt") { fields.push(field("Ответ", "text", a.text)); yes = () => reply(true, { value: fields[0].value }); }
  if (a.kind === "login") { fields.push(field("Имя"), field("Пароль", "password")); yes = () => reply(true, { value: fields[0].value, password: fields[1].value }); }
  if (a.kind === "save") { fields.push(field("Имя или почта", "text", a.text)); yes = () => reply(true, { value: fields[0].value }); }
  fields.forEach((f) => f.classList.add("part"));
  parts.push(...fields);
  if (a.many) {
    const l = el("label", "hush part");
    hush = document.createElement("input");
    hush.type = "checkbox";
    l.append(hush, "Больше не показывать на этой странице");
    parts.push(l);
  }
  if (a.kind === "allow") side.append(go("Разрешить", () => reply(true, { keep: true }), true), go("Один раз", () => reply(true)), go("Запретить", () => reply(false, { keep: true })));
  else if (a.kind === "save") side.append(go(a.known ? "Обновить" : "Сохранить", yes, true), go("Не сейчас", no), go("Никогда", () => reply(false, { never: true })));
  else if (a.kind === "draft") side.append(go("Остаться", no, true), go(a.open ? "Закрыть Lumi" : "Закрыть вкладку", yes));
  else if (a.kind === "alert") side.append(go("Понятно", yes, true));
  else side.append(go({ leave: "Уйти", login: "Войти" }[a.kind as string] ?? "Да", yes, true), go(a.kind === "leave" ? "Остаться" : "Отмена", no));
  parts.push(side);
  box.replaceChildren(...parts);
  box.onsubmit = (e) => { e.preventDefault(); if (a.kind !== "draft") yes(); };
  box.onkeydown = (e) => {
    if (e.key === "Escape") { e.preventDefault(); no(); }
    else if (e.key === "Enter" && e.target instanceof HTMLInputElement && e.target.type !== "checkbox") { e.preventDefault(); yes(); }
  };
  box.hidden = false;
  box.style.left = `${Math.round($("guide").getBoundingClientRect().left)}px`;
  const r = box.getBoundingClientRect();
  hole("talk", { x: r.x, y: r.y, w: r.width, h: r.height });
  if (moving()) {
    if (!throughHole()) play(box, [{ clipPath: SHUT }, { clipPath: OPEN }], 170);
    cascade(box.querySelectorAll(".part"), [{ transform: "translateY(10px)", opacity: 0 }, {}], 260, 26, throughHole() ? 30 : 0);
  }
  // Вопросы о доступе и пароле не отбирают клавиатуру у страницы
  if (a.kind !== "allow" && a.kind !== "save") { const f = fields[0] ?? side.querySelector("button")!; f.focus(); fields[0]?.select(); }
}

// ---- поиск по странице: на время занимает место адресной строки

const whatField = $<HTMLInputElement>("what");
let seekUrl = "", seekTimer = 0;
const seeking = () => !$("seek").hidden;
const bare = (url: string) => url.split("#")[0];

function swapGuide(from: HTMLElement, to: HTMLElement) {
  const wide = from.offsetWidth;
  from.hidden = true;
  to.hidden = false;
  if (moving()) play(to, [{ width: `${wide}px` }, { width: `${to.offsetWidth}px` }], 320);
}

function openSeek() {
  if (!omni.active || omni.active.inner) { document.querySelector<HTMLInputElement>("#inner input[type=search], #inner input.find, #inner input[type=text]")?.focus(); return; }
  closeMenu();
  if (!seeking()) { urlField.blur(); resetFields(); swapGuide($("address"), $("seek")); seekUrl = bare(omni.active.url); hits(0, 0); if (whatField.value) seek(); }
  whatField.focus();
  whatField.select();
}

function closeSeek(back = true) {
  if (!seeking()) return;
  clearTimeout(seekTimer);
  send("find", { go: "stop" });
  swapGuide($("seek"), $("address"));
  if (back) send("unfocus");
}

const seek = () => { clearTimeout(seekTimer); seekTimer = window.setTimeout(() => { if (seeking()) send("find", { text: whatField.value, go: "new" }); if (!whatField.value) hits(0, 0); }, 120); };
const seekNext = (on: boolean) => { if (!seeking()) openSeek(); else if (whatField.value) send("find", { go: on ? "next" : "back" }); };

function hits(n: number, at: number) {
  const none = !n && !!whatField.value;
  $("hits").textContent = !whatField.value ? "" : n > 0 ? `${Math.max(1, at)} из ${n}` : "нет";
  $("seek").classList.toggle("none", none);
  for (const b of ["prev", "next"]) $<HTMLButtonElement>(b).disabled = n < 1;
}

whatField.oninput = seek;
whatField.onkeydown = (e) => {
  if (e.key === "Escape") closeSeek();
  else if (e.key === "Enter") seekNext(!e.shiftKey);
  else return;
  e.preventDefault();
};
$("prev").onclick = () => seekNext(false);
$("next").onclick = () => seekNext(true);
$("unseek").onclick = () => closeSeek();

// ---- масштаб

function drawScale(z: number) {
  const b = $("scale"), text = `${z}%`;
  if (b.textContent !== text && z !== 100) { b.textContent = text; if (!b.hidden) swapIn(b); }
  b.hidden = z === 100 || !omni.active || omni.active.inner;
  const now = document.getElementById("percent");
  if (now && now.textContent !== text) { now.textContent = text; swapIn(now); }
}
$("scale").onclick = (e) => { e.preventDefault(); send("zoom"); };

function zoomRow(page: boolean) {
  const row = el("div", "extra zoom"), name = el("div", "row"), now = el("button", "percent", `${page ? shared!.zoom : 100}%`);
  now.id = "percent";
  now.title = "Вернуть 100%";
  now.onclick = () => send("zoom");
  name.append(svg("search"), el("span", "name", "Масштаб"));
  row.append(name, mini("min", "Мельче (Ctrl+−)", () => send("zoom", { text: "out" })), now, mini("plus", "Крупнее (Ctrl++)", () => send("zoom", { text: "in" })));
  row.inert = !page;
  return row;
}

// ---- обновление

function freshSide(g: Shared): HTMLElement[] {
  const f = g.fresh;
  if (!f.on) return [];
  if (f.ready) return [button(`Обновить до ${f.ready}`, () => send("update", { text: "go" }), "main")];
  const b = button(f.busy ? "Проверяю…" : "Проверить обновления", () => send("update", { text: "look" })) as HTMLButtonElement;
  b.disabled = f.busy;
  return [...(f.say && !f.busy ? [el("small", "said", f.say)] : []), b];
}

/** Приходит с каждым состоянием окна */
function drawAsks(s: Shared, switched: boolean) {
  if (seeking() && (switched || !omni.active || omni.active.inner || bare(omni.active.url) !== seekUrl)) closeSeek(false);
  drawScale(s.zoom);
  drawTalk(s.ask);
}
addEventListener("resize", () => { if (talking) { const r = $("talk").getBoundingClientRect(); hole("talk", { x: r.x, y: r.y, w: r.width, h: r.height }); } });
