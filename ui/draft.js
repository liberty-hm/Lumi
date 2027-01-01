// Замечает недописанное: большое поле или редактор, где человек сам набирал текст и ещё не отправил.
// Узнать это может только Lumi, когда вкладку закрывают: наружу скрипт ничего не сообщает.
(() => {
  const key = Symbol.for("lumi.draft");
  if (window[key]) return;
  const typed = new Set();
  const field = (e) => {
    if (e?.isContentEditable) { while (e.parentElement?.isContentEditable) e = e.parentElement; return e; }
    // Строка поиска тоже бывает большим полем
    return e?.localName === "textarea" && !/search|combobox/.test(`${e.getAttribute("role")} ${e.name} ${e.closest("[role=search]") ? "search" : ""}`) && e.name !== "q" ? e : null;
  };
  const drop = (run) => { for (const r of typed) { const e = r.deref(); if (!e || run(e)) typed.delete(r); } };
  addEventListener("input", (e) => {
    const f = e.isTrusted && field(e.composedPath()[0]);
    if (f) { drop((x) => x === f); typed.add(new WeakRef(f)); }
  }, true);
  // Форму отправили: набранное в ней больше не черновик
  addEventListener("submit", (e) => { const f = e.target; setTimeout(() => { if (!e.defaultPrevented) drop((x) => f.contains(x)); }); }, true);
  Object.defineProperty(window, key, { value: () => {
    drop((e) => !e.isConnected);
    return [...typed].some((r) => { const e = r.deref(); return (e.value ?? e.innerText).trim().length > 9 && e.getClientRects().length > 0; });
  } });
})()
