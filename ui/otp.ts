/** Коды входа: окошко под ключом, чтение QR и раздел настроек. Сами ключи сюда не попадают, только готовые коды. */
interface Code { id: number; issuer: string; name: string; site: string; fits: boolean; code: string; left: number; period: number }

const spaced = (c: string) => c.length === 7 ? `${c.slice(0, 3)} ${c.slice(3)}` : `${c.slice(0, c.length / 2)} ${c.slice(c.length / 2)}`;
const pageHost = () => omni.active && !omni.active.inner ? site(omni.active.url) : "";

/** Значок сайта ищем среди открытых вкладок и закладок: сеть для этого не трогаем */
function codeIcon(c: { issuer: string; site: string }, fits = false) {
  const icon = (fits && omni.active?.icon) || (c.site && (omni.tabs.find((t) => t.icon && site(t.url) === c.site) ?? marks.find((m) => m.icon && site(m.url) === c.site))?.icon) || "";
  return siteIcon(c.issuer || "•", icon);
}

function ring(c: Code) {
  const s = svg("clock"), ns = "http://www.w3.org/2000/svg", circle = (cls: string) => { const e = document.createElementNS(ns, "circle"); for (const [k, v] of Object.entries({ class: cls, cx: 8, cy: 8, r: 6, pathLength: 1 })) e.setAttribute(k, String(v)); return e; };
  const run = circle("run");
  run.style.animationDuration = `${c.period}ms`;
  run.style.animationDelay = `${c.left - c.period}ms`;
  s.replaceChildren(circle("base"), run);
  s.classList.add("ring");
  return s;
}

let codeTimer = 0;
const codeRows = () => [...$("menu").querySelectorAll<HTMLElement>(".row.otp")];

/** Пришли коды: открыть окошко или обновить цифры в открытом */
function gotCodes(m: { list: Code[]; open: boolean; logins: Login[] }) {
  clearTimeout(codeTimer);
  if (m.open) codeMenu(m.list, m.logins);
  else {
    if ($("menu").hidden || !codeRows().length) return;
    for (const r of codeRows()) {
      const c = m.list.find((c) => String(c.id) === r.dataset.id), box = r.querySelector(".code")!;
      if (!c) continue;
      r.querySelector(".ring")!.replaceWith(ring(c));
      if (box.textContent !== spaced(c.code)) { box.textContent = spaced(c.code); swapIn(box); }
    }
  }
  if (m.list.length) codeTimer = window.setTimeout(() => { if (!$("menu").hidden && codeRows().length) send("otp", { again: true }); }, Math.min(...m.list.map((c) => c.left)) + 40);
}

function codeRow(c: Code) {
  const b = el("button", "row otp"), text = el("span", "name");
  text.append(el("b", "cut", c.issuer), ...(c.name ? [el("small", "cut", c.name)] : []));
  b.append(codeIcon(c, c.fits), text, el("span", "code", spaced(c.code)), ring(c));
  b.dataset.id = String(c.id);
  b.title = "Скопировать код";
  b.onclick = () => { send("otp_copy", { id: c.id }); closeMenu(); };
  return b;
}

function codeMenu(list: Code[], logins: Login[]) {
  const here = pageHost(), rows: HTMLElement[] = [];
  for (const c of list) {
    rows.push(codeRow(c));
    if (c.fits) rows.push(item("pen", `Вставить на ${here}`, "", () => send("otp_fill", { id: c.id })));
  }
  if (rows.length && list.some((c) => c.fits) && list.some((c) => !c.fits)) rows.splice(list.filter((c) => c.fits).length * 2, 0, el("hr"));
  popMenu($("codes"), [
    ...(logins.length ? [...logins.slice(0, 5).map(loginRow), el("hr")] : []),
    ...(rows.length ? rows : [el("div", "empty", "Здесь будут коды для входа на сайты. Включи на сайте двухэтапный вход, и когда он покажет QR-код, нажми «Считать QR».")]),
    el("hr"),
    item("scan", "Считать QR со страницы", "", () => send("otp_scan"), !here),
    item("plus", "Добавить по-другому", "", () => openSection("otp")),
    ...(rows.length ? [item("gear", "Управление кодами", "", () => openSection("otp"))] : []),
    item("lock", "Пароли", "", () => openSection("pass")),
  ]);
}

// ---- чтение QR

let qrReady: (() => void) | null = null;
/** Библиотека большая и нужна редко, поэтому приходит только при первом чтении */
const qrLib = () => (window as any).jsQR ? Promise.resolve() : new Promise<void>((done) => { qrReady = done; send("qr_lib"); });

