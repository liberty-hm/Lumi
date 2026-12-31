/** Перевод выделенного: окошко под адресом. Клавиатура у окошка, поэтому щелчок по странице его закрывает. */
interface Translated { busy?: boolean; bad?: boolean; from?: string; to?: string; text?: string }

const tongues: [string, string][] = [["ru", "Русский"], ["uk", "Українська"], ["en", "English"]];
const tongue = (code: string) => { try { return new Intl.DisplayNames(["ru"], { type: "language" }).of(code) ?? code; } catch { return code; } };

function gotTranslated(m: Translated) {
  const old = $("menu").hidden ? null : $("menu").querySelector<HTMLElement>(".trans");
  // Пока переводилось, окошко закрыли
  if (!m.busy && !old) return;
  const box = el("div", "trans"), head = el("div", "say"), body = el("div", m.bad ? "told dim" : "told"), foot = el("div", "acts"), pick = el("div", "tongues");
  head.append(el("b", "", "Перевод"), el("small", "cut", m.from && m.to ? `${tongue(m.from)} → ${tongue(m.to)}` : "Google Переводчик"));
  if (m.busy) body.append(...[0, 1, 2].map(() => el("i", "dotty")));
  else body.textContent = m.bad ? "Переводчик не ответил. Проверь интернет и попробуй ещё раз" : m.text!;
  for (const [code, name] of tongues) {
    const b = button(name, () => send("tr", { to: code }));
    b.classList.toggle("on", m.to === code);
    pick.append(b);
  }
  foot.append(m.bad ? button("Открыть сайт переводчика", () => { closeMenu(); send("tr_site"); }) : button("Скопировать", () => { closeMenu(); send("tr_copy"); }, "main"));
  foot.inert = !!m.busy;
  box.append(head, body, pick, foot);
  if (!old) { popMenu($("address"), [box]); return; }
  // Окошко уже открыто: меняется только содержимое, а вырез под ним растёт сам
  const was = old.querySelector<HTMLElement>(".told")!.offsetHeight;
  old.replaceWith(box);
  const r = $("menu").getBoundingClientRect(), now = body.offsetHeight;
  hole("menu", { x: r.x, y: r.y, w: r.width, h: r.height });
  if (moving()) { play(body, [{ height: `${was}px`, opacity: 0 }, { height: `${now}px`, opacity: 1 }], 240); }
}
