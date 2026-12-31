/** Пароли: предложение под адресом и раздел настроек. Сами пароли приходят сюда, только если их попросили показать. */
interface Login { id: number; user: string }
interface PassName extends Login { site: string }

const loginRow = (l: Login) => { const b = item("user", l.user || "Без имени", "", () => send("pass_fill", { id: l.id })); b.classList.add("login"); b.title = "Вписать имя и пароль"; return b; };

/** Щёлкнули по полю входа. Печатать это не мешает: клавиатура остаётся у страницы */
function gotLogins(m: { list: Login[]; on: boolean }) {
  const open = !$("menu").hidden && !!$("menu").querySelector(".login");
  if (!m.on || !m.list.length) { if (open) closeMenu(); return; }
  if (open || !$("menu").hidden || seeking() || talking) return;
  popMenu($("address"), [el("div", "say", "Войти с сохранённым паролем"), ...m.list.slice(0, 8).map(loginRow)]);
}

const passShown = new Map<number, string>();
let passQuery = "";
function gotPass(m: { id: number; password: string }) {
  passShown.set(m.id, m.password);
  redraw();
  // На экране пароль живёт недолго
  setTimeout(() => { if (passShown.delete(m.id) && shown.startsWith("[")) redraw(); }, 30000);
}

const passIcon = (host: string) => siteIcon(host, (omni.tabs.find((t) => t.icon && site(t.url) === host) ?? marks.find((m) => m.icon && site(m.url) === host))?.icon);

function passSettings(g: Shared): HTMLElement[] {
  const row = (p: PassName) => {
    const open = passShown.get(p.id), l = line(p.site, open === undefined ? p.user || "Без имени" : `${p.user || "Без имени"} · ${open}`,
      open === undefined ? button("Показать", () => send("pass_show", { id: p.id })) : button("Скрыть", () => { passShown.delete(p.id); redraw(); }),
      button("Скопировать", () => send("pass_copy", { id: p.id })), risky("Удалить", () => send("pass_remove", { id: p.id })));
    l.prepend(passIcon(p.site));
    l.title = `${p.site} ${p.user}`;
    return l;
  };
  const list = card(), fill = () => {
    const q = passQuery.toLowerCase(), hits = g.passes.filter((p) => `${p.site} ${p.user}`.toLowerCase().includes(q));
    list.replaceChildren(...(hits.length ? hits.slice(0, 200).map(row) : [el("div", "empty", g.passes.length ? "Ничего не нашлось" : "Войди на любой сайт, и Lumi предложит запомнить пароль")]));
  };
  fill();
  const find = field("Найти сайт или имя", "text", passQuery);
  find.oninput = () => { passQuery = find.value; fill(); };
  const top = el("div", "line");
  top.append(find);
  const where = field("Сайт"), name = field("Имя или почта"), key = field("Пароль", "password"), add = () => {
    if (!where.value.trim() || !key.value) { (where.value.trim() ? key : where).focus(); return; }
    send("pass_add", { text: where.value, user: name.value, password: key.value });
  };
  onEnter(add, where, name, key);
  const manual = el("div", "line");
  manual.append(where, name, key, button("Добавить", add, "main"));
  const code = field("Пароль копии", "password"), withCode = (run: () => void) => () => {
    if (code.value.length < 8) { notice("Пароль копии — не короче 8 знаков"); code.focus(); return; }
    run();
  };
  return [
    card(line("Предлагать сохранять пароли", "После удачного входа. В инкогнито Lumi не спрашивает и ничего не запоминает", toggle("Предлагать сохранять пароли", g.settings.passwords, (v) => setHere("passwords", v)))),
    el("h2", "", "Сохранённые"),
    ...(g.passes.length > 6 ? [card(top)] : []), list,
    el("h2", "", "Добавить"),
    card(manual, line("Перенести из другого браузера", "В Chrome: Настройки → Google Пароли → Настройки → Скачать файл. После переноса файл удали: пароли в нём открыты", button("Выбрать файл", () => pickFile(".csv", async (f) => send("pass_csv", { text: f.size < 8e6 ? await f.text() : "" }))))),
    ...(g.pass_never.length ? [el("h2", "", "Не спрашивать на сайтах"), card(...g.pass_never.map((h) => line(h, "", button("Убрать", () => send("pass_free", { text: h })))))] : []),
    el("h2", "", "Резервная копия"),
    card(
      line("Пароль копии", "Без него файл не открыть, восстановить его нельзя", code),
      line("Сохранить в файл", "Зашифрованный. После переустановки Windows без копии пароли не вернуть", button("Сохранить", withCode(() => send("pass_save", { password: code.value })))),
      line("Вернуть из файла", "Добавит те, которых здесь нет", button("Выбрать файл", withCode(() => pickFile(".lumi", async (f) => send("pass_load", { password: code.value, text: f.size < 2e7 ? await f.text() : "" }))))),
    ),
    card(el("div", "empty", "Пароли зашифрованы защитой Windows и лежат только на этом компьютере. Сайт получает лишь свой пароль и только по твоему щелчку. Чтобы показать или скопировать пароль, Windows спросит PIN или отпечаток.")),
  ];
}
