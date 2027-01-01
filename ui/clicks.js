// Во всех рамках страницы: на какой сайт ведёт то, по чему человек щёлкнул сам. Если сайт откроет вкладку не туда, Lumi её придержит.
// Прозрачные ссылки и ссылки во всю страницу не считаются: их подкладывают под мышь ради рекламы.
(() => {
  const w = window.chrome?.webview, say = w?.postMessage.bind(w);
  if (!say) return;
  const plain = (a) => {
    const r = a.getBoundingClientRect();
    if (a.localName === "a" && r.width * r.height > innerWidth * innerHeight * .5) return false;
    let seen = 1;
    for (let e = a; e; e = e.parentElement) seen *= +getComputedStyle(e).opacity;
    return seen > .1;
  };
  const note = (e) => {
    if (!e.isTrusted || (e.type === "keydown" && e.key !== "Enter")) return;
    let to = "";
    try {
      const path = e.composedPath(), a = path.find((n) => /^(a|area)$/.test(n.localName) && n.href), b = path.find((n) => n.form && /^(button|input)$/.test(n.localName));
      const at = a ? (plain(a) ? a.href : "") : b ? (b.hasAttribute("formaction") ? b.formAction : b.form.getAttribute("action") ? new URL(b.form.getAttribute("action"), document.baseURI).href : "") : "";
      if (/^https?:/.test(at)) to = new URL(at).origin;
    } catch { /* непонятно куда — значит, не ссылка */ }
    say(`violet:click:${to}`);
  };
  for (const t of ["pointerdown", "click", "auxclick", "keydown"]) addEventListener(t, note, true);
})();
