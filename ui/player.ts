/** Пульт под вкладкой с музыкой: показывается, когда навели на неё мышь или крутят над ней колесо. */
interface Playing { id: number; media: boolean; title: string; artist: string; art: string; playing: boolean; prev: boolean; next: boolean; time: number; length: number; volume: boolean }

const arts = new Map<string, string>(), louds = new Map<number, { v: number; at: number }>();
let playerWant = 0, playerId = 0, playerIn = 0, playerOut = 0, playerAsk = 0, playerNow: Playing | null = null;

const playerBox = () => $("menu").hidden ? null : $("menu").querySelector<HTMLElement>(".player");
const play1 = (id: number, text: string, v = 0) => send("play", { id, text, v });
const clockOf = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
/** Громкость вкладки: пока крутят, верим своему числу, а не тому, что ещё в пути */
function loudOf(id: number) { const l = louds.get(id); return l && performance.now() - l.at < 800 ? l.v : omni.tabs.find((t) => t.id === id)?.loud ?? 1; }

function setLoud(id: number, v: number) {
  v = Math.round(Math.min(1, Math.max(0, v)) * 100) / 100;
  louds.set(id, { v, at: performance.now() });
  const row = rows.get(id);
  if (row) row.dataset.loud = String(v);
  play1(id, "volume", v);
}

/** Вешает пульт на вкладку */
function playerOn(row: HTMLElement, id: number) {
  const sounds = () => omni.tabs.find((t) => t.id === id)?.played;
  row.addEventListener("pointerenter", (e) => {
    clearTimeout(playerOut); clearTimeout(playerIn);
    if (!sounds() || e.buttons) return;
    playerIn = window.setTimeout(() => { if (!$("menu").hidden && !playerBox()) return; playerWant = id; play1(id, "state"); }, playerBox() ? 120 : 320);
  });
  row.addEventListener("pointerleave", playerLeaves);
  row.addEventListener("wheel", (e) => {
    if (!sounds() || !e.deltaY || e.ctrlKey) return;
    e.preventDefault(); e.stopPropagation();
    clearTimeout(playerIn);
    if (!$("menu").hidden && !playerBox()) return;
    playerWant = id;
    setLoud(id, loudOf(id) - Math.sign(e.deltaY) * Math.min(.05, Math.abs(e.deltaY) / 2000));
  }, { passive: false });
}

function playerLeaves() {
  clearTimeout(playerIn); clearTimeout(playerOut);
  playerWant = 0;
  // Между вкладкой и пультом есть зазор: даём время его пройти, а тянущего ползунок не прерываем
  playerOut = window.setTimeout(() => { const b = playerBox(); if (b?.querySelector("input:active")) playerLeaves(); else if (b) closeMenu(); }, 300);
}

function gotPlay(m: Playing) {
  const box = playerBox();
  if (box && playerId === m.id) { playerNow = m; drawPlayer(box); return; }
  if (playerWant !== m.id || !m.media || (!$("menu").hidden && !box)) return;
  const row = rows.get(m.id);
  if (!row) return;
  playerId = m.id; playerNow = m;
  const fresh = makePlayer(m.id);
  drawPlayer(fresh);
  const r = row.getBoundingClientRect(), edge = $("strip").getBoundingClientRect().bottom;
  popMenu(row, [fresh], r.left - 30, Math.round(edge));
  fuse(row, m.id);
  clearInterval(playerAsk);
  playerAsk = window.setInterval(() => { if (playerBox() && playerId === m.id) play1(m.id, "state"); else clearInterval(playerAsk); }, 1000);
}

/** Вкладка и пульт — одно целое: под вкладкой вырастает перемычка того же цвета и плавно расходится в пульт */
let fused = 0, fusedAt = "";
const placeOf = (row: HTMLElement) => { const r = row.getBoundingClientRect(); return `${Math.round(r.left)} ${Math.round(r.width)}`; };
function fuse(row: HTMLElement, id: number) {
  $("neck")?.remove();
  const ns = "http://www.w3.org/2000/svg", r = row.getBoundingClientRect(), list = $("tabs").getBoundingClientRect(), menu = $("menu").getBoundingClientRect();
  const left = Math.max(r.left, list.left), right = Math.min(r.right, list.right), top = r.bottom, h = menu.top - top, w = right - left;
  // Скругление наружу не шире, чем пульт выступает за вкладку
  const a = Math.max(0, Math.min(14, left - menu.left - 16)), b = Math.max(0, Math.min(14, menu.right - right - 16)), s = document.createElementNS(ns, "svg");
  s.id = "neck";
  s.style.width = `${w + a + b}px`; s.style.height = `${h + 1}px`;
  s.style.left = `${left - a}px`; s.style.top = `${top}px`;
  const side = `M${a + .5} 0C${a + .5} ${h * .6} ${a * .6} ${h + .5} 0 ${h + .5}`, other = `M${a + w - .5} 0C${a + w - .5} ${h * .6} ${a + w + b * .4} ${h + .5} ${a + w + b} ${h + .5}`;
  const path = (d: string, cls: string) => { const e = document.createElementNS(ns, "path"); e.setAttribute("d", d); e.setAttribute("class", cls); s.append(e); };
  path(`${side}V${h + 1}H${a + w + b}V${h + .5}C${a + w + b * .4} ${h + .5} ${a + w - .5} ${h * .6} ${a + w - .5} 0Z`, "body");
  path(side, "edge"); path(other, "edge");
  s.onpointerenter = () => { clearTimeout(playerOut); };
  s.onpointerleave = playerLeaves as () => void;
  document.body.append(s);
  fused = id; fusedAt = placeOf(row);
  row.classList.add("fused");
  if (moving()) play(s, [{ clipPath: "inset(0 0 100% 0)" }, { clipPath: "inset(0 0 0 0)" }], 110);
}
function unfuse() {
  const s = $("neck"), row = rows.get(fused);
  if (!s) return;
  s.id = "";
  s.classList.add("neck");
  fused = 0;
  const end = () => { s.remove(); if (row && fused !== playerId) row.classList.remove("fused"); };
  if (!moving()) { end(); return; }
  // Сначала втягивается пульт, за ним перемычка
  s.animate([{ clipPath: "inset(0 0 0 0)" }, { clipPath: "inset(0 0 100% 0)" }], { duration: 110, delay: 130, easing: "ease-in", fill: "both" }).onfinish = end;
}

