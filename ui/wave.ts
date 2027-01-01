/** Жидкая волна внутри вкладки со звуком: высота берётся из самой музыки, цвет — из значка сайта. */
interface Wave { row: HTMLElement; canvas: HTMLCanvasElement; y: Float32Array; v: Float32Array; level: number; on: boolean }
const waves = new Map<HTMLElement, Wave>();
let heard: number[] = [], heardAt = 0, waveLast = 0, waveTime = 0;

/** Вызывается на каждое обновление вкладки */
function soundOn(row: HTMLElement, on: boolean) {
  on &&= moving();
  let w = waves.get(row);
  if (w) { w.on = on; return; }
  if (!on) return;
  const canvas = el("canvas", "wave") as unknown as HTMLCanvasElement;
  row.append(canvas);
  w = { row, canvas, y: new Float32Array(11), v: new Float32Array(11), level: 0, on };
  waves.set(row, w);
  if (waves.size === 1) { waveLast = 0; requestAnimationFrame(flow); }
}

function gotSound(m: { bands: number[] }) { heard = m.bands; heardAt = performance.now(); }

/** Цвета значка, уже подогнанные под тему: холст не понимает переменных CSS */
function waveColors(row: HTMLElement): string[] {
  const list: Tone[] = JSON.parse(row.dataset.tones || "[]"), root = getComputedStyle(document.documentElement);
  if (!list.length) return ["--accent", "--accent2"].map((p) => root.getPropertyValue(p).trim());
  const [lo, hi] = ["--tone-min", "--tone-max"].map((p) => parseFloat(root.getPropertyValue(p)));
  return list.map(([h, s, l]) => `hsl(${h.toFixed()} ${(s * 100).toFixed()}% ${Math.min(hi, Math.max(lo, l * 100))}%)`);
}

function flow(now: number) {
  const dt = Math.min(.04, waveLast ? (now - waveLast) / 1000 : .016);
  waveLast = now;
  waveTime += dt;
  // Звук замолчал или данных нет: вода успокаивается
  const live = now - heardAt < 250 ? heard : [];
  for (const [row, w] of waves) {
    w.level += ((w.on ? 1 : 0) - w.level) * Math.min(1, dt * (w.on ? 5 : 7));
    if (!row.isConnected || (!w.on && w.level < .02)) { w.canvas.remove(); waves.delete(row); continue; }
    drawWave(w, live, dt);
  }
  if (waves.size) requestAnimationFrame(flow);
}

function drawWave(w: Wave, live: number[], dt: number) {
  const { y, v, canvas, row } = w, n = y.length, W = row.clientWidth, H = row.clientHeight, k = devicePixelRatio, loud = Math.sqrt(+(row.dataset.loud ?? 1));
  if (!W) return;
  // Каждая точка на пружине и тянет за собой соседей, поэтому поверхность ведёт себя как жидкость
  for (let i = 0; i < n; i++) {
    const at = i / (n - 1) * 11, a = Math.floor(at), want = ((live[a] ?? 0) * (1 - at + a) + (live[a + 1] ?? live[a] ?? 0) * (at - a)) ** 1.9 * loud;
    const pull = ((y[i - 1] ?? y[i]) + (y[i + 1] ?? y[i])) / 2 - y[i];
    v[i] = (v[i] + ((want - y[i]) * 190 + pull * 90) * dt) * Math.exp(-13 * dt);
  }
  for (let i = 0; i < n; i++) y[i] = Math.min(1.15, Math.max(-.05, y[i] + v[i] * dt));
  const cw = Math.round(W * k), ch = Math.round(H * k);
  if (canvas.width !== cw || canvas.height !== ch) { canvas.width = cw; canvas.height = ch; }
  const g = canvas.getContext("2d")!, colors = waveColors(row);
  g.setTransform(k, 0, 0, k, 0, 0);
  g.clearRect(0, 0, W, H);
  const fill = g.createLinearGradient(0, 0, W, 0);
  colors.forEach((c, i) => fill.addColorStop(colors.length > 1 ? i / (colors.length - 1) : 0, c));
  g.fillStyle = fill;
  // Дальняя волна бледнее, выше и плывёт навстречу ближней
  for (const [alpha, high, speed, phase] of [[.4, 1, -1.1, 2], [.72, .74, 1.6, 0]] as const) {
    g.globalAlpha = alpha * w.level;
    const top = (i: number) => {
      const swell = Math.sin(i * .9 + waveTime * speed + phase) * .05 + Math.sin(i * 1.7 - waveTime * speed * 1.4) * .03;
      return H - w.level * H * Math.min(.96, Math.max(.04, .1 + y[i] * .86 * high + swell));
    };
    const x = (i: number) => i / (n - 1) * W;
    const crest = new Path2D();
    crest.moveTo(0, top(0));
    for (let i = 0; i < n - 1; i++) crest.quadraticCurveTo(x(i), top(i), (x(i) + x(i + 1)) / 2, (top(i) + top(i + 1)) / 2);
    crest.lineTo(W, top(n - 1));
    const water = new Path2D(crest);
    water.lineTo(W, H);
    water.lineTo(0, H);
    g.fill(water);
    // Блик по гребню отделяет воду от вкладки того же цвета
    g.globalAlpha = alpha * w.level * .5;
    g.strokeStyle = "#fff";
    g.lineWidth = 1;
    g.stroke(crest);
  }
}
