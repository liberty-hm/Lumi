// Каждая страница в WebView2 — отдельное «окно», и расширение, спросив активную вкладку, находит само себя.
// Пока открыто его всплывающее окно, отвечаем вкладкой, над которой оно висит. Работает и в окне, и в фоновом скрипте расширения.
(url, title, own) => {
  try {
    const tabs = globalThis.chrome?.tabs;
    if (!tabs?.query) return;
    const real = tabs.query.violet ?? tabs.query.bind(tabs);
    const find = async (q) => {
      const list = await real(q);
      if (!q?.active || !url) return list;
      const all = await real({});
      // Окно уже закрыли — отвечает движок
      if (!all.some((t) => t.url?.startsWith(own))) return list;
      const same = all.filter((t) => t.url === url), tab = same.findLast((t) => t.title === title) ?? same.at(-1);
      if (!tab) return list;
      const { active, currentWindow, lastFocusedWindow, highlighted, windowId, windowType, ...rest } = q;
      if (Object.keys(rest).length && !(await real(rest)).some((t) => t.id === tab.id)) return [];
      return windowType && windowType !== "normal" ? [] : [{ ...tab, active: true, highlighted: true }];
    };
    const query = (q, done) => {
      const answer = find(q);
      if (typeof done !== "function") return answer;
      answer.then(done, () => real(q, done));
    };
    query.violet = real;
    tabs.query = query;

    // Всё, что расширение открывает, фоновый скрипт показал бы отдельным окном Edge.
    // Просьбы страниц движок отдаёт Lumi, поэтому скрипт передаёт свою всплывающему окну, пока оно открыто
    if (tabs.create.violet) return;
    const plain = tabs.create.bind(tabs), chr = globalThis.chrome;
    const page = "document" in globalThis, line = new BroadcastChannel("violet");
    if (page && location.href.startsWith(own)) line.onmessage = async ({ data }) => {
      if (data.ask) line.postMessage({ answer: data.ask, tab: await plain(data.o).catch(() => null) });
    };
    const create = ({ windowId, index, ...o } = {}) => page ? plain(o) : new Promise((done, fail) => {
      const ask = Math.random(), end = () => { clearTimeout(late); line.removeEventListener("message", hear); };
      const hear = ({ data }) => { if (data.answer === ask) { end(); data.tab ? done(data.tab) : fail(new Error("Tab was not created")); } };
      const late = setTimeout(() => { end(); plain(o).then(done, fail); }, 400);
      line.addEventListener("message", hear);
      line.postMessage({ ask, o });
    });
    const both = (f) => (...args) => {
      const done = typeof args.at(-1) === "function" ? args.pop() : null, answer = f(...args);
      if (!done) return answer;
      answer.then(done, () => done());
    };
    tabs.create = Object.assign(both(create), { violet: true });
    const m = chr.runtime.getManifest(), options = m.options_ui?.page ?? m.options_page;
    if (options) chr.runtime.openOptionsPage = both(async () => { await create({ url: chr.runtime.getURL(options) }); });
    const windows = chr.windows, window = windows?.create?.bind(windows);
    if (window) windows.create = both(async (o = {}) => {
      if (!o.url || Array.isArray(o.url) && o.url.length !== 1) return window(o);
      const tab = await create({ url: [o.url].flat()[0] });
      return { ...(await windows.get(tab.windowId)), tabs: [tab] };
    });
  } catch { /* останется ответ движка */ }
}
