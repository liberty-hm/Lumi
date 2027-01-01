interface Tab { id: number; url: string; title: string; icon: string; loading: boolean; waiting: boolean; blank: boolean; inner: boolean; asleep: boolean; closing: boolean; pinned: boolean; muted: boolean; sound: boolean; played: boolean; loud: number; private: boolean; asks: boolean; spot: [number, number] | null }
interface Site { url: string; title: string }

const host = (window as any).chrome.webview;
const send = (t: string, data: object = {}) => host.postMessage(JSON.stringify({ t, ...data }));
/** Это отдельное окно диспетчера задач, а не сам браузер */
const solo = document.documentElement.classList.contains("solo");
if (solo) document.title = "Lumi tasks";
const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

function el(tag: string, cls = "", text = ""): HTMLElement {
  const e = document.createElement(tag);
  e.className = cls;
  e.textContent = text;
  return e;
}

/** Адрес без протокола и www — так его читает человек */
function pretty(url: string): string {
  return url.replace(/^https?:\/\/(www\.)?/, "").replace(/\/$/, "");
}
const site = (url: string) => pretty(url).split(/[/?#]/)[0];

function siteIcon(url: string, icon = ""): HTMLElement {
  const box = el("span", "icon");
  if (icon) {
    const img = document.createElement("img");
    img.src = icon;
    img.alt = "";
    box.style.background = "none";
    box.append(img);
  } else if (!url || url.startsWith("violet:")) {
    box.style.background = "none";
    box.append(svg(({ "violet:settings": "gear", "violet:bookmarks": "star", "violet:hello": "info", "": "search" } as Record<string, string>)[url] ?? "clock"));
  } else {
    box.textContent = site(url)[0] ?? "•";
  }
  return box;
}

const paths: Record<string, string> = {
  search: "M7 12A5 5 0 1 0 7 2a5 5 0 0 0 0 10ZM10.7 10.7 14 14",
  globe: "M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12ZM2 8h12M8 2c2 2 2.5 4 2.5 6S10 12 8 14M8 2C6 4 5.500 6 5.500 8S6 12 8 14",
  check: "m3 8.500 3.500 3.500L13 4.500",
  back: "M10 3 5 8l5 5",
  up: "m3.500 10 4.500-4.500 4.500 4.500",
  low: "m3.500 6 4.500 4.500 4.500-4.500",
  swap: "M3.500 5h9M10 2.500 12.500 5 10 7.500M12.500 11h-9M6 8.500 3.500 11 6 13.500",
  split: "M2 3h12v10H2zM8 3v10",
  desk: "M2 3.500h6v4.500H2zM10 3h4v3.500h-4zM2.500 10h4v3h-4zM8.500 8.500H14V13H8.500z",
  float: "M2 3h12v10H2zM8.500 8h4v3.500h-4z",
  forward: "m6 3 5 5-5 5",
  reload: "M13 8a5 5 0 1 1-1.500-3.600M13 2v3h-3",
  stop: "m4 4 8 8M12 4l-8 8",
  plus: "M8 3v10M3 8h10",
  down: "M8 2v8M4.500 7 8 10.500 11.500 7M3 14h10",
  file: "M4 2h5l3 3v9H4zM9 2v3h3",
  text: "M4 2h5l3 3v9H4zM9 2v3h3M6 8.500h4M6 11h4",
  image: "M2.500 3h11v10h-11zM2.500 11l3.500-3.500 3 3 2-2 2.500 2.500M10.500 5.800h.01",
  film: "M2.500 3.500h11v9h-11zM6.800 6v4l3.200-2z",
  zip: "M3 2.500h10v11H3zM8 2.500V4M8 5.500V7M7 9h2v2H7z",
  app: "M2.500 3h11v10h-11zM2.500 6h11M4.500 4.500h.01",
  pause: "M6 4v8M10 4v8",
  pulse: "M1.500 8.500h3L6.500 3l3 10 2-4.500h3",
  prev: "M12 3.500v9L5.500 8zM3.500 3.500v9",
  next: "M4 3.500v9L10.500 8zM12.500 3.500v9",
  play: "M5.500 3.500v9l7-4.500z",
  lock: "M4 7.500h8v6H4zM5.500 7.500V5.200a2.500 2.500 0 0 1 5 0v2.300",
  user: "M8 8a2.700 2.700 0 1 0 0-5.400A2.700 2.700 0 0 0 8 8ZM3 13.500c.4-2.700 2.300-4 5-4s4.600 1.300 5 4",
  grab: "M2.500 5V2.500H5M11 2.500h2.500V5M13.500 11v2.500H11M5 13.500H2.500V11M5.500 5.500h5M8 5.500v5",
  eye: "M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8M8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4",
  code: "M5.5 4 1.5 8l4 4M10.5 4l4 4-4 4M9 2.5l-2 11",
  full: "M2 6V2h4M14 6V2h-4M2 10v4h4M14 10v4h-4",
  undo: "M5 3 2 6l3 3M2 6h7a4 4 0 0 1 0 8H6",
  min: "M3 8h10",
  max: "M3.500 3.500h9v9h-9z",
  dots: "M3.500 8h.01M8 8h.01M12.500 8h.01",
  star: "m8 2 1.800 3.800 4.200.5-3.100 2.900.8 4.100L8 11.300l-3.700 2 .8-4.100L2 6.300l4.200-.5Z",
  mask: "M2 8.500h12M4.200 8.500l1.100-5h5.400l1.100 5M3 11.900a1.900 1.900 0 1 0 3.800 0a1.900 1.900 0 1 0-3.800 0M9.200 11.900a1.900 1.900 0 1 0 3.800 0a1.900 1.900 0 1 0-3.800 0M6.800 11.600q1.200-.7 2.400 0",
  pin: "M6 2h4l-.5 4.500L12 9H4l2.500-2.500ZM8 9v5",
  copy: "M6 6h7.500v7.500H6zM10 6V2.500H2.500V10H6",
  sound: "M2.500 6v4H5l3.500 3V3L5 6ZM11 6c1 1.200 1 2.800 0 4M13 4.200c2 2.300 2 5.300 0 7.600",
  mute: "M2.500 6v4H5l3.500 3V3L5 6ZM11 6.300l3 3.400M14 6.300l-3 3.400",
  folder: "M2 12.500V4.500A1.500 1.500 0 0 1 3.500 3H6l1.500 2h5A1.500 1.500 0 0 1 14 6.500v6A1.500 1.500 0 0 1 12.500 14h-9A1.500 1.500 0 0 1 2 12.500Z",
  picture: "M2.500 3.500h11v9h-11zM2.500 11l3-3 2.500 2.500L10 8.500l3.500 3M10.500 6h.01",
  save: "M8 2.500v7M5 7l3 3 3-3M3 13h10",
  pen: "M3 13l.8-3L10.500 3.300l2.200 2.200L6 12.200Z",
  list: "M6 4h8M6 8h8M6 12h8M2.500 4h.01M2.500 8h.01M2.500 12h.01",
  clock: "M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12ZM8 5v3.200l2 1.300",
  gear: "M2 5h7M13 5h1M2 11h1M7 11h7M11 7a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM5 13a2 2 0 1 0 0-4 2 2 0 0 0 0 4Z",
  puzzle: "M6 4a1.500 1.500 0 0 1 3 0h3v3a1.500 1.500 0 0 1 0 3v3H3v-3a1.500 1.500 0 0 0 0-3V4Z",
  palette: "M8 14A6 6 0 1 1 14 8c0 2-1.500 2.500-3 2.300-1.500-.2-2 .7-1.500 1.700.4 1-.3 2-1.500 2ZM5 8h.01M6.500 5h.01M10 5h.01",
  noads: "M8 2a6 6 0 1 0 0 12A6 6 0 0 0 8 2M3.800 3.800l8.400 8.400",
  shield: "M8 2 3 4v4c0 3 2 5 5 6 3-1 5-3 5-6V4Z",
  keys: "M2 4.500h12v7H2zM5 7h.01M8 7h.01M11 7h.01M5.500 9.500h5",
  key: "M10.500 9.500a3.500 3.500 0 1 0-3.300-2.300L2 12.400V14h2.500v-1.500H6V11l1.700-1.700a3.500 3.500 0 0 0 2.800.2ZM11 5.500h.01",
  scan: "M2 5V3.500A1.500 1.500 0 0 1 3.500 2H5M11 2h1.500A1.500 1.500 0 0 1 14 3.500V5M14 11v1.500a1.500 1.500 0 0 1-1.500 1.500H11M5 14H3.500A1.500 1.500 0 0 1 2 12.500V11M5.500 5.500h1.500v1.500H5.500zM9.500 9.500h1v1h-1zM9.500 6h1M6 10h.500",
  moon: "M13.500 9.700A5.900 5.900 0 0 1 6.300 2.500a5.900 5.900 0 1 0 7.200 7.200Z",
  info: "M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12ZM8 7.500V11M8 5h.01",
  restore: "M3 5.500h7.500V13H3zM5.500 5.500V3H13v7.500h-2.500",
};
function svg(name: string): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const s = document.createElementNS(ns, "svg") as SVGSVGElement;
  s.setAttribute("viewBox", "0 0 16 16");
  s.setAttribute("aria-hidden", "true");
  const p = document.createElementNS(ns, "path");
  p.setAttribute("d", paths[name]);
  s.append(p);
  return s;
}
for (const e of document.querySelectorAll<HTMLElement>("[data-svg]")) e.prepend(svg(e.dataset.svg!));
document.addEventListener("dragover", (e) => e.preventDefault());
document.addEventListener("drop", (e) => e.preventDefault());
