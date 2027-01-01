/** Тонкая настройка темы: оттенок, насыщенность и светлота окна, второй цвет, свечение и подписи. У каждой темы своя. */
interface Tune { hue?: number; sat?: number; deep?: number; two?: string; glow?: number; ink?: number }
type Tunes = Record<string, Tune>;
const PAINTS = ["--bg1", "--bg2", "--isl1", "--isl2", "--pop", "--pop2", "--popline", "--w1", "--w2", "--w3", "--w4"];
const TUNED = [...PAINTS, "--accent2", "--aura", "--dim", "--faint"];
const plain = new Map<string, Record<string, string>>();

/** Цвета темы, какими они записаны в themes.css */
function plainOf(id: string) {
  let base = plain.get(id);
  if (!base) {
    const probe = el("i");
    probe.dataset.theme = id;
    probe.dataset.tone = toneOf(id);
    const keep = TUNED.map((n) => [n, document.documentElement.style.getPropertyValue(n)]);
    for (const [n] of keep) document.documentElement.style.removeProperty(n);
    document.body.append(probe);
    const css = getComputedStyle(probe), own = getComputedStyle(document.documentElement);
    base = Object.fromEntries([...TUNED, "--accent"].map((n) => [n, css.getPropertyValue(n).trim()]));
    // Пятна обоев есть не у всех тем: чужие достались по наследству от нынешней
    if (id !== document.documentElement.dataset.theme) for (const n of ["--w1", "--w2", "--w3", "--w4"]) if (base[n] === own.getPropertyValue(n).trim()) base[n] = "";
    probe.remove();
    for (const [n, v] of keep) if (v) document.documentElement.style.setProperty(n, v);
    plain.set(id, base);
  }
  return base;
}

/** Цвет числами: «#rrggbb», «rgb(r g b / a)» или просто «r g b» */
function numbers(c: string) {
  if (c[0] === "#") { const h = c.length < 6 ? c.replace(/\w/g, "$&$&") : c; return [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)); }
  return (c.match(/[\d.]+/g) ?? []).map(Number);
}
function toRgb([h, s, l]: Tone) {
  const a = s * Math.min(l, 1 - l);
  return [0, 8, 4].map((n) => { const k = (n + h / 30) % 12; return Math.round(255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)))); });
}
/** Насколько ярким цвет видит глаз, от 0 до 1 */
function shine(c: number[]) {
  const [r, g, b] = c.map((v) => (v /= 255) <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4);
  return .2126 * r + .7152 * g + .0722 * b;
}
const baseHue = (id: string) => { const [r, g, b] = numbers(plainOf(id)["--bg1"]); return Math.round(toHsl(r, g, b)[0]) % 360; };

/** Красит окно или карточку темы */
function paint(e: HTMLElement, id: string, t: Tune = {}) {
  for (const n of TUNED) e.style.removeProperty(n);
  if (!Object.keys(t).length) return;
  const base = plainOf(id), light = toneOf(id) === "light", turn = t.hue === undefined ? 0 : t.hue - baseHue(id), sat = (t.sat ?? 0) / 100, deep = (t.deep ?? 0) / 100;
  if (t.hue !== undefined || sat || deep) for (const n of PAINTS) {
    if (!base[n]) continue;
    const c = numbers(base[n]), blob = n.startsWith("--w");
    let [h, s, l] = toHsl(c[0], c[1], c[2]);
    h = (h + turn + 360) % 360;
    // У серых тем своего оттенка почти нет: даём ему проступить
    if (t.hue !== undefined) s = Math.max(s, light ? .3 : .2);
    s = sat < 0 ? s * (1 + sat) : s + (1 - s) * sat * .6;
    // Подписи должны читаться при любом положении ползунка, поэтому ход небольшой
    if (!blob) l = light ? (deep < 0 ? l + deep * .07 : l + (1 - l) * deep * .8) : deep < 0 ? l * (1 + deep * .75) : l + deep * .07;
    let now = toRgb([h, s, l]);
    // Голубой и жёлтый светят сильнее синего той же светлоты: притушим, чтобы подписи не терялись
    if (!light && !blob && n !== "--popline") while (l > .02 && shine(now) > .042) now = toRgb([h, s, l *= .94]);
    const rgb = now.join(" ");
    e.style.setProperty(n, n.startsWith("--bg") ? rgb : c.length > 3 ? `rgb(${rgb} / ${c[3]})` : `rgb(${rgb})`);
  }
  if (t.two) { e.style.setProperty("--accent2", t.two); e.style.setProperty("--w2", t.two); }
  if (t.glow !== undefined) e.style.setProperty("--aura", `${t.glow}%`);
  if (t.ink) for (const n of ["--dim", "--faint"]) e.style.setProperty(n, `color-mix(in srgb, ${base[n]}, var(--ink) ${t.ink}%)`);
}

