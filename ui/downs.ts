/** Загрузки: кнопка с кольцом, список под ней и сообщение, когда файл готов. */
interface Down { id: number; name: string; from: string; total: number; got: number; left: number | null; why: string; gone: boolean; again: boolean; step: "run" | "pause" | "done" | "fail" }

let downs: Down[] = [];
const down = (text: string, id = 0) => send("down", { text, id });

const KINDS: [string, RegExp][] = [
  ["image", /^(jpe?g|png|gif|webp|svg|bmp|avif|heic|ico|tiff?|psd)$/], ["film", /^(mp4|mkv|webm|avi|mov|wmv|m4v)$/], ["sound", /^(mp3|wav|flac|ogg|m4a|aac|opus)$/],
  ["zip", /^(zip|rar|7z|tar|gz|xz|bz2|iso|cab)$/], ["app", /^(exe|msi|msix|bat|cmd|appx|apk)$/], ["text", /^(pdf|docx?|xlsx?|pptx?|txt|md|rtf|odt|csv|epub|fb2)$/],
];
const kind = (name: string) => { const ext = name.split(".").at(-1)!.toLowerCase(); return KINDS.find(([, r]) => r.test(ext))?.[0] ?? "file"; };

function size(n: number) {
  const units = ["Б", "КБ", "МБ", "ГБ"];
  let i = 0;
  while (n >= 1000 && i < 3) { n /= 1024; i++; }
  return `${n.toLocaleString("ru", { maximumFractionDigits: i > 1 && n < 100 ? 1 : 0 })} ${units[i]}`;
}
const wait = (s: number) => s < 60 ? `${s} с` : s < 3600 ? `${Math.round(s / 60)} мин` : `${Math.round(s / 3600)} ч`;
const share = (d: Down) => d.total > 0 ? Math.min(1, d.got / d.total) : 0;

function downSay(d: Down) {
  if (d.step === "fail") return d.why;
  if (d.step === "done") return d.gone ? "Файл удалён или перемещён" : [size(d.got), d.from].filter(Boolean).join(" · ");
  const part = d.total > 0 ? `${size(d.got)} из ${size(d.total)}` : size(d.got);
  return d.step === "pause" ? `Пауза · ${part}` : d.left ? `${part} · ещё ${wait(d.left)}` : part;
}

/** Длинное имя сокращается в середине: расширение файла всегда видно */
function fileName(name: string) {
  const b = el("b", "file"), long = name.length > 29;
  b.append(el("span", "cut", long ? `${name.slice(0, 17).trimEnd()}…` : name), el("span", "", long ? name.slice(-10) : ""));
  return b;
}

function mini(icon: string, name: string, run: () => void) {
  const b = el("button", "tiny");
  b.title = name;
  b.setAttribute("aria-label", name);
  b.append(svg(icon));
  b.onclick = run;
  return b;
}

function downRow(d: Down) {
  const row = el("div", "extra down"), b = el("button", "row"), icon = el("span", "icon"), text = el("span", "name"), bar = el("i", "bar");
  row.dataset.key = String(d.id);
  icon.append(svg(kind(d.name)));
  bar.append(el("i"));
  text.append(fileName(d.name), el("small", "cut"), bar);
  b.append(icon, text);
  b.onclick = () => { closeMenu(); down("open", d.id); };
  row.append(b, el("span", "minis"));
  fillDown(row, d);
  return row;
}

