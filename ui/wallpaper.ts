/** Обои «Дудлы»: рисунки из самого Lumi поверх мягкого градиента в цветах темы. */

/** Рисунок с центром в нуле и радиус места, которое он занимает. Классы: g — стекло, a — янтарная линия, d — янтарная точка, f — сплошной */
const old = (d: string) => `<g transform="scale(1.45) translate(-8 -8)" stroke-width="1.03"><path d="${d}"/></g>`;
const doodles: [radius: number, body: string][] = [
  // Интерфейс: вкладка, адресная строка, окно, переключатель, загрузка, котик со значка, пружина
  [23, `<rect class="g" x="-20" y="-8.500" width="40" height="17" rx="8.500"/><circle cx="-11.500" r="2.800"/><path d="M-5 0H11"/><path class="a" d="M-17.500 5A8.500 8.500 0 0 0-11.500 8.500h23A8.500 8.500 0 0 0 17.500 5"/>`],
  [24, `<rect x="-22" y="-8" width="44" height="16" rx="8"/><circle cx="-13" cy="-.7" r="3"/><path d="m-10.800 1.500 2.300 2.300M-4 0H5"/><path class="a" d="M9-3.500v7"/>`],
  [23, `<rect class="g" x="-18" y="-14" width="36" height="28" rx="6"/><path d="M-12.500-8.500h7M-1-8.500h7.500"/><circle class="d" cx="12" cy="-8.500" r="1.500"/><path d="M-7 1.500H7M-4 6.500h8"/>`],
  [17, `<rect class="g" x="-14" y="-8" width="28" height="16" rx="8"/><circle class="d" cx="6" r="4.500"/>`],
  [15, `<circle class="f" cx="-9" cy="2" r="2.300"/><circle class="f" cy="-4" r="2.300"/><circle class="f" cx="9" cy="2" r="2.300"/>`],
  [16, `<path class="g" d="M-9.500-3-9-10.500C-8.500-13-5-10.500-3.200-8.200Q0-8.700 3.200-8.200C5-10.500 8.500-13 9-10.500L9.500-3C12.500 5 8 10 0 10S-12.500 5-9.500-3Z"/><path class="a" d="M-9.500-3h19"/><circle class="d" cx="-6" cy="-6" r="1"/><circle class="f" cx="-4.200" cy="2.200" r="1.200"/><circle class="f" cx="4.200" cy="2.200" r="1.200"/><path d="M-2 4.500q1 1.300 2 0q1 1.300 2 0"/>`],
  [21, `<path d="M-18 9C-13 9-12-10-7-10S-3 6 1 6 5-3 9-3 13 1 16 1"/><circle class="d" cx="17.500" cy="1" r="1.900"/>`],
  // Цветы
  [19, [0, 72, 144, 216, 288].map((a) => `<path class="g" transform="rotate(${a})" d="M0-3C-7-6-6-15 0-15S7-6 0-3Z"/>`).join("") + `<circle class="d" r="2.600"/>`],
  [18, `<path d="M0 15C-1 8-1 4 0-2"/><path class="g" d="M0-2C-7-3-9-9-6-14-3-13-1-11 0-8 1-11 3-13 6-14 9-9 7-3 0-2Z"/><path d="M0 9C4 3 9 3 12 4 10 9 5 11 0 9Z"/>`],
  // Небо
  [21, `<circle class="g" r="9"/><ellipse class="a" rx="18" ry="5" transform="rotate(-22)"/>`],
  [15, `<path class="g" d="M8 4A11 11 0 1 1-3-11 8.500 8.500 0 0 0 8 4Z"/><circle class="d" cx="8" cy="-8" r="1.500"/>`],
  [14, `<path d="M0-12C1-3.500 3.500-1 12 0 3.500 1 1 3.500 0 12-1 3.500-3.500 1-12 0-3.500-1-1-3.500 0-12Z"/>`],
  // Сеть и быт
  [15, old("M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12ZM2 8h12M8 2c2 2 2.500 4 2.500 6S10 12 8 14M8 2C6 4 5.500 6 5.500 8S6 12 8 14")],
  [15, `<path d="M-8-10 11-3 2.500.5-1 9Z"/>`],
  [16, old("M6 4a1.500 1.500 0 0 1 3 0h3v3a1.500 1.500 0 0 1 0 3v3H3v-3a1.500 1.500 0 0 0 0-3V4Z")],
  [15, `<rect class="g" x="-9" y="-3" width="18" height="13" rx="4"/><path d="M-5.500-3v-3.500a5.500 5.500 0 0 1 11 0V-3"/><path class="a" d="M0 2.500v2.500"/>`],
  [15, old("M8 13.500C3 10 2 7.500 2 5.500A3 3 0 0 1 8 4.500a3 3 0 0 1 6 1c0 2-1 4.500-6 8Z")],
  [17, `<path class="g" d="M-10-4H7v6a7 7 0 0 1-7 7h-3a7 7 0 0 1-7-7Z"/><path d="M7-2h1.500a3.500 3.500 0 0 1 0 7H6"/><path class="a" d="M-5-13c-2 2.500 2 3 0 5.500M2-13c-2 2.500 2 3 0 5.500"/>`],
  [17, old("M4.500 12.500h7a3 3 0 0 0 .3-6A4 4 0 0 0 4.200 7a2.800 2.800 0 0 0 .3 5.500Z")],
  [15, `<path d="M-5 8.500V-7L9-10V5.500"/><circle class="g" cx="-8.500" cy="8.500" r="3.500"/><circle class="g" cx="5.500" cy="5.500" r="3.500"/>`],
  // Мелочь для промежутков
  [6, `<circle r="2.600"/>`], [6, `<path d="M-3.500 0h7M0-3.500v7"/>`], [4, `<circle class="d" r="1.400"/>`], [4, `<circle class="f" r="1.200"/>`],
];

