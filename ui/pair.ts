/** Две страницы рядом: полосы, куда бросают вкладку, граница между страницами и полоска над открытой. */
const pairOf = (id: number) => state?.pairs.find((p) => p[0] === id || p[1] === id);
const sited = (t?: Tab | null) => !!t && !t.inner && !t.blank;
/** Выбор страницы, которая встанет рядом с этой вкладкой */
function pairMenu(id: number) {
  const row = rows.get(id), list = omni.tabs.filter((t) => t.id !== id && sited(t)), mate = pairOf(id)?.slice(0, 2).find((n) => n !== id);
  if (!row) return;
  popMenu(row, [
    el("div", "say", list.length ? "Какую страницу поставить рядом?" : "Открой ещё один сайт, и его можно будет поставить рядом"),
    ...(list.length ? [el("hr")] : []),
    ...list.map((t) => {
      const b = item("split", t.title || pretty(t.url), "", () => send("pair", { id, text: "left", with: t.id }), t.id === mate);
      b.firstElementChild!.replaceWith(siteIcon(t.url, t.icon));
      b.title = t.url;
      return b;
    }),
  ]);
}
/** Есть ли с чем поставить эту вкладку рядом */
const canPair = (id: number) => sited(omni.active) && sited(omni.tabs.find((t) => t.id === id)) && (omni.active!.id !== id || omni.tabs.some((t) => t.id !== id && sited(t)));
/** Верх страницы: те же числа, что TOP и BAR в src/app.rs */
const pageTop = () => ($("bar").classList.contains("off") ? 44 : 76);

const sides = (["left", "right"] as const).map((side) => {
  const e = el("div", "side-drop");
  e.hidden = true;
  e.append(svg("split"), el("span", "", side === "left" ? "Сюда, слева" : "Сюда, справа"));
  e.ondragenter = e.ondragover = (ev) => { ev.preventDefault(); e.classList.add("over"); };
  e.ondragleave = () => e.classList.remove("over");
  e.ondrop = (ev) => { ev.preventDefault(); if (dragged) send("pair", { id: dragged, text: side }); dragged = 0; offerSides(false); };
  document.body.append(e);
  return { side, e };
});
let offered = false;

/** Показывает полосы по краям страницы, пока над ней несут вкладку */
function offerSides(on: boolean) {
  if (on === offered || (on && deskIs !== "off")) return;
  offered = on;
  const top = pageTop() + 12, w = Math.min(190, innerWidth * .24), h = innerHeight - top - 12;
  for (const { side, e } of sides) {
    e.classList.remove("over");
    if (!on) { hole(side); setTimeout(() => { if (!offered) e.hidden = true; }, 260); continue; }
    const x = side === "left" ? 12 : innerWidth - w - 12;
    Object.assign(e.style, { left: `${x}px`, top: `${top}px`, width: `${w}px`, height: `${h}px` });
    e.hidden = false;
    hole(side, { x, y: top, w, h });
  }
}
// Над сайтом вкладку ведут уже мимо нас: там своё окно, и события мыши получает оно. Поэтому полосы появляются,
// когда вкладка ушла с верхней полосы, и прячутся, когда она вернулась
let gone = 0, lastY = 0;
document.addEventListener("dragover", (e) => {
  if (!dragged) return;
  clearTimeout(gone);
  lastY = e.clientY;
  offerSides(e.clientY > pageTop() && canPair(dragged));
});
document.addEventListener("dragleave", () => {
  clearTimeout(gone);
  // Вверх, за край окна, уносят не за этим
  if (dragged && lastY > 12) gone = window.setTimeout(() => { if (dragged && canPair(dragged)) offerSides(true); }, 50);
});

// ---- граница

const split = el("div"), markLine = el("i");
split.id = "split";
markLine.id = "here";
split.tabIndex = 0;
split.setAttribute("role", "separator");
split.setAttribute("aria-label", "Граница между страницами");
split.title = "Тяни, чтобы изменить ширину. Двойной щелчок — поровну";
split.append(el("i"));
split.hidden = markLine.hidden = true;
document.body.append(split, markLine);
let parted = .5, pulling = false, asking = 0;
const SIDE_GAP = 8;

function putSplit() {
  const w = innerWidth - SIDE_GAP, l = Math.round(w * parted), left = pairOf(omni.active?.id ?? 0)?.[0] === omni.active?.id;
  split.style.left = `${l}px`;
  split.setAttribute("aria-valuenow", String(Math.round(parted * 100)));
  split.style.top = `${pageTop()}px`;
  Object.assign(markLine.style, { top: `${pageTop()}px`, left: `${left ? 0 : l + SIDE_GAP}px`, width: `${left ? l : w - l}px` });
}
function setShare(v: number) {
  parted = Math.max(.2, Math.min(.8, v));
  putSplit();
  // Страницы перестраиваются не чаще раза за кадр
  if (!asking) asking = requestAnimationFrame(() => { asking = 0; send("part", { v: parted }); });
}
split.onpointerdown = (e) => { if (e.button) return; pulling = true; split.setPointerCapture(e.pointerId); split.classList.add("held"); };
split.onpointermove = (e) => { if (pulling) setShare((e.clientX - SIDE_GAP / 2) / (innerWidth - SIDE_GAP)); };
split.onpointerup = split.onpointercancel = () => { pulling = false; split.classList.remove("held"); };
split.ondblclick = () => setShare(.5);
split.onkeydown = (e) => { const d = { ArrowLeft: -.02, ArrowRight: .02 }[e.key]; if (d) { e.preventDefault(); setShare(parted + d); } };
addEventListener("resize", () => { if (!split.hidden) { markLine.classList.add("now"); putSplit(); requestAnimationFrame(() => markLine.classList.remove("now")); } });

function drawPair(s: State) {
  const on = s.beside !== null && omni.active, p = on && pairOf(s.active!);
  if (!p) { split.hidden = markLine.hidden = true; return; }
  if (!pulling && !asking) parted = p[2];
  const fresh = split.hidden;
  if (fresh) markLine.classList.add("now");
  split.hidden = markLine.hidden = false;
  putSplit();
  if (fresh) {
    if (moving()) { play(split, [{ transform: "scaleY(.3)", opacity: 0 }, {}], 320); play(markLine, [{ transform: "scaleX(0)" }, {}], 320); }
    requestAnimationFrame(() => markLine.classList.remove("now"));
  }
}