/** Подпись на кнопке с переливом: та, что читается на обоих его концах */
function onBoth(...colors: string[]) {
  const worst = (text: number) => Math.min(...colors.map((c) => { const s = shine(numbers(c)); return (Math.max(s, text) + .05) / (Math.min(s, text) + .05); }));
  return worst(.008) > worst(1) ? "#14101f" : "#fff";
}

// ---- ползунки

let bench: HTMLElement | null = null, benchReset: { f: HTMLElement; put: (on: boolean) => void } | null = null;

function tuner(s: Settings) {
  bench = el("div");
  benchReset = fold(line("Вернуть цвета темы", "Акцент и всё, что настроено здесь", button("Вернуть", () => {
    const { [shared!.settings.theme]: _, ...rest } = shared!.settings.tunes;
    setHere("tunes", rest);
    setHere("accent", "");
    dress(shared!.settings);
    drawBench(shared!.settings);
  })), false);
  drawBench(s);
  return [bench, benchReset.f];
}

function drawBench(s: Settings) {
  if (!bench) return;
  const id = s.theme, base = plainOf(id), t = s.tunes[id] ?? {};
  const next = (part: Tune) => ({ ...shared!.settings.tunes, [id]: { ...shared!.settings.tunes[id], ...part } });
  const pull = (name: string, min: number, max: number, step: number, now: number, part: (v: number) => Tune, unit = "") =>
    slider(name, min, max, step, now, (v) => dress({ ...shared!.settings, tunes: next(part(v)) }, true), (v) => { setHere("tunes", next(part(v))); dress(shared!.settings, true); }, unit);
  const hue = (name: string, now: number, part: (v: number) => Tune, tone: string) => {
    const e = pull(name, 0, 359, 1, now, part), box = e.querySelector<HTMLElement>(".slide")!;
    box.classList.add("hue");
    box.style.setProperty("--thumb", tone);
    return e;
  };
  const two = numbers(t.two ?? base["--accent2"]), twoHue = two.length > 2 ? Math.round(toHsl(two[0], two[1], two[2])[0]) % 360 : 0;
  bench.dataset.theme_id = id;
  bench.replaceChildren(
    line("Второй цвет", "Переливы на кнопках, ползунках и плеере", hue("Второй цвет", twoHue, (v) => ({ two: hueHex(v) }), "var(--accent2)")),
    line("Цвет окна", "Оттенок фона, островков и меню", hue("Цвет окна", t.hue ?? baseHue(id), (v) => ({ hue: v }), "rgb(var(--bg1))")),
    line("Насыщенность", "Левее — спокойнее, правее — сочнее", pull("Насыщенность", -100, 100, 5, t.sat ?? 0, (v) => ({ sat: v }))),
    line("Светлота", "", pull("Светлота", -100, 100, 5, t.deep ?? 0, (v) => ({ deep: v }))),
    line("Свечение сверху", "Мягкий свет за вкладками", pull("Свечение сверху", 0, 60, 2, t.glow ?? (parseInt(base["--aura"]) || 0), (v) => ({ glow: v }), "%")),
    line("Чёткость подписей", "Делает мелкий серый текст заметнее", pull("Чёткость подписей", 0, 100, 5, t.ink ?? 0, (v) => ({ ink: v }), "%")),
  );
}

/** Тему сменили: ползунки показывают её настройки, карточки — её цвета */
function markTune(s: Settings) {
  document.querySelectorAll<HTMLElement>("#inner .theme[data-id] .mini").forEach((e) => paint(e, e.dataset.theme!, s.tunes[e.dataset.theme!]));
  if (!bench?.isConnected) return;
  if (bench.dataset.theme_id !== s.theme) drawBench(s);
  benchReset!.put(!!s.accent || !!Object.keys(s.tunes[s.theme] ?? {}).length);
}