/** Узор режется на ряды: каждый рисунок целиком лежит в своём ряду, поэтому ряды могут появляться каскадом */
const ROW = 82, EDGE = 32, ROWS = 28;

/** Ряды узора. Рисунки разбросаны, а края плитки сходятся */
function doodleRows(size = ROW * 10): string {
  let seed = 20;
  const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
  const placed: [x: number, y: number, r: number][] = [], far = (a: number, b: number) => { const d = Math.abs(a - b); return Math.min(d, size - d); };
  const rows: string[] = Array(size / ROW).fill("");
  const put = (i: number, tries: number, gap: number) => {
    const [r, body] = doodles[i];
    for (; tries; tries--) {
      const x = rnd() * size, y = rnd() * size;
      if (placed.some(([a, b, q]) => Math.hypot(far(x, a), far(y, b)) < r + q + gap)) continue;
      placed.push([x, y, r]);
      const turn = ((rnd() - .5) * 50).toFixed();
      const row = Math.floor(y / ROW), cy = (y - row * ROW + EDGE).toFixed(1);
      for (const cx of [x - size, x, x + size]) if (cx > -r && cx < size + r) rows[row] += `<g transform="translate(${cx.toFixed(1)} ${cy}) rotate(${turn})">${body}</g>`;
      return;
    }
  };
  // Сначала каждый рисунок по нескольку раз, крупные первыми, затем мелочь в оставшиеся места
  const big = doodles.map((_, i) => i).filter((i) => doodles[i][0] > 10).sort((a, b) => doodles[b][0] - doodles[a][0]);
  for (let k = 0; k < 7; k++) for (const i of big) put(i, 300, 9);
  for (let k = 0; k < 130; k++) put(doodles.length - 4 + k % 4, 12, 10);
  const high = ROW + EDGE * 2;
  return `<svg width="0" height="0"><defs>${rows.map((r, i) => `<pattern id="doodles${i}" width="${size}" height="${high}" patternUnits="userSpaceOnUse">${r}</pattern>`).join("")}</defs></svg>`
    + Array.from({ length: ROWS }, (_, i) => `<svg class="row-of" style="--n:${i};top:${i * ROW - EDGE}px;height:${high}px"><rect width="100%" height="100%" fill="url(#doodles${i % rows.length})"/></svg>`).join("");
}

const spots = [[80, 10], [60, 28], [35, 25], [25, 60], [20, 90], [40, 72], [65, 75], [75, 40]];
let wallTurn = 0;

/** Цвета градиента переходят по кругу; вызывается на каждую новую вкладку */
function turnWall(by = 1) {
  wallTurn += by;
  document.querySelectorAll<HTMLElement>("#wall i").forEach((e, i) => {
    const [x, y] = spots[(wallTurn + i * 2) % spots.length];
    e.style.translate = `${((x - 45) / .9).toFixed(1)}% ${((y - 45) / .9).toFixed(1)}%`;
  });
}

let wallGone = 0;

/** Обои появляются каскадом сверху вниз и так же уходят снизу вверх; движение описано в shell.css */
function hangWall(s: Settings) {
  const wall = $("wall");
  wall.style.opacity = String(s.wall / 100);
  if (wall.dataset.kind === s.wallpaper) return;
  wall.dataset.kind = s.wallpaper;
  wall.style.setProperty("--rows", String(Math.ceil(innerHeight / ROW)));
  clearTimeout(wallGone);
  if (s.wallpaper === "none") {
    wall.classList.add("off");
    wallGone = window.setTimeout(() => wall.replaceChildren(), moving() ? 900 : 0);
    return;
  }
  if (!wall.childElementCount) {
    wall.innerHTML = `<i></i><i></i><i></i><i></i><div>${doodleRows()}</div>`;
    turnWall(0);
    // Начальное положение должно попасть в стили, иначе двигаться будет не от чего
    if (pageKey) for (const e of wall.querySelectorAll("i, .row-of")) getComputedStyle(e).opacity;
  }
  wall.classList.remove("off");
}
