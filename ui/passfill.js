// Вписывает сохранённые имя и пароль, если страница всё ещё того же сайта. Возвращает, что получилось.
(user, password, host) => {
  if (location.host.replace(/^www\./, "").toLowerCase() !== host || (location.protocol !== "https:" && location.hostname !== "localhost")) return "";
  const seen = (e) => { const r = e.getBoundingClientRect(); return !e.disabled && !e.readOnly && r.width > 4 && r.height > 4 && getComputedStyle(e).visibility !== "hidden" && getComputedStyle(e).opacity !== "0"; };
  const inputs = (root, out = []) => { for (const e of root.querySelectorAll("*")) { if (e.shadowRoot) inputs(e.shadowRoot, out); if (e.localName === "input" && seen(e)) out.push(e); } return out; };
  const put = (e, v) => {
    e.focus();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, v);
    e.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, data: v, inputType: "insertText" }));
    e.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const all = inputs(document), text = (e) => /^(text|email|tel|)$/.test(e.getAttribute("type")?.toLowerCase() ?? "");
  const about = (e) => [e.name, e.id, e.autocomplete, e.placeholder, e.getAttribute("aria-label")].join(" ").toLowerCase();
  const named = (e) => text(e) && (e.type === "email" || /user|login|e-?mail|account|identifier|phone|логин|почт|телефон|имя польз/.test(about(e))) && !/search|captcha|code|otp|поиск|код/.test(about(e));
  const keys = all.filter((e) => e.type === "password" && e.maxLength !== 1 && !/new-password|one-time-code/.test(e.autocomplete)), key = keys.find((e) => e.autocomplete === "current-password") ?? keys[0];
  const before = key ? all.slice(0, all.indexOf(key)).filter((e) => text(e) && (!key.form || e.form === key.form)).reverse() : [];
  const name = before.find(named) ?? before[0] ?? (key ? null : all.find(named));
  if (name && user) put(name, user);
  if (key) put(key, password);
  return key ? "all" : name && user ? "name" : "";
}
