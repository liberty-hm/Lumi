// Ждёт, пока на странице выделят текст, и возвращает его. Работает и там, где сайт выделять запрещает.
// Живёт в отдельном мире: страница его не видит. Пустая строка — передумали, null — здесь выделить нельзя.
(() => {
  globalThis.lumiStop?.();
  if (document.contentType === "application/pdf") return null;
  const docs = [document];
  for (const f of document.querySelectorAll("iframe")) try { if (f.contentDocument) docs.push(f.contentDocument); } catch {}
  const off = new AbortController(), how = { capture: true, signal: off.signal }, sheets = [];
  return new Promise((done) => {
    let timer = 0, down = false;
    const end = (text) => {
      clearTimeout(timer);
      off.abort();
      for (const [d, s] of sheets) d.adoptedStyleSheets = [...d.adoptedStyleSheets].filter((x) => x !== s);
      globalThis.lumiStop = undefined;
      done(text);
    };
    globalThis.lumiStop = () => end("");
    const chosen = (d) => {
      const e = d.activeElement;
      if (/^(input|textarea)$/i.test(e?.localName ?? "") && e.type !== "password") try { const t = e.value.slice(e.selectionStart, e.selectionEnd); if (t) return t; } catch {}
      return String(d.getSelection() ?? "");
    };
    for (const d of docs) {
      try {
        const s = new d.defaultView.CSSStyleSheet();
        s.replaceSync("* { user-select: text !important; -webkit-user-select: text !important; -webkit-user-drag: none !important; cursor: text !important; }");
        d.adoptedStyleSheets = [...d.adoptedStyleSheets, s];
        sheets.push([d, s]);
      } catch {}
      const on = (name, run) => d.defaultView.addEventListener(name, run, how);
      // Сайт не должен ни помешать выделению, ни принять его за щелчок по ссылке
      for (const name of ["pointerdown", "pointerup", "copy"]) on(name, (e) => e.stopImmediatePropagation());
      for (const name of ["click", "auxclick", "dblclick", "dragstart"]) on(name, (e) => { e.stopImmediatePropagation(); e.preventDefault(); });
      // Сайт запретил выделение раньше нас: тогда ведём его за мышью сами
      let start = null, own = false;
      const spot = (e) => { const r = d.caretRangeFromPoint(e.clientX, e.clientY); return r && [r.startContainer, r.startOffset]; };
      on("mousedown", (e) => {
        e.stopImmediatePropagation();
        down = e.button === 0;
        clearTimeout(timer);
        start = down ? spot(e) : null;
        own = e.defaultPrevented;
        if (own && start) {
          const s = d.getSelection();
          s.collapse(...start);
          if (e.detail > 1) { const by = e.detail > 2 ? "paragraphboundary" : "word"; s.modify("move", "backward", by); s.modify("extend", "forward", by); start = null; }
        }
      });
      on("selectstart", (e) => { e.stopImmediatePropagation(); own ||= e.defaultPrevented; });
      on("mousemove", (e) => {
        const at = down && own && start && spot(e);
        if (at) d.getSelection().setBaseAndExtent(...start, ...at);
      });
      on("mouseup", (e) => {
        e.stopImmediatePropagation();
        if (!down) return;
        down = false;
        // Двойной и тройной щелчок выделяют слово и абзац: ждём, не будет ли следующего
        timer = setTimeout(() => { const t = chosen(d); if (t.trim()) end(t); }, 320);
      });
      on("keydown", (e) => { if (e.key === "Escape") { e.stopImmediatePropagation(); e.preventDefault(); end(""); } });
    }
  });
})()