/** Пёстрые квадраты на снимке: QR-коды стоят отдельно, вокруг каждого есть светлое поле */
function squares(d: ImageData) {
  const C = 8, W = Math.floor(d.width / C), H = Math.floor(d.height / C), busy = new Uint8Array(W * H), out: [number, number, number, number][] = [];
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    let lo = 255, hi = 0;
    for (let j = 0; j < C; j++) for (let i = 0; i < C; i++) { const v = d.data[((y * C + j) * d.width + x * C + i) * 4 + 1]; if (v < lo) lo = v; if (v > hi) hi = v; }
    busy[y * W + x] = hi - lo > 70 ? 1 : 0;
  }
  for (let at = 0; at < busy.length; at++) {
    if (busy[at] !== 1) continue;
    let [l, t, r, b] = [W, H, 0, 0];
    const todo = [at];
    busy[at] = 2;
    while (todo.length) {
      const i = todo.pop()!, x = i % W, y = (i - x) / W;
      l = Math.min(l, x); r = Math.max(r, x); t = Math.min(t, y); b = Math.max(b, y);
      for (let v = Math.max(0, y - 1); v <= Math.min(H - 1, y + 1); v++) for (let u = Math.max(0, x - 1); u <= Math.min(W - 1, x + 1); u++) if (busy[v * W + u] === 1) { busy[v * W + u] = 2; todo.push(v * W + u); }
    }
    const w = r - l + 1, h = b - t + 1;
    if (Math.min(w, h) >= 6 && Math.max(w, h) / Math.min(w, h) < 1.4) out.push([l * C, t * C, w * C, h * C]);
  }
  return out.sort((a, b) => b[2] * b[3] - a[2] * a[3]).slice(0, 12);
}

/** Все QR-коды картинки: сначала каждый квадрат отдельно, потом картинка целиком в разных размерах */
async function readQr(img: CanvasImageSource, w: number, h: number): Promise<string[]> {
  await qrLib();
  const found = new Set<string>(), most = Math.max(w, h), canvas = document.createElement("canvas"), g = canvas.getContext("2d", { willReadFrequently: true })!;
  /** Рисует часть картинки в размере k и отдаёт точки */
  const take = (x: number, y: number, pw: number, ph: number, k: number, pad = 0) => {
    canvas.width = Math.max(1, Math.round(pw * k) + pad * 2);
    canvas.height = Math.max(1, Math.round(ph * k) + pad * 2);
    g.fillStyle = "#fff";
    g.fillRect(0, 0, canvas.width, canvas.height);
    g.imageSmoothingQuality = "high";
    g.drawImage(img, x, y, pw, ph, pad, pad, canvas.width - pad * 2, canvas.height - pad * 2);
    return g.getImageData(0, 0, canvas.width, canvas.height);
  };
  // Возвращает true, когда нужный код найден. Между попытками интерфейс успевает отрисоваться
  const look = async (d: ImageData) => {
    const q = (window as any).jsQR(d.data, d.width, d.height);
    if (q?.data) found.add(q.data);
    await new Promise((r) => setTimeout(r));
    return /^otpauth/i.test(q?.data ?? "");
  };
  const k = Math.min(1, 1600 / most);
  for (const [x, y, sw, sh] of squares(take(0, 0, w, h, k))) {
    const size = Math.max(sw, sh), edge = 4;
    if (await look(take(x / k - edge, y / k - edge, sw / k + edge * 2, sh / k + edge * 2, size < 300 ? k * 2 : Math.min(k, 900 / size * k), 24))) return [...found];
  }
  for (const s of [Math.min(most, 1600), 1000, 600, most * 2]) if ((s <= most || most < 900) && await look(take(0, 0, w, h, s / most))) break;
  return [...found];
}

async function addFrom(img: CanvasImageSource, w: number, h: number, page: boolean) {
  const all = await readQr(img, w, h), good = all.filter((t) => /^otpauth/i.test(t));
  if (good.length) for (const text of good) send("otp_add", { text, page });
  else notice(all.length ? "Этот QR-код не для кодов входа" : page ? "QR-код не нашёлся. Прокрути страницу, чтобы он был виден целиком" : "На картинке не нашёлся QR-код");
}

function gotShot(data: string) {
  const img = new Image();
  img.onload = () => addFrom(img, img.naturalWidth, img.naturalHeight, true);
  img.onerror = () => notice("Не получилось снять страницу");
  img.src = data;
}

