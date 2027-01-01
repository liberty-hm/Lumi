/** Цвет вкладки по значку сайта: до четырёх главных цветов, слева направо, как они стоят на самом значке. */
type Tone = [hue: number, saturation: number, lightness: number];
const tones = new Map<string, Promise<Tone[]>>();

async function readTones(icon: string): Promise<Tone[]> {
  const img = new Image();
  img.src = icon;
  await img.decode();
  const n = 32, c = new OffscreenCanvas(n, n).getContext("2d", { willReadFrequently: true })!;
  c.drawImage(img, 0, 0, n, n);
  const { data } = c.getImageData(0, 0, n, n);
  // 24 доли цветового круга; серые, почти белые и почти чёрные точки цвета не дают
  const bins = Array.from({ length: 24 }, () => ({ w: 0, r: 0, g: 0, b: 0, x: 0 }));
  let solid = 0;
  for (let i = 0; i < data.length; i += 4) {
    if (data[i + 3] < 128) continue;
    solid++;
    const [r, g, b] = [data[i], data[i + 1], data[i + 2]], hi = Math.max(r, g, b), lo = Math.min(r, g, b);
    if (hi - lo < 50) continue;
    const bin = bins[Math.floor(toHsl(r, g, b)[0] / 15) % 24], w = (hi - lo) / 255;
    bin.w += w; bin.r += r * w; bin.g += g * w; bin.b += b * w; bin.x += (i / 4 % n) * w;
  }
  const total = bins.reduce((s, b) => s + b.w, 0);
  if (!total || total < solid * .04) return [];
  const picked: { tone: Tone; x: number }[] = [];
  for (const b of [...bins].sort((a, b) => b.w - a.w)) {
    if (b.w < total * .05 || picked.length === 4) break;
    const tone = toHsl(b.r / b.w, b.g / b.w, b.b / b.w);
    // Близкие оттенки — это один цвет с тенями
    if (picked.every((p) => Math.abs((p.tone[0] - tone[0] + 540) % 360 - 180) > 24)) picked.push({ tone, x: b.x / b.w });
  }
  return picked.sort((a, b) => a.x - b.x).map((p) => p.tone);
}

function toHsl(r: number, g: number, b: number): Tone {
  r /= 255; g /= 255; b /= 255;
  const hi = Math.max(r, g, b), lo = Math.min(r, g, b), d = hi - lo, l = (hi + lo) / 2;
  if (!d) return [0, 0, l];
  const h = hi === r ? (g - b) / d + 6 : hi === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60 % 360, d / (1 - Math.abs(2 * l - 1)), l];
}

/** Красит вкладку; яркость подгоняется, чтобы цвет было видно и в тёмной, и в светлой теме */
function tint(row: HTMLElement, icon: string) {
  if (!icon) { delete row.dataset.tones; row.style.removeProperty("--ring"); row.style.removeProperty("--tint"); return; }
  let found = tones.get(icon);
  if (!found) {
    if (tones.size > 200) tones.clear();
    tones.set(icon, (found = readTones(icon).catch(() => [])));
  }
  found.then((list) => {
    if (row.dataset.icon !== icon) return; // значок уже сменился
    row.dataset.tones = JSON.stringify(list);
    const paint = (alpha: string) => {
      const colors = list.length
        ? list.map(([h, s, l]) => `hsl(${h.toFixed()} ${(s * 100).toFixed()}% clamp(var(--tone-min), ${(l * 100).toFixed()}%, var(--tone-max)) / ${alpha})`)
        : [`rgb(from var(--dim) r g b / ${alpha})`];
      return `linear-gradient(90deg, ${colors.length > 1 ? colors.join(", ") : `${colors[0]} 0 100%`})`;
    };
    row.style.setProperty("--ring", paint("1"));
    row.style.setProperty("--tint", list.length ? paint(".44") : "none");
  });
}
