// Вставляет код входа в поле открытой страницы. Возвращает true, если нашлось куда.
(code, host) => {
  if (location.host.replace(/^www\./, "") !== host) return false;
  const seen = (e) => { const r = e.getBoundingClientRect(); return !e.disabled && !e.readOnly && r.width > 4 && r.height > 4 && getComputedStyle(e).visibility !== "hidden"; };
  const all = [];
  const look = (root) => { for (const e of root.querySelectorAll("*")) { if (e.shadowRoot) look(e.shadowRoot); if (e.localName === "input" && /^(text|tel|number|password|)$/.test(e.getAttribute("type")?.toLowerCase() ?? "") && seen(e)) all.push(e); } };
  look(document);
  const about = (e) => [e.name, e.id, e.placeholder, e.getAttribute("aria-label"), e.dataset.testid, ...[...(e.labels ?? [])].map((l) => l.textContent)].join(" ").toLowerCase();
  const put = (e, v) => {
    e.focus();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, v);
    e.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, data: v, inputType: "insertText" }));
    e.dispatchEvent(new Event("change", { bubbles: true }));
  };
  // Отдельная клетка на каждую цифру
  const cells = all.filter((e) => e.maxLength === 1);
  if (cells.length === code.length) { cells.forEach((e, i) => put(e, code[i])); return true; }
  const score = (e) => {
    const t = about(e);
    if (e.maxLength > 0 && e.maxLength < code.length) return 0;
    if (e.autocomplete === "one-time-code") return 9;
    if (/otp|totp|2fa|mfa|two.?factor|authenticator|one.?time|одноразов|двухфактор|двухэтап/.test(t)) return 7;
    if (e.type === "password" || /post.?code|zip|promo|coupon|country|search|индекс|промо|купон|поиск/.test(t)) return 0;
    if (/verif|passcode|security.?code|код|\bcode\b|pin\b/.test(t)) return 5;
    if (e.maxLength === code.length || (e.inputMode === "numeric" && all.length === 1)) return 4;
    return 0;
  };
  const best = all.map((e) => [score(e), e]).sort((a, b) => b[0] - a[0])[0];
  if (!best?.[0]) return false;
  put(best[1], code);
  return true;
}
