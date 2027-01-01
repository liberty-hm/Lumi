// Что сейчас выделено на странице: в тексте, в поле ввода (кроме пароля) или в рамке того же сайта
(() => {
  const look = (d) => {
    const e = d.activeElement;
    if (/^(input|textarea)$/i.test(e?.localName ?? "") && e.type !== "password") try { const t = e.value.slice(e.selectionStart, e.selectionEnd); if (t.trim()) return t; } catch {}
    const t = String(d.getSelection() ?? "");
    if (t.trim()) return t;
    for (const f of d.querySelectorAll("iframe")) try { const t = f.contentDocument && look(f.contentDocument); if (t) return t; } catch {}
    return "";
  };
  return look(document).trim();
})()
