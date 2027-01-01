/** Текст из рамки: распознаёт снимок и показывает, что вышло. Всё происходит на этом компьютере, в отдельном потоке. */
interface Cut { x: number; y: number; w: number; h: number }

// Распознаватель большой и нужен редко: приходит при первом чтении, а без дела закрывается
let reader: Worker | null = null, readerRest = 0, readerCame: ((parts: string[]) => void) | null = null;

/** Внутри потока: распаковать, запустить и читать снимки по одному */
const readerJob = async (self: any) => {
  let api: any, english: any, core: any, ready: Promise<void>;
  const open = async (b64: string) => new Uint8Array(await new Response(new Blob([Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))]).stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer());
  const start = async (parts: string[]) => {
    const [wasm, ...langs] = await Promise.all(parts.map(open));
    core = await self.TesseractCore({ wasmBinary: wasm, print() {}, printErr() {} });
    ["rus", "eng", "ukr"].forEach((n, i) => core.FS.writeFile(`${n}.traineddata`, langs[i]));
    api = new core.TessBaseAPI();
    if (api.Init(".", "rus+eng+ukr", 1)) throw new Error("init");
  };
  self.onmessage = async ({ data: m }: MessageEvent) => {
    try {
      if (m.parts) { ready = start(m.parts); ready.catch(() => {}); return; }
      await ready;
      core.FS.writeFile("/input", m.image);
      const look = (by: any, mode: number): [string, number] => {
        by.SetPageSegMode(mode);
        by.SetImageFile(1, 0);
        by.Recognize(null);
        return [by.GetUTF8Text(), by.MeanTextConf()];
      };
      let text = "", sure = 0;
      // Сначала как страницу, потом как один кусок текста
      for (const mode of [3, 6]) {
        [text, sure] = look(api, mode);
        if (text.trim() && sure > 45) break;
      }
      // В английском тексте попадаются слова, принятые за русские: сверяемся с чтением только по-английски
      const own = text.match(/[а-яёіїєґ]/gi)?.length ?? 0, latin = text.match(/[a-z]/gi)?.length ?? 0;
      if (own && latin > own * 3) {
        if (!english) { english = new core.TessBaseAPI(); english.Init(".", "eng", 1); }
        const [again, surer] = look(english, 3);
        if (surer >= sure) [text, sure] = [again, surer];
      }
      self.postMessage({ text: sure > 25 && /[\p{L}\d]/u.test(text) ? text : "" });
    } catch (e) { self.postMessage({ bad: String(e) }); }
  };
};

async function wakeReader() {
  if (reader) return reader;
  const [code, ...parts] = await new Promise<string[]>((done) => { readerCame = done; send("read_lib"); });
  const url = URL.createObjectURL(new Blob([code, `;(${readerJob})(self)`], { type: "text/javascript" }));
  reader = new Worker(url);
  URL.revokeObjectURL(url);
  reader.postMessage({ parts });
  return reader;
}

/** Кусок снимка крупнее и серым: так буквы читаются увереннее. Светлое на тёмном переворачиваем */
function prepare(img: HTMLImageElement, c: Cut) {
  const W = img.naturalWidth, H = img.naturalHeight, x = Math.round(c.x * W), y = Math.round(c.y * H), w = Math.max(1, Math.min(W - x, Math.round(c.w * W))), h = Math.max(1, Math.min(H - y, Math.round(c.h * H)));
  const k = Math.max(1, Math.min(3, Math.sqrt(9e6 / (w * h)))), edge = 24, canvas = document.createElement("canvas"), g = canvas.getContext("2d", { willReadFrequently: true })!;
  const cw = canvas.width = Math.round(w * k), ch = canvas.height = Math.round(h * k);
  g.imageSmoothingQuality = "high";
  g.drawImage(img, x, y, w, h, 0, 0, cw, ch);
  const d = g.getImageData(0, 0, cw, ch).data, grey = new Uint8Array(cw * ch), count = new Uint32Array(256);
  for (let i = 0; i < grey.length; i++) count[grey[i] = Math.round(d[i * 4] * .299 + d[i * 4 + 1] * .587 + d[i * 4 + 2] * .114)]++;
  let paper = 0, seen = 0;
  while ((seen += count[paper]) < grey.length / 2) paper++;
  const dark = paper < 110, fw = cw + edge * 2, fh = ch + edge * 2, head = new TextEncoder().encode(`P5\n${fw} ${fh}\n255\n`), out = new Uint8Array(head.length + fw * fh).fill(dark ? 255 - paper : paper);
  out.set(head);
  for (let r = 0; r < ch; r++) for (let i = 0; i < cw; i++) { const v = grey[r * cw + i]; out[head.length + (r + edge) * fw + edge + i] = dark ? 255 - v : v; }
  return out;
}

// Обведённое место картинкой: снимок приходит чуть позже текста
let cutShot: Promise<HTMLCanvasElement> | null = null, cutCame: ((c: HTMLCanvasElement) => void) | null = null;
const awaitCut = () => { cutShot = new Promise((done) => { cutCame = done; }); };

