/** Обои: рисунки поверх мягкого градиента в цветах темы. */

/** Рисунок с центром в нуле и радиус места, которое он занимает. Классы: g — стекло, a — янтарная линия, d — янтарная точка, f — сплошной */
const old = (d: string) => `<g transform="scale(1.45) translate(-8 -8)" stroke-width="1.03"><path d="${d}"/></g>`;
type Doodle = [radius: number, body: string];
const doodles: Doodle[] = [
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

/** Мелочь стоит в конце списка дудлов и нужна всем узорам */
const specks = doodles.slice(-4);
const some = (...list: number[]) => list.map((i) => doodles[i]);

const cats: Doodle[] = [
  ...some(5, 16, 17),
  // Сидит спиной, спит, лапка, рыбка, клубок, колокольчик
  [20, `<path class="g" d="M-7 14C-12 5-6-1-5-5V-13L-1.800-10H1.800L5-13V-5C6-1 12 5 7 14Z"/><path class="a" d="M7.500 12.500C15 13 16 6 12 2.500"/>`],
  [22, `<path class="g" d="M-16 9C-20 0-10-6-2-6 9-8 19-3 17 9Z"/><path d="M-15 4-15.500-4-11-1.500h4L-2.500-4-3 4"/><path d="M-12 3.500q1.500 1.200 3 0M-8 3.500q1.500 1.200 3 0"/><path class="a" d="M17 9C12 9 9 8 7 5"/><path d="M5-15h5l-5 5h5"/>`],
  [14, `<path class="g" d="M0 0C4 0 8 4 7 7.500S2 9 0 9-6 11-7 7.500-4 0 0 0Z"/><ellipse class="g" cx="-8.500" cy="-1" rx="2.300" ry="3.200"/><ellipse class="g" cx="-3.200" cy="-5.500" rx="2.400" ry="3.500"/><ellipse class="g" cx="3.200" cy="-5.500" rx="2.400" ry="3.500"/><ellipse class="g" cx="8.500" cy="-1" rx="2.300" ry="3.200"/>`],
  [19, `<path class="g" d="M-15 0C-9-9 3-9 9 0 3 9-9 9-15 0Z"/><path class="g" d="M9 0 17-6.500V6.500Z"/><circle class="d" cx="-9" cy="-1.500" r="1.500"/><path d="M-3.500-4q3 4 0 8M1.500-3.500q2.500 3.500 0 7"/>`],
  [18, `<circle class="g" cx="-2" r="10.500"/><path d="M-11-5C-5-6 4-2 7 5M-12 1C-6-1 0 2 3 9M-6-9.500C0-9 6-5 8.400 0"/><path class="a" d="M-2 10.500C6 11 9 7 12 10S17 9 17 9"/>`],
  [14, `<path class="g" d="M-9 5C-6 2-7-9 0-9S6 2 9 5Z"/><path d="M0-9v-3"/><circle class="d" cy="8.500" r="2.200"/>`],
];
const space: Doodle[] = [
  ...some(9, 10, 11, 11),
  // Ракета, тарелка, комета, созвездия, галактика, Земля
  [21, `<path class="g" d="M0-17C7-11 7-2 5 7H-5C-7-2-7-11 0-17Z"/><circle class="d" cy="-5" r="2.400"/><path d="M-5.800 0-11 9-5 7M5.800 0 11 9 5 7"/><path class="a" d="M-2.500 10C-2.500 14 0 17 0 17S2.500 14 2.500 10"/>`],
  [20, `<path d="M-7-2.500C-7-13 7-13 7-2.500"/><ellipse class="g" cy="0" rx="17" ry="5"/><circle class="d" cx="-9" r="1.300"/><circle class="d" cy="1.500" r="1.300"/><circle class="d" cx="9" r="1.300"/><path d="M-6 8-9 15M0 8.500V15M6 8 9 15"/>`],
  [19, `<circle class="g" cx="9" cy="9" r="5"/><path class="a" d="M3 5-13-10M7 2-3-14M1 10-14 2"/>`],
  [24, `<path d="M-20 7-10-6 2-1 9-13 20-5"/><circle class="f" cx="-20" cy="7" r="2.200"/><circle class="d" cx="-10" cy="-6" r="2.600"/><circle class="f" cx="2" cy="-1" r="2.200"/><circle class="f" cx="9" cy="-13" r="2.200"/><circle class="d" cx="20" cy="-5" r="2.200"/>`],
  [22, `<path d="M-15-9-2-11 3 1-8 6ZM3 1 17 9"/><circle class="f" cx="-15" cy="-9" r="2.200"/><circle class="f" cx="-2" cy="-11" r="2.200"/><circle class="d" cx="3" cy="1" r="2.600"/><circle class="f" cx="-8" cy="6" r="2.200"/><circle class="f" cx="17" cy="9" r="2.200"/>`],
  [18, `<path d="M0 0C3-4 9-1 7 5S-6 12-12 4-6-14 5-13 17-4 15 2"/><path class="a" d="M0 0C-3 3-7 1-6-3S2-8 6-6"/>`],
  [15, `<circle class="g" r="11"/><path d="M-10-4C-5-6-4 0-1-1S1-8 5-9.500M-6 9C-5 5 1 7 4 4S8 1 11 2"/>`],
];
const garden: Doodle[] = [
  ...some(7, 8, 7),
  // Ветка, гриб, бабочка, кактус, вишня, лист, пчела
  [20, `<path d="M0 17C-1 7 1-3 0-15"/><path class="g" d="M0 10C-8 11-11 6-11 2-5 1-1 4 0 10ZM0 5C8 6 11 1 11-3 5-4 1-1 0 5ZM0-2C-7-1-9-6-9-9-4-10-1-7 0-2ZM0-7C6-7 8-11 8-14 3-15 0-12 0-7Z"/>`],
  [17, `<path class="g" d="M-14 1C-14-9-7-13 0-13S14-9 14 1C8 3-8 3-14 1Z"/><path d="M-4 2.500C-4 7-5 9-5 12.500Q0 14.500 5 12.500C5 9 4 7 4 2.500"/><circle class="d" cx="-6" cy="-4" r="1.900"/><circle class="d" cx="1" cy="-8" r="1.900"/><circle class="d" cx="7" cy="-3" r="1.900"/>`],
  [19, `<path class="g" d="M0-2C-4-12-16-14-16-6-16 0-8 2 0 1ZM0-2C4-12 16-14 16-6 16 0 8 2 0 1ZM0 1C-8 2-12 6-9 10S-1 8 0 1ZM0 1C8 2 12 6 9 10S1 8 0 1Z"/><path class="a" d="M0 8V-5M0-5-4-11M0-5 4-11"/>`],
  [19, `<path class="g" d="M-5 6V-9A5 5 0 0 1 5-9V6Z"/><path d="M-5 0H-8A3 3 0 0 1-11-3V-6M5-3H8A3 3 0 0 0 11-6V-9M0-9v3M0-2v3"/><path class="a" d="M-8 6H8L6 16H-6Z"/>`],
  [17, `<path d="M-6 5C-5-4 0-10 7-13 6-5 6 0 6 3"/><circle class="g" cx="-6.500" cy="9" r="4.800"/><circle class="g" cx="6.500" cy="7.500" r="4.800"/><path class="g" d="M7-13C12-16 16-13 16-9 12-8 8-9 7-13Z"/>`],
  [17, `<path class="g" d="M-12 11C-14-4-3-13 13-13 13 3 4 13-12 11Z"/><path d="M-12 11 6-7M-5 4V-4M-5 4H4M1-2V-8M1-2H8"/>`],
  [15, `<ellipse class="g" cy="2" rx="9.500" ry="6.500"/><path class="a" d="M-3-4V8M2.500-4.300V8.300"/><path d="M-1-5C-6-9-8-13-4-14S1-9-1-5ZM1-5C3-10 7-13 9-11S5-6 1-5Z"/>`],
];
const shapes: Doodle[] = [
  [16, `<circle class="g" r="12"/>`], [15, `<circle r="10"/><circle class="d" r="2.500"/>`], [17, `<path class="g" d="M0-12 12 9H-12Z"/>`], [15, `<rect class="g" x="-10" y="-10" width="20" height="20" rx="5"/>`],
  [16, `<path class="g" d="M-13 6A13 13 0 0 1 13 6Z"/>`], [18, `<path d="M-14 7A14 14 0 0 1 14 7M-9 7A9 9 0 0 1 9 7"/><path class="a" d="M-4 7A4 4 0 0 1 4 7"/>`], [19, `<path class="a" d="M-16 4-8-4 0 4 8-4 16 4"/>`],
  [18, `<rect x="-15" y="-6" width="30" height="12" rx="6"/>`], [14, `<path d="M-9 0H9M0-9V9"/>`], [15, [-8, 0, 8].flatMap((x) => [-8, 0, 8].map((y) => `<circle class="f" cx="${x}" cy="${y}" r="1.500"/>`)).join("")], [14, `<path d="M0-11 10 0 0 11-10 0Z"/>`],
];

/** Узор режется на ряды: каждый рисунок целиком лежит в своём ряду, поэтому ряды могут появляться каскадом */
const ROW = 82, EDGE = 32, ROWS = 28;
const random = (seed: number) => () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };

