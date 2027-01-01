/** Перевод: окошко под адресом, а по кнопке — под ней. Если на странице ничего не выделено, текст вписывают в поле. Клавиатура у окошка, поэтому щелчок по странице его закрывает. */
interface Translated { ask?: boolean; busy?: boolean; bad?: boolean; from?: string; to?: string; text?: string }

const tongues: [string, string][] = [["ru", "Русский"], ["uk", "Українська"], ["en", "English"]];
const tongue = (code: string) => { try { return new Intl.DisplayNames(["ru"], { type: "language" }).of(code) ?? code; } catch { return code; } };

let byButton = false;

/** Поле для своего текста: Enter переводит, Shift+Enter — новая строка */
function ownText() {
  const f = document.createElement("textarea");
  Object.assign(f, { className: "field", placeholder: "Впиши или вставь текст", rows: 2, maxLength: 5000, spellcheck: false });
  f.setAttribute("aria-label", "Текст для перевода");
  f.oninput = menuGrew;
  f.onkeydown = (e) => { if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); send("tr_text", { text: f.value }); } };
  return f;
}

function menuGrew() {
  const r = $("menu").getBoundingClientRect();
  hole("menu", { x: r.x, y: r.y, w: r.width, h: r.height });
}

function gotTranslated(m: Translated) {
  const old = $("menu").hidden ? null : $("menu").querySelector<HTMLElement>(".trans");
  // Пока переводилось, окошко закрыли
  if (!m.busy && !m.ask && !old) return;
  const own = old ? old.querySelector("textarea") : m.ask ? ownText() : null;
  const head = el("div", "say"), body = el("div", m.bad ? "told dim" : "told"), pick = el("div", "tongues"), foot = el("div", "acts");
  head.append(el("b", "", "Перевод"), el("small", "cut", m.from && m.to ? `${tongue(m.from)} → ${tongue(m.to)}` : "Google Переводчик"));
  if (m.busy) body.append(...[0, 1, 2].map(() => el("i", "dotty")));
  else if (!m.ask) body.textContent = m.bad ? "Переводчик не ответил. Проверь интернет и попробуй ещё раз" : m.text!;
  for (const [code, name] of tongues) {
    const b = button(name, () => own ? send("tr_text", { text: own.value, to: code }) : send("tr", { to: code }));
    b.classList.toggle("on", m.to === code);
    pick.append(b);
  }
  if (own) foot.append(button("Перевести", () => { own.focus(); send("tr_text", { text: own.value }); }, "main"));
  if (m.bad) foot.append(button("Открыть сайт переводчика", () => { closeMenu(); send("tr_site"); }));
  else if (!m.ask) foot.append(button("Скопировать", () => { closeMenu(); send("tr_copy"); }, own ? "" : "main"));
  foot.inert = !!m.busy;
  if (!old) {
    const box = el("div", "trans");
    box.append(head, ...(own ? [own] : []), body, pick, foot);
    popMenu($(byButton ? "tongue" : "address"), [box]);
    byButton = false;
    own?.focus();
    return;
  }
  // Окошко уже открыто: меняется только содержимое, поле остаётся на месте, а вырез под ним растёт сам
  const was = old.querySelector<HTMLElement>(".told")!.offsetHeight;
  for (const part of [head, body, pick, foot]) old.querySelector(`.${part.classList[0]}`)!.replaceWith(part);
  menuGrew();
  if (moving()) play(body, [{ height: `${was}px`, opacity: 0 }, { height: `${body.offsetHeight}px`, opacity: 1 }], 240);
}