function gotCut(data: string, cut: Cut & { text?: string }) {
  const img = new Image(), came = cutCame;
  img.onload = () => {
    const c = document.createElement("canvas"), W = img.naturalWidth, H = img.naturalHeight, x = Math.round(cut.x * W), y = Math.round(cut.y * H);
    c.width = Math.max(1, Math.min(W - x, Math.round(cut.w * W))); c.height = Math.max(1, Math.min(H - y, Math.round(cut.h * H)));
    c.getContext("2d")!.drawImage(img, -x, -y);
    came?.(c);
  };
  img.src = data;
  if (!cut.text) readCut(data, cut);
}

async function bytes64(b: Blob): Promise<string> {
  return new Promise((done) => { const r = new FileReader(); r.onload = () => done((r.result as string).split(",")[1]); r.readAsDataURL(b); });
}
const pngOf = (c: HTMLCanvasElement) => new Promise<Blob>((done) => c.toBlob((b) => done(b!), "image/png"));

/** Точки снизу вверх по три байта: такую картинку из буфера берёт любая программа */
function dibOf(c: HTMLCanvasElement): Blob {
  const w = c.width, h = c.height, row = (w * 3 + 3) & ~3, d = c.getContext("2d")!.getImageData(0, 0, w, h).data, out = new Uint8Array(40 + row * h), v = new DataView(out.buffer);
  v.setUint32(0, 40, true); v.setInt32(4, w, true); v.setInt32(8, h, true); v.setUint16(12, 1, true); v.setUint16(14, 24, true); v.setUint32(20, row * h, true);
  for (let y = 0; y < h; y++) for (let x = 0, i = (h - 1 - y) * w * 4, o = 40 + y * row; x < w; x++, i += 4) { out[o++] = d[i + 2]; out[o++] = d[i + 1]; out[o++] = d[i]; }
  return new Blob([out]);
}

async function takePicture(save: boolean) {
  const shot = cutShot;
  closeMenu();
  const c = await shot;
  if (!c) return;
  const text = await bytes64(await pngOf(c));
  if (!save) { send("pic_copy", { text, dib: await bytes64(dibOf(c)) }); return; }
  const now = new Date(), two = (n: number) => String(n).padStart(2, "0");
  send("pic_save", { text, when: `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())} ${two(now.getHours())}-${two(now.getMinutes())}-${two(now.getSeconds())}` });
}

async function readCut(data: string, cut: Cut) {
  clearTimeout(readerRest);
  let text = "";
  try {
    const img = new Image();
    img.src = data;
    const [worker] = await Promise.all([wakeReader(), img.decode()]);
    text = await new Promise<string>((done, fail) => {
      worker.onmessage = (e) => e.data.bad ? fail(e.data.bad) : done(e.data.text);
      worker.onerror = fail;
      const image = prepare(img, cut);
      worker.postMessage({ image }, [image.buffer]);
    });
  } catch { reader?.terminate(); reader = null; }
  readerRest = window.setTimeout(() => { reader?.terminate(); reader = null; }, 180_000);
  // Лишние пробелы и пустые строки распознаватель добавляет сам
  send("read", { text: text.replace(/[ \t]+$/gm, "").replace(/\n{3,}/g, "\n\n").trim() });
}

/** Окошко под кнопкой: точки, пока читается, потом сам текст. Его можно поправить и перевести */
function gotRead(m: { busy?: boolean; fresh?: boolean; text?: string }) {
  const old = $("menu").hidden ? null : $("menu").querySelector<HTMLElement>(".trans.read");
  // Пока читалось, окошко закрыли
  if (!m.busy && !m.fresh && !old) return;
  if (m.busy || m.fresh) awaitCut();
  const box = el("div", "trans read"), head = el("div", "say"), body = el("div", "told"), foot = el("div", "acts");
  head.append(el("b", "", "Текст"), el("small", "cut", m.busy ? "Читаю…" : m.text ? "Уже скопирован" : ""));
  if (m.busy) body.append(...[0, 1, 2].map(() => el("i", "dotty")));
  else if (!m.text) { body.classList.add("dim"); body.textContent = "Здесь текст не прочитался. Обведи его ещё раз, чуть шире"; }
  const own = m.text ? ownText(m.text) : null;
  if (own) foot.append(button("Перевести", () => send("tr_text", { text: own.value }), "main"), button("Скопировать", () => { closeMenu(); send("copy", { text: own.value }); }));
  const pic = el("div", "pic"), act = (icon: string, text: string, save: boolean) => { const b = button(text, () => takePicture(save)); b.prepend(svg(icon)); return b; };
  pic.append(el("small", "", "Картинкой"), act("copy", "Скопировать", false), act("save", "Сохранить", true));
  box.append(head, ...(own ? [own] : []), body, el("div", "tongues"), foot, pic);
  if (!old) { popMenu($("grab"), [box]); return; }
  const was = old.offsetHeight;
  old.replaceWith(box);
  menuGrew();
  setTimeout(menuGrew, 260);
  if (moving()) play(box, [{ height: `${was}px`, opacity: 0 }, { height: `${box.offsetHeight}px`, opacity: 1 }], 240);
}