/** Ряды на всю высоту окна из повторяющейся плитки */
function tiled(id: string, rows: string[], size = ROW * 10, count = ROWS): string {
  const high = ROW + EDGE * 2;
  return `<svg width="0" height="0"><defs>${rows.map((r, i) => `<pattern id="${id}${i}" width="${size}" height="${high}" patternUnits="userSpaceOnUse">${r}</pattern>`).join("")}</defs></svg>`
    + Array.from({ length: count }, (_, i) => `<svg class="row-of" style="--n:${i};top:${i * ROW - EDGE}px;height:${high}px"><rect width="100%" height="100%" fill="url(#${id}${i % rows.length})"/></svg>`).join("");
}

/** Рисунки разбросаны, а края плитки сходятся */
function doodleRows(id = "doodles", set: Doodle[] = doodles.slice(0, -4), times = 7, small = 130, count = ROWS): string {
  const size = ROW * 10, rnd = random(20);
  const placed: [x: number, y: number, r: number][] = [], far = (a: number, b: number) => { const d = Math.abs(a - b); return Math.min(d, size - d); };
  const rows: string[] = Array(size / ROW).fill("");
  const put = ([r, body]: Doodle, tries: number, gap: number) => {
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
  const big = [...set].sort((a, b) => b[0] - a[0]);
  for (let k = 0; k < times; k++) for (const d of big) put(d, 300, 9);
  for (let k = 0; k < small; k++) put(specks[k % 4], 12, 10);
  return tiled(id, rows, size, count);
}

/** Линии воды: соседние почти повторяют друг друга, поэтому видно течение */
function waveLine(y: number, size: number, step = 8) {
  const a = y / size * Math.PI * 2, at = (x: number) => { const t = x / size * Math.PI * 2; return y % ROW + EDGE + Math.sin(t * 2 + a * 2) * 13 + Math.sin(t * 3 - a * 3) * 8 + Math.sin(t * 5 + a) * 3; };
  return Array.from({ length: size / step + 3 }, (_, i) => `${i ? "L" : "M"}${(i - 1) * step} ${at((i - 1) * step).toFixed(1)}`).join("");
}
function waveRows() {
  const size = ROW * 10, gap = ROW / 4;
  return tiled("waves", Array.from({ length: 10 }, (_, r) => [0, 1, 2, 3].map((k) => `<path ${(r * 4 + k) % 7 === 3 ? 'class="a"' : ""} d="${waveLine(r * ROW + k * gap, size, 10)}"/>`).join("")));
}

/** Хребты от дальнего к ближнему: дальние острые, ближние пологие */
const ridges = [[205, 120, 9, 4], [255, 80, 7, 9], [305, 55, 5, 15], [350, 34, 4, 23]].map(([base, high, peaks, seed], n) => {
  const rnd = random(seed * 977), W = 1600, step = W / peaks / 2, sharp = n < 2;
  const top = Array.from({ length: peaks * 2 + 3 }, (_, i) => [(i - 1) * step + (rnd() - .5) * step * .7, base - (i % 2 ? high * (.55 + rnd() * .55) : rnd() * high * .25)]);
  let d = `M${top[0].map((v) => v.toFixed()).join(" ")}`;
  for (let i = 1; i < top.length; i++) {
    const [x, y] = top[i], [px, py] = top[i - 1], mx = (x + px) / 2;
    if (sharp) {
      // Склон ломаный: с уступами, иначе гора похожа на треугольник
      for (const k of [.2, .38, .55, .8]) d += `L${(px + (x - px) * (k + (rnd() - .5) * .1)).toFixed()} ${(py + (y - py) * (k + (rnd() - .5) * .22)).toFixed()}`;
      d += `L${x.toFixed()} ${y.toFixed()}`;
    } else d += `C${mx.toFixed()} ${py.toFixed()} ${mx.toFixed()} ${y.toFixed()} ${x.toFixed()} ${y.toFixed()}`;
  }
  return { line: d, shape: `${d}V420H${top[0][0].toFixed()}Z` };
});
const pines = () => { const rnd = random(77); return Array.from({ length: 44 }, () => { const x = rnd() * 1600, h = 24 + rnd() * 26, y = 366 + rnd() * 30; return `<path class="pine" d="M${x.toFixed()} ${(y - h).toFixed()}l${(h * .3).toFixed(1)} ${h.toFixed(1)}h-${(h * .6).toFixed(1)}Z"/>`; }).join(""); };
const sky = `<circle class="g" r="26"/><circle class="a" r="34" stroke-dasharray="2 9"/><circle class="f" cx="-8" cy="-6" r="4"/><circle class="f" cx="9" cy="7" r="6"/><circle class="f" cx="7" cy="-12" r="2.500"/>`;
function peakRows() {
  return doodleRows("sky", some(11), 9, 110, 6)
    + `<svg class="row-of art" style="--n:1;left:auto;right:12%;top:11%;width:110px;height:110px" viewBox="-40 -40 80 80">${sky}</svg>`
    + ridges.map((r, i) => `<svg class="row-of art scene" style="--n:${4 + i * 2};--far:${i}" viewBox="0 0 1600 400" preserveAspectRatio="xMidYMax slice"><path class="ridge" d="${r.shape}"/><path d="${r.line}"/>${i === 3 ? pines() : ""}</svg>`).join("");
}

const walls: [id: string, name: string, draw: () => string, sample: () => string][] = [
  ["doodles", "Дудлы", doodleRows, () => sample(some(5, 9, 3, 7, 10, 1, 17, 0))],
  ["cats", "Котики", () => doodleRows("cats", cats, 12, 120), () => sample([cats[3], cats[0], cats[6], cats[5], cats[7], cats[4], cats[1], cats[8]])],
  ["space", "Космос", () => doodleRows("space", space, 9, 210), () => sample([space[4], space[0], space[7], space[5], space[1], space[6], space[2], space[9]])],
  ["garden", "Сад", () => doodleRows("garden", garden, 11, 120), () => sample([garden[5], garden[0], garden[3], garden[4], garden[1], garden[6], garden[9], garden[7]])],
  ["waves", "Волны", waveRows, () => `<g transform="translate(0 -26)">${[0, 1, 2, 3, 4, 5].map((k) => `<path ${k === 3 ? 'class="a"' : ""} transform="translate(0 ${k * 16 - (k * 20 % ROW)})" d="${waveLine(k * 20, 820, 10)}"/>`).join("")}</g>`],
  ["peaks", "Горы", peakRows, () => `<g transform="translate(150 20) scale(.42)">${sky}</g><g transform="translate(-20 -37) scale(.3)">${ridges.map((r, i) => `<g style="--far:${i}"><path class="ridge" d="${r.shape}"/><path d="${r.line}" stroke-width="4"/></g>`).join("")}</g>`],
  ["shapes", "Фигуры", () => doodleRows("shapes", shapes, 11, 120), () => sample([shapes[0], shapes[6], shapes[2], shapes[5], shapes[3], shapes[8], shapes[4], shapes[9]])],
  ["glow", "Только цвет", () => "", () => ""],
  ["none", "Без обоев", () => "", () => ""],
];
/** Образец для карточки: те же рисунки, что и на окне */
const sample = (list: Doodle[]) => list.map(([, body], i) => `<g transform="translate(${[22, 66, 110, 154, 44, 88, 132, 174][i]} ${i < 4 ? 20 : 54}) rotate(${i % 2 ? 12 : -10}) scale(.82)">${body}</g>`).join("");

/** Карточки обоев в настройках и в знакомстве */
function wallPicks(then: (on: boolean) => void, list = walls) {
  const grid = el("div", "themes walls");
  for (const [id, name, , draw] of list) {
    const b = el("button", "theme"), mini = el("div", `mini wide${id === "none" ? "" : " glow"}`);
    b.dataset.wall = id;
    mini.innerHTML = `<svg class="art" viewBox="0 0 184 72" preserveAspectRatio="xMidYMid slice">${draw()}</svg>`;
    b.append(mini, el("span", "", name));
    b.onclick = () => { setHere("wallpaper", id); then(id !== "none" && id !== "glow"); };
    grid.append(b);
  }
  return grid;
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
const sheets = new WeakMap<Element, number>();

/** Обои появляются каскадом сверху вниз и так же уходят снизу вверх; движение описано в shell.css */
function hangWall(s: Settings) {
  const wall = $("wall"), kind = s.wallpaper;
  wall.style.opacity = String(s.wall / 100);
  if (wall.dataset.kind === kind) return;
  wall.dataset.kind = kind;
  wall.style.setProperty("--rows", String(Math.ceil(innerHeight / ROW)));
  clearTimeout(wallGone);
  if (kind === "none") {
    wall.classList.add("off");
    wallGone = window.setTimeout(() => wall.replaceChildren(), moving() ? 900 : 0);
    return;
  }
  const first = !wall.childElementCount, hidden = wall.classList.contains("off");
  if (first) { wall.innerHTML = "<i></i><i></i><i></i><i></i>"; turnWall(0); }
  let sheet: HTMLElement | null = null, others = false;
  for (const old of wall.querySelectorAll<HTMLElement>(":scope > div")) {
    if (old.dataset.kind === kind) { sheet = old; clearTimeout(sheets.get(old)); continue; }
    if (hidden || !moving()) { old.remove(); continue; }
    others = true;
    if (old.classList.contains("off")) continue;
    old.classList.add("off");
    sheets.set(old, window.setTimeout(() => old.remove(), 700));
  }
  if (!sheet) {
    sheet = el("div", others ? "off" : "");
    sheet.dataset.kind = kind;
    sheet.innerHTML = walls.find((w) => w[0] === kind)?.[2]() ?? "";
    wall.append(sheet);
    // Начальное положение должно попасть в стили, иначе двигаться будет не от чего
    if (pageKey) for (const e of wall.querySelectorAll("i, .row-of")) getComputedStyle(e).opacity;
  }
  // Новый рисунок выходит, когда прежний уже почти ушёл
  if (others) { const next = sheet; setTimeout(() => { if (wall.dataset.kind === kind) next.classList.remove("off"); else next.remove(); }, 300); }
  else sheet.classList.remove("off");
  wall.classList.remove("off");
}

// ---- фон под музыку

// Каждое пятно слушает свою часть звука: от низких к высоким
const beatParts = [[0, 3], [3, 6], [6, 9], [0, 12]], beats = [0, 0, 0, 0];
let beatOn = false, beatLast = 0;

/** Звук есть, и фон на виду: пятна начинают мягко дышать */
function wallHears() {
  if (beatOn || !shared?.settings.beat || !moving() || (pageKey === "site" && deskIs !== "on") || $("wall").childElementCount < 4 || shared.settings.wallpaper === "none") return;
  beatOn = true;
  beatLast = 0;
  requestAnimationFrame(beatWall);
}

/** Размер пятна идёт за звуком медленно, без толчков; когда звук стих, всё само возвращается на место */
function beatWall(now: number) {
  const dt = Math.min(.05, beatLast ? (now - beatLast) / 1000 : .016), spotsNow = document.querySelectorAll<HTMLElement>("#wall > i");
  beatLast = now;
  const live = shared!.settings.beat && moving() && (pageKey !== "site" || deskIs === "on") && now - heardAt < 250;
  let most = 0;
  beats.forEach((was, i) => {
    const [a, b] = beatParts[i], want = live ? heard.slice(a, b).reduce((s, v) => s + v, 0) / (b - a) : 0;
    beats[i] = was + (want - was) * (1 - Math.exp(-dt * (want > was ? 4.5 : 1.8)));
    most = Math.max(most, beats[i]);
    if (spotsNow[i]) spotsNow[i].style.transform = `scale(${(1 + beats[i] * .2).toFixed(4)})`;
  });
  if (live || most > .004) { requestAnimationFrame(beatWall); return; }
  beats.fill(0);
  for (const e of spotsNow) e.style.transform = "";
  beatOn = false;
}