/** Обновляет строку на месте; кнопки меняются, только когда загрузка перешла в другое состояние */
function fillDown(row: HTMLElement, d: Down) {
  const b = row.querySelector<HTMLButtonElement>(".row")!, say = row.querySelector("small")!, was = row.dataset.step, now = `${d.step}${d.gone}`;
  if (say.textContent !== downSay(d)) say.textContent = downSay(d);
  row.style.setProperty("--share", String(share(d)));
  if (was === now) return;
  row.dataset.step = now;
  row.className = `extra down ${d.step}`;
  if (was) swapIn(say);
  b.disabled = d.step !== "done" || d.gone;
  b.title = d.step === "done" && !d.gone ? `Открыть ${d.name}` : d.name;
  const drop = mini("stop", "Убрать из списка", () => down("drop", d.id)), cancel = mini("stop", "Отменить", () => down("cancel", d.id));
  const minis = row.querySelector(".minis")!;
  minis.replaceChildren(...{
    run: [mini("pause", "Пауза", () => down("pause", d.id)), cancel],
    pause: [mini("play", "Продолжить", () => down("resume", d.id)), cancel],
    done: [...(d.gone ? [] : [mini("folder", "Показать в папке", () => down("folder", d.id))]), drop],
    fail: [...(d.again ? [mini("reload", "Попробовать снова", () => down("again", d.id))] : []), drop],
  }[d.step]);
  if (was) [...minis.children].forEach(swapIn);
}

const downBox = () => $("menu").hidden ? null : document.getElementById("downs");
const downEmpty = () => el("div", "empty", "Здесь будут скачанные файлы");
const fillBox = () => downs.length ? downs.map(downRow) : [downEmpty()];

function downMenu() {
  const box = el("div"), clear = item("stop", "Очистить список", "", () => {});
  box.id = "downs";
  box.append(...fillBox());
  clear.onclick = () => down("clear");
  clear.id = "clear";
  (clear as HTMLButtonElement).disabled = !downs.some((d) => d.step === "done" || d.step === "fail");
  $("down").classList.remove("new");
  popMenu($($("down").hidden ? "more" : "down"), [box, el("hr"), item("folder", "Открыть папку загрузок", "", () => down("dir")), clear]);
}

let following = 0;
/** Пока список меняет высоту, вырез в странице идёт за ним */
function followMenu() {
  const end = performance.now() + 420, run = ++following;
  const step = () => {
    if (run !== following || $("menu").hidden) return;
    const r = $("menu").getBoundingClientRect(), h = { x: r.x, y: r.y, w: r.width, h: r.height };
    holes.set("menu", h);
    send("hole", { text: "menu", ...h });
    if (performance.now() < end) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

/** Обновляет открытый список: строки на месте, лишние уходят, новые въезжают */
function refreshDowns() {
  const box = downBox();
  if (!box) return;
  (document.getElementById("clear") as HTMLButtonElement).disabled = !downs.some((d) => d.step === "done" || d.step === "fail");
  const old = [...box.querySelectorAll<HTMLElement>(".down:not([inert])")];
  if (old.map((e) => e.dataset.key).join() === downs.map((d) => d.id).join()) { downs.forEach((d, i) => fillDown(old[i], d)); return; }
  const look = () => snap(box, ".down:not([inert]), .empty:not([inert])", (e) => e.dataset.key ?? "empty"), before = look();
  box.replaceChildren(...downs.map((d) => { const e = old.find((e) => e.dataset.key === String(d.id)); if (e) fillDown(e, d); return e ?? downRow(d); }), ...(downs.length ? [] : [downEmpty()]));
  settle(box, before, look());
  followMenu();
}

/** Кнопка появляется с первой загрузкой; кольцо вокруг стрелки показывает, сколько уже скачано */
function drawDown(used: boolean) {
  const b = $("down"), live = downs.filter((d) => d.step === "run" || d.step === "pause"), known = live.filter((d) => d.total > 0);
  const total = known.reduce((s, d) => s + d.total, 0), got = known.reduce((s, d) => s + d.got, 0);
  b.classList.toggle("busy", live.length > 0);
  b.classList.toggle("blind", live.length > 0 && !total);
  b.classList.toggle("wait", live.length > 0 && live.every((d) => d.step === "pause"));
  if (live.length) { b.style.setProperty("--share", String(total ? Math.min(1, got / total) : .25)); b.classList.remove("new"); }
  b.title = live.length ? `Скачивается: ${live.length}${total ? ` · ${Math.floor(got / total * 100)}%` : ""}` : "Загрузки (Ctrl+J)";
  if (b.dataset.shown === String(used)) return;
  const first = !b.dataset.shown;
  b.dataset.shown = String(used);
  b.getAnimations().forEach((a) => a.cancel());
  const wide = [{ width: "0px", opacity: 0, marginRight: "-2px" }, { width: "26px", opacity: 1, marginRight: "0px" }];
  if (used) { b.hidden = false; if (moving()) play(b, wide, 300); }
  else if (first || !moving()) b.hidden = true;
  else b.animate(wide.reverse(), { duration: 220, easing: EASE }).onfinish = () => { b.hidden = true; };
}

/** Говорит, куда лететь скачанному: середина кнопки на её будущем месте и цвета темы */
function aimDown() {
  const b = $("down"), grow = b.getAnimations();
  // Кнопка могла только что появиться и ещё раздвигается: меряем её уже раскрытой
  const at = grow.map((a) => a.currentTime);
  grow.forEach((a) => { a.currentTime = Number(a.effect!.getComputedTiming().endTime) - 1; });
  const r = (b.hidden ? $("more") : b).getBoundingClientRect();
  grow.forEach((a, i) => { a.currentTime = at[i]; });
  const pen = new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true })!, css = getComputedStyle(document.documentElement);
  const rgb = (name: string) => { pen.fillStyle = css.getPropertyValue(name).trim(); pen.fillRect(0, 0, 1, 1); return [...pen.getImageData(0, 0, 1, 1).data.slice(0, 3)]; };
  send("fly", { x: r.x + r.width / 2, y: r.y + r.height / 2, back: rgb("--accent"), ink: rgb("--on-accent") });
}

