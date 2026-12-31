/** Перестановка плиток стартового экрана: взятая едет за мышью, соседи расступаются. */
interface Lift { e: HTMLElement; id: number; x: number; y: number; left: number; top: number; slots: { x: number; y: number }[]; order: HTMLElement[]; into: HTMLElement | null }

let lifted: Lift | null = null, press: { e: HTMLElement; id: number; x: number; y: number } | null = null;
const sitesBox = $("sites");
const tilesNow = () => ([...sitesBox.children] as HTMLElement[]).filter((e) => !e.inert && e.dataset.place);

/** Ставит взятую плитку под мышь, где бы ни было её место в ряду */
function carry(l: Lift, x: number, y: number) {
  l.e.style.transform = `translate(${l.left + x - l.x - l.e.offsetLeft}px, ${l.top + y - l.y - l.e.offsetTop}px)`;
}

/** Меняет порядок; соседи едут оттуда, где видны сейчас, даже если ещё не доехали */
function reorder(l: Lift, list: HTMLElement[]) {
  const others = list.filter((e) => e !== l.e), was = others.map((e) => e.getBoundingClientRect());
  const after = [...sitesBox.children].filter((e) => !(e as HTMLElement).dataset.place);
  others.forEach((e) => e.getAnimations().forEach((a) => a.cancel()));
  sitesBox.append(...list, ...after);
  if (moving()) others.forEach((e, i) => {
    const r = e.getBoundingClientRect(), x = was[i].left - r.left, y = was[i].top - r.top;
    if (Math.abs(x) + Math.abs(y) > .5) play(e, [{ transform: `translate(${x}px, ${y}px)` }, { transform: "none" }], 300);
  });
}

function liftTile(e: HTMLElement, id: number, x: number, y: number): Lift {
  const order = tilesNow();
  e.getAnimations().forEach((a) => a.cancel());
  e.classList.add("lifted");
  sitesBox.classList.add("moving");
  sitesBox.setPointerCapture(id);
  return { e, id, x, y, left: e.offsetLeft, top: e.offsetTop, slots: order.map((o) => ({ x: o.offsetLeft, y: o.offsetTop })), order, into: null };
}

function moveTile(l: Lift, x: number, y: number) {
  const left = l.left + x - l.x, top = l.top + y - l.y, far = (p: { x: number; y: number }) => Math.hypot(p.x - left, p.y - top);
  const list = tilesNow();
  // Над серединой папки — положить внутрь, ближе к краю — подвинуть её
  const folder = l.e.dataset.place!.startsWith("folder:") ? null
    : list.find((e) => e !== l.e && e.dataset.place!.startsWith("folder:") && far({ x: e.offsetLeft, y: e.offsetTop }) < 26) ?? null;
  if (folder !== l.into) { l.into?.classList.remove("takes"); folder?.classList.add("takes"); l.into = folder; }
  if (!folder) {
    const now = list.indexOf(l.e);
    let to = now;
    l.slots.forEach((s, i) => { if (far(s) < far(l.slots[to])) to = i; });
    const target = list[to];
    // Папке даём шанс принять плитку: уступает место, только когда её почти миновали
    const wait = to !== now && target.dataset.place!.startsWith("folder:") && !l.e.dataset.place!.startsWith("folder:") && Math.abs(left - l.slots[to].x) < 44
      && (to > now ? left < l.slots[to].x : left > l.slots[to].x);
    if (to !== now && !wait) { list.splice(now, 1); list.splice(to, 0, l.e); reorder(l, list); }
  }
  carry(l, x, y);
}

/** Плитку отпустили; keep — оставить новый порядок */
function dropTile(keep = false) {
  press = null;
  const l = lifted;
  if (!l) return;
  const into = keep ? l.into : null, from = l.e.style.transform;
  l.into?.classList.remove("takes");
  if (!keep) reorder(l, l.order);
  if (sitesBox.hasPointerCapture(l.id)) sitesBox.releasePointerCapture(l.id);
  sitesBox.classList.remove("moving");
  const done = () => {
    l.e.classList.remove("lifted");
    if (!into) l.e.style.transform = "";
    lifted = null;
    if (latest) drawSites(latest);
  };
  if (into) {
    const p = l.e.dataset.place!, own = marks.find((m) => m.url === p), top = latest?.top.find((t) => t.title === p);
    const m: Mark | null = own ?? (top ? { ...top, folder: "" } : null), x = into.offsetLeft - l.e.offsetLeft, y = into.offsetTop - l.e.offsetTop;
    if (m) putMark(m, { folder: p && into.dataset.place!.slice(7) });
    l.e.style.opacity = "0";
    if (moving()) l.e.animate([{ transform: from, opacity: 1 }, { transform: `translate(${x}px, ${y}px) scale(.3)`, opacity: 0 }], { duration: 200, easing: EASE }).onfinish = done;
    else done();
    return;
  }
  const order = tilesNow();
  if (keep && order.some((e, i) => e !== l.order[i])) {
    const list = order.map((e) => e.dataset.place!);
    if (latest) latest = { ...latest, tiles: list };
    send("tiles", { list });
  }
  l.e.style.transform = "none";
  if (moving() && from) l.e.animate([{ transform: from }, { transform: "none" }], { duration: 260, easing: EASE }).onfinish = done;
  else done();
}

sitesBox.addEventListener("dragstart", (e) => e.preventDefault());
sitesBox.addEventListener("pointerdown", (e) => {
  const t = (e.target as Element).closest<HTMLElement>(".tile[data-place]");
  if (e.button === 0 && t && !t.inert && !lifted) press = { e: t, id: e.pointerId, x: e.clientX, y: e.clientY };
});
addEventListener("pointermove", (e) => {
  if (press && e.pointerId === press.id && Math.hypot(e.clientX - press.x, e.clientY - press.y) > 5) {
    const p = press;
    press = null;
    if (p.e.isConnected) { closeMenu(); lifted = liftTile(p.e, p.id, p.x, p.y); }
  }
  if (lifted && sitesBox.classList.contains("moving") && e.pointerId === lifted.id) moveTile(lifted, e.clientX, e.clientY);
});
addEventListener("pointerup", () => {
  if (!lifted) { press = null; return; }
  if (!sitesBox.classList.contains("moving")) return;
  // Щелчок после перетаскивания не должен открыть сайт
  const stop = (e: Event) => { e.stopPropagation(); e.preventDefault(); };
  addEventListener("click", stop, { capture: true, once: true });
  setTimeout(() => removeEventListener("click", stop, true), 0);
  dropTile(true);
});
const letGo = () => { press = null; if (lifted && sitesBox.classList.contains("moving")) dropTile(); };
addEventListener("pointercancel", letGo);
addEventListener("blur", letGo);
addEventListener("keydown", (e) => { if (e.key === "Escape" && lifted) { e.preventDefault(); e.stopPropagation(); letGo(); } }, true);
