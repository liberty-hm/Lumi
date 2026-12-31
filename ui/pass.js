// Замечает вход на сайт и поля для него. Пароль уходит только в Lumi, а спрашивает о сохранении уже он сам.
// `post` — как сообщать; выбирает webview.rs
(post) => {
  if (location.protocol !== "https:" && location.hostname !== "localhost") return;
  const say = (o) => post("violet:login:" + JSON.stringify(o));
  const seen = (e) => { const r = e.getBoundingClientRect(); return !e.disabled && r.width > 4 && r.height > 4 && getComputedStyle(e).visibility !== "hidden"; };
  const inputs = (root = document, out = []) => { for (const e of root.querySelectorAll("*")) { if (e.shadowRoot) inputs(e.shadowRoot, out); if (e.localName === "input" && seen(e)) out.push(e); } return out; };
  const secret = (e) => e.type === "password" && e.autocomplete !== "one-time-code" && e.maxLength !== 1;
  const about = (e) => [e.name, e.id, e.autocomplete, e.placeholder, e.getAttribute("aria-label")].join(" ").toLowerCase();
  const named = (e) => /^(text|email|tel|)$/.test(e.getAttribute("type")?.toLowerCase() ?? "") && (e.type === "email" || /user|login|e-?mail|account|identifier|phone|логин|почт|телефон|имя польз/.test(about(e))) && !/search|captcha|code|otp|поиск|код/.test(about(e));
  let last = "", timer = 0;

  /** Что сейчас введено: имя стоит перед паролем, а в смене пароля нужен новый */
  function typed() {
    const all = inputs(), keys = all.filter((e) => secret(e) && e.value);
    if (!keys.length) { const n = all.find((e) => named(e) && e.value); return n ? { user: n.value } : null; }
    const fresh = keys.filter((e) => e.autocomplete === "new-password"), same = keys.find((e, i) => keys.slice(i + 1).some((o) => o.value === e.value));
    const key = fresh[0] ?? same ?? (keys.length > 1 ? keys[1] : keys[0]);
    const before = all.slice(0, all.indexOf(keys[0])).filter((e) => /^(text|email|tel|)$/.test(e.getAttribute("type")?.toLowerCase() ?? "") && e.value).reverse();
    return { user: (before.find(named) ?? before[0])?.value ?? "", password: key.value, fresh: !!fresh.length || keys.length > 1 };
  }
  function took() {
    const t = typed(), key = JSON.stringify(t);
    if (!t) return;
    if (key !== last) { last = key; say(t); }
    if (!t.password) return;
    // Сайт без перехода на другую страницу: вход удался, когда поле пароля исчезло
    clearInterval(timer);
    let n = 0;
    timer = setInterval(() => { if (++n > 50) clearInterval(timer); else if (!inputs().some(secret)) { clearInterval(timer); last = ""; say({ gone: true }); } }, 400);
  }
  const from = (e) => e.composedPath()[0];
  addEventListener("submit", (e) => { if (e.isTrusted) took(); }, true);
  addEventListener("keydown", (e) => { if (e.isTrusted && e.key === "Enter" && from(e).localName === "input") took(); }, true);
  addEventListener("click", (e) => { if (e.isTrusted && from(e).closest?.("button, input[type=submit], input[type=button], [role=button], a")) took(); }, true);

  // Поле входа выбрали: Lumi может предложить сохранённое. Щелчок мимо и набор убирают предложение
  const field = (e) => e?.localName === "input" && ((secret(e) && e.autocomplete !== "new-password") || named(e));
  let offered = false;
  const offer = (on) => { if (on || offered) say({ ask: on }); offered = on; };
  addEventListener("focusin", (e) => { if (e.isTrusted) offer(field(from(e)) && !from(e).value); }, true);
  addEventListener("pointerdown", (e) => { if (e.isTrusted) { if (!field(from(e))) offer(false); else if (document.activeElement === from(e)) offer(true); } }, true);
  addEventListener("input", (e) => { if (e.isTrusted) offer(false); }, true);
}
