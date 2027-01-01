// Даёт обвести место на странице рамкой, как на снимке экрана. Живёт в отдельном мире: страница его не видит.
// Ответ: пустая строка — передумали, иначе JSON: места рамки в долях окна и её текст, если его можно взять прямо со страницы, не распознавая.
((accent) => {
  globalThis.lumiStop?.();
  const off = new AbortController(), how = { capture: true, signal: off.signal }, host = document.createElement("div"), root = host.attachShadow({ mode: "closed" });
  for (const [k, v] of Object.entries({ all: "initial", position: "fixed", inset: "0", width: "100vw", height: "100vh", margin: "0", padding: "0", border: "0", background: "none", overflow: "hidden", display: "block", opacity: "0", transition: "opacity .16s ease-out", cursor: "crosshair", "z-index": "2147483647", "touch-action": "none" })) host.style.setProperty(k, v, "important");
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`#dim, #box { position: absolute; pointer-events: none; box-sizing: border-box; }
#dim { inset: 0; background: rgb(8 6 18 / .34); transition: opacity .16s; }
#box { border-radius: 7px; opacity: 0; box-shadow: 0 0 0 2px var(--c), 0 0 0 200vmax rgb(8 6 18 / .34); transition: opacity .12s; }
#box.on { opacity: 1; }
#box.on + #dim { opacity: 0; }`);
  root.adoptedStyleSheets = [sheet];
  const box = document.createElement("div"), dim = document.createElement("div");
  box.id = "box"; dim.id = "dim";
  box.style.setProperty("--c", CSS.supports("color", accent) ? accent : "#8b7cf6");
  root.append(box, dim);
  // Поверх всего, в том числе открытых на сайте окон и видео на весь экран
  const over = [...document.querySelectorAll(":modal")].at(-1);
  (over && !/^(video|iframe|img)$/.test(over.localName) ? over : document.documentElement).append(host);
  try { host.popover = "manual"; host.showPopover(); } catch {}
  host.getBoundingClientRect();
  host.style.setProperty("opacity", "1", "important");

  /** Текст внутри рамки прямо со страницы. Пусто, если там картинка, видео или чужая рамка: их нужно распознавать */
  const read = (l, t, r, b) => {
    const inside = (q) => { const x = (q.left + q.right) / 2, y = (q.top + q.bottom) / 2; return q.width > 0 && x >= l && x <= r && y >= t && y <= b && x >= 0 && y >= 0 && x < innerWidth && y < innerHeight; };
    let out = "", block = null, last = null, pictures = 0;
    const inner = (e) => { for (; e; e = e.parentElement) if (!/^(inline|contents)/.test(getComputedStyle(e).display)) return e; return null; };
    const word = (node, from, to, text) => {
      const range = document.createRange();
      range.setStart(node, from); range.setEnd(node, to);
      const q = range.getBoundingClientRect(), own = node.parentElement;
      if (!inside(q)) return;
      const top = node.getRootNode().elementFromPoint((q.left + q.right) / 2, (q.top + q.bottom) / 2);
      if (!top || !(own.contains(top) || top.contains(own))) return;
      const style = getComputedStyle(own), home = inner(own), line = last && q.top > last.bottom - Math.min(q.height, last.height) / 3;
      if (style.visibility !== "visible" || style.opacity === "0") return;
      if (last) out += home !== block ? (line || q.bottom < last.top ? "\n" : " ") : broke ? "\n" : gap || line ? " " : "";
      out += text;
      block = home; last = q; broke = gap = false;
    };
    let broke = false, gap = false;
    const walk = (e) => {
      for (const n of e.childNodes) {
        if (n.nodeType === 3) {
          const pre = n.parentElement && /pre|break/.test(getComputedStyle(n.parentElement).whiteSpace);
          for (const m of n.data.matchAll(/\s+|\S+/g)) if (m[0].trim()) word(n, m.index, m.index + m[0].length, m[0]); else { gap = true; if (pre && m[0].includes("\n")) broke = true; }
        } else if (n.nodeType === 1 && n !== host && !/^(script|style|noscript|template|title)$/.test(n.localName)) {
          if (n.localName === "br") { broke = true; continue; }
          if (/^(img|video|canvas|iframe|embed|object|input|textarea|select|svg)$/.test(n.localName) || /url\(/.test(getComputedStyle(n).backgroundImage)) {
            const q = n.getBoundingClientRect(), x = Math.max(q.left, l), y = Math.max(q.top, t), w = Math.min(q.right, r) - x, h = Math.min(q.bottom, b) - y;
            // Значки не в счёт, закрытое сверху тоже
            if (w > 24 && h > 10 && n.getRootNode().elementsFromPoint(x + w / 2, y + h / 2).includes(n)) pictures += w * h;
          }
          if (n.shadowRoot) walk(n.shadowRoot);
          walk(n);
        }
      }
    };
    walk(document.documentElement);
    return pictures > (r - l) * (b - t) * .12 ? "" : out.trim();
  };

  return new Promise((done) => {
    let from = null, over = false;
    const end = async (answer) => {
      if (over) return;
      over = true;
      globalThis.lumiStop = undefined;
      host.style.setProperty("opacity", "0", "important");
      await new Promise((r) => setTimeout(r, 170));
      // Щелчок, которым рамку закончили, сайту тоже не достаётся
      off.abort();
      host.remove();
      if (!answer) return done("");
      // Рамка должна исчезнуть и со снимка
      await Promise.race([new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))), new Promise((r) => setTimeout(r, 120))]);
      const [l, t, r, b] = answer;
      let text = "";
      try { text = read(l, t, r, b); } catch {}
      done(JSON.stringify({ x: l / innerWidth, y: t / innerHeight, w: (r - l) / innerWidth, h: (b - t) / innerHeight, text }));
    };
    globalThis.lumiStop = () => end(null);
    const area = (e) => [Math.max(0, Math.min(from[0], e.clientX)), Math.max(0, Math.min(from[1], e.clientY)), Math.min(innerWidth, Math.max(from[0], e.clientX)), Math.min(innerHeight, Math.max(from[1], e.clientY))];
    const on = (name, run) => addEventListener(name, (e) => { if (!e.isTrusted) return; e.stopImmediatePropagation(); if (e.cancelable) e.preventDefault(); run?.(e); }, { ...how, passive: false });
    on("pointerdown", (e) => {
      if (over) return;
      if (e.button) return end(null);
      from = [e.clientX, e.clientY];
      host.setPointerCapture(e.pointerId);
      Object.assign(box.style, { left: `${from[0]}px`, top: `${from[1]}px`, width: 0, height: 0 });
    });
    on("pointermove", (e) => {
      if (!from) return;
      const [l, t, r, b] = area(e);
      box.classList.toggle("on", r - l > 3 || b - t > 3);
      Object.assign(box.style, { left: `${l}px`, top: `${t}px`, width: `${r - l}px`, height: `${b - t}px` });
    });
    on("pointerup", (e) => {
      if (!from) return;
      const a = area(e);
      from = null;
      // Просто щёлкнули: ждём рамку дальше
      if (a[2] - a[0] < 8 || a[3] - a[1] < 8) box.classList.remove("on"); else end(a);
    });
    on("pointercancel", () => { from = null; box.classList.remove("on"); });
    for (const name of ["mousedown", "mouseup", "mousemove", "click", "auxclick", "dblclick", "contextmenu", "dragstart", "selectstart"]) on(name);
    addEventListener("keydown", (e) => { if (e.key === "Escape") { e.stopImmediatePropagation(); e.preventDefault(); end(null); } }, how);
  });
})