function makePlayer(id: number) {
  const box = el("div", "player"), song = el("div", "offer song"), name = el("span", "name"), keys = el("span", "keys"), line = el("div", "offer line-of"), bar = el("div", "track"), vol = el("div", "offer loud");
  name.append(el("b", "cut"), el("small", "cut"));
  const act = (icon: string, title: string, text: string) => {
    const b = el("button", `key ${text}`);
    b.title = title; b.setAttribute("aria-label", title); b.append(svg(icon));
    // Сайту нужно время, чтобы сменить песню
    b.onclick = () => { play1(id, text); setTimeout(() => play1(id, "state"), 350); };
    return b;
  };
  keys.append(act("prev", "Предыдущая", "prev"), act("play", "Играть", "toggle"), act("next", "Следующая", "next"));
  song.append(el("span", "art"), name, keys);
  bar.append(el("i"));
  bar.onclick = (e) => { const r = bar.getBoundingClientRect(); play1(id, "seek", Math.min(1, Math.max(0, (e.clientX - r.left) / r.width))); };
  line.append(el("small", "now"), bar, el("small", "end"));
  const mute = el("button", "key hush");
  mute.onclick = () => send("tab", { id, text: "mute" });
  const pull = slider("Громкость вкладки", 0, 100, 1, Math.round(loudOf(id) * 100), (v) => setLoud(id, v / 100), () => {});
  vol.append(mute, pull);
  box.append(song, line, vol);
  box.onpointerenter = () => { clearTimeout(playerOut); };
  box.onpointerleave = playerLeaves;
  box.addEventListener("wheel", (e) => { e.preventDefault(); if (e.deltaY) setLoud(id, loudOf(id) - Math.sign(e.deltaY) * Math.min(.05, Math.abs(e.deltaY) / 2000)); }, { passive: false });
  return box;
}

function drawPlayer(box: HTMLElement) {
  const m = playerNow!, t = omni.tabs.find((t) => t.id === m.id);
  if (!t) return;
  // Вкладка сдвинулась — контур уже не сойдётся
  if (fused === t.id && placeOf(rows.get(t.id)!) !== fusedAt) { closeMenu(); return; }
  const put = (sel: string, text: string) => { const e = box.querySelector(sel)!; if (e.textContent !== text) { const had = e.textContent; e.textContent = text; if (had && !/now|end/.test(sel)) swapIn(e); } };
  const key = (sel: string, name: string, title: string) => { const b = box.querySelector<HTMLElement>(sel)!; if (b.dataset.icon !== name) { const had = b.dataset.icon; b.dataset.icon = name; b.title = title; b.setAttribute("aria-label", title); b.replaceChildren(svg(name)); if (had) swapIn(b.firstElementChild!); } };
  put(".name b", m.title || t.title || site(t.url));
  put(".name small", m.artist || site(t.url));
  key(".toggle", m.playing ? "pause" : "play", m.playing ? "Пауза" : "Играть");
  key(".hush", t.muted ? "mute" : "sound", t.muted ? "Включить звук" : "Выключить звук");
  for (const k of ["prev", "next"] as const) box.querySelector<HTMLElement>(`.key.${k}`)!.hidden = !m.prev && !m.next || !m[k] && !(m.prev && m.next);
  box.querySelector<HTMLElement>(".line-of")!.hidden = !m.length;
  put(".now", clockOf(m.time)); put(".end", clockOf(m.length));
  box.querySelector<HTMLElement>(".track i")!.style.scale = `${m.length ? m.time / m.length : 0} 1`;
  box.querySelector<HTMLElement>(".loud .side")!.inert = !m.volume;
  const input = box.querySelector<HTMLInputElement>(".loud input")!, v = String(Math.round(loudOf(m.id) * 100));
  if (input.value !== v && !input.matches(":active")) { input.value = v; input.parentElement!.style.setProperty("--p", String(+v / 100)); box.querySelector("output")!.textContent = `${v}%`; }
  const art = box.querySelector<HTMLElement>(".art")!, data = arts.get(m.art) || "";
  if (m.art && !arts.has(m.art)) { arts.set(m.art, ""); if (arts.size > 20) arts.delete(arts.keys().next().value!); send("art", { text: m.art }); }
  const want = data || "site";
  if (art.dataset.src !== want) {
    const had = art.dataset.src;
    art.dataset.src = want;
    if (data) { const i = new Image(); i.alt = ""; i.onload = () => { if (art.dataset.src !== want) return; art.replaceChildren(i); if (had) swapIn(i); }; i.src = data; }
    else art.replaceChildren(siteIcon(t.url, t.icon));
  }
}

function gotArt(m: { text: string; data: string }) {
  arts.set(m.text, m.data);
  const box = playerBox();
  if (box && m.data && playerNow?.art === m.text) drawPlayer(box);
}