async function addPicture(file?: File | null) {
  if (!file) return;
  const img = await createImageBitmap(file).catch(() => null);
  if (!img) { notice("Это не картинка"); return; }
  await addFrom(img, img.width, img.height, false);
  img.close();
}

function pickFile(accept: string, then: (f: File) => void) {
  const i = document.createElement("input");
  Object.assign(i, { type: "file", accept, id: "file", hidden: true });
  $("file")?.remove();
  document.body.append(i);
  i.onchange = () => { if (i.files?.[0]) then(i.files[0]); i.remove(); };
  i.click();
}

// ---- раздел настроек

function field(name: string, type = "text", value = "") {
  const i = document.createElement("input");
  Object.assign(i, { type, placeholder: name, value, spellcheck: false, autocomplete: "off", className: "field" });
  i.setAttribute("aria-label", name);
  return i;
}
const onEnter = (run: () => void, ...list: HTMLInputElement[]) => list.forEach((i) => { i.onkeydown = (e) => { if (e.key === "Enter") run(); }; });

let codeEdited = 0;
const redraw = () => { shown = "["; drawSettings(); };

function codeSettings(g: Shared): HTMLElement[] {
  const list = g.otp.map((c) => {
    if (c.id === codeEdited) {
      const a = field("Сайт", "text", c.issuer), b = field("Имя или почта", "text", c.name), l = el("div", "line"), done = () => { send("otp_edit", { id: c.id, issuer: a.value, name: b.value }); codeEdited = 0; redraw(); };
      onEnter(done, a, b);
      l.append(a, b, button("Готово", done, "main"));
      setTimeout(() => a.select());
      return l;
    }
    const l = line(c.issuer, c.name || "Без имени", button("Изменить", () => { codeEdited = c.id; redraw(); }), risky("Удалить", () => send("otp_remove", { id: c.id })));
    l.prepend(codeIcon(c));
    return l;
  });
  const name = field("Сайт"), key = field("Ключ"), add = () => {
    if (!key.value.trim()) { key.focus(); return; }
    send("otp_add", { text: key.value, issuer: name.value });
  };
  onEnter(add, name, key);
  key.onpaste = (e) => { const f = [...(e.clipboardData?.files ?? [])][0]; if (f) { e.preventDefault(); addPicture(f); } };
  const pass = field("Пароль копии", "password"), withPass = (run: () => void) => () => {
    if (pass.value.length < 8) { notice("Пароль копии — не короче 8 знаков"); pass.focus(); return; }
    run();
  };
  const manual = el("div", "line");
  manual.append(name, key, button("Добавить", add, "main"));
  return [
    list.length ? card(...list) : card(el("div", "empty", "Кодов пока нет. Их показывает кнопка с ключом вверху")),
    ...(list.length ? [el("div", "note", "Прежде чем удалить код, выключи двухэтапный вход на самом сайте, иначе туда будет не войти.")] : []),
    el("h2", "", "Добавить"),
    card(
      line("QR-код на странице", "Открой на сайте настройку двухэтапного входа и нажми ключ вверху → «Считать QR»"),
      line("Картинка с QR-кодом", "Снимок или фото. Так же переносится Google Authenticator: Меню → Перенести аккаунты → Экспорт", button("Выбрать картинку", () => pickFile("image/*", addPicture))),
      manual,
    ),
    el("h2", "", "Защита"),
    card(line("Спрашивать PIN или отпечаток", "Перед показом кодов и вставкой паролей, раз в 5 минут. Проверяет сама Windows", toggle("Спрашивать PIN или отпечаток", g.otp_lock, (on) => send("otp_lock", { on })))),
    el("h2", "", "Резервная копия"),
    card(
      line("Пароль копии", "Без него файл не открыть, восстановить пароль нельзя", pass),
      line("Сохранить в файл", !g.otp.length ? "Сохранять пока нечего" : g.otp_saved ? "Все коды уже есть в копии" : "Есть коды, которых нет в копии. После переустановки Windows без неё их не вернуть", button("Сохранить", withPass(() => send("otp_save", { password: pass.value })), g.otp.length && !g.otp_saved ? "main" : "")),
      line("Вернуть из файла", "Добавит те, которых здесь нет", button("Выбрать файл", withPass(() => pickFile(".lumi,.violet", async (f) => send("otp_load", { password: pass.value, text: f.size < 4e6 ? await f.text() : "" }))))),
    ),
  ];
}