/** Файл долетел: кнопка его ловит */
function catchDown() {
  if (moving()) play($("down").querySelector("svg")!, [{ transform: "none" }, { transform: "translateY(4px) scale(.8)", offset: .25 }, { transform: "translateY(-2px) scale(1.18)", offset: .6 }, { transform: "none" }], 420);
}

function gotDowns(m: { list: Down[]; open: boolean; used: boolean; end: Down | null }) {
  downs = m.list;
  drawDown(m.used);
  if (m.open) { if (downBox()) closeMenu(); else downMenu(); return; }
  refreshDowns();
  const d = m.end;
  if (!d || downBox()) return;
  $("down").classList.add("new");
  const name = d.name.length > 44 ? `${d.name.slice(0, 30)}…${d.name.slice(-12)}` : d.name;
  if (d.step === "done") notice(`Скачано: ${name}`, ["Открыть", () => down("open", d.id)]);
  else notice(`${d.why}: ${name}`, d.again ? ["Ещё раз", () => down("again", d.id)] : undefined);
}

/** Закрывают окно, а загрузка ещё идёт */
function stayMenu(n: number) {
  popMenu($("quit"), [
    el("div", "say", `Ещё не скачано: ${times(n, ["файл", "файла", "файлов"])}. Если закрыть Lumi, загрузка прервётся.`),
    el("hr"),
    item("down", "Подождать", "", () => {}),
    item("stop", "Всё равно закрыть", "", () => send("quit", { sure: true })),
  ]);
}

{
  const b = $("down"), ring = svg("clock"), ns = "http://www.w3.org/2000/svg";
  ring.classList.add("round");
  ring.replaceChildren(...["base", "run"].map((cls) => { const e = document.createElementNS(ns, "circle"); for (const [k, v] of Object.entries({ class: cls, cx: 8, cy: 8, r: 7, pathLength: 1 })) e.setAttribute(k, String(v)); return e; }));
  b.append(ring);
  b.onclick = () => { if (!menuAgain(b)) down("list"); };
}
