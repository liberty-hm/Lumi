// Собирает интерфейс в один HTML без внешних зависимостей.
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { stripTypeScriptTypes } from "node:module";

const dir = import.meta.dirname;
const read = (f) => readFileSync(join(dir, f), "utf8");
{
  const name = "shell";
  const css = read("themes.css") + read("base.css") + read(`${name}.css`) + read("inner.css");
  const js = stripTypeScriptTypes(read("base.ts") + read("omnibox.ts") + read("inner.ts") + read("motion.ts") + read("tint.ts") + read("wallpaper.ts") + read("marks.ts") + read("tiles.ts") + read("otp.ts") + read("downs.ts") + read("tasks.ts") + read("asks.ts") + read("meet.ts") + read("tune.ts") + read("pass.ts") + read("translate.ts") + read("read.ts") + read("wave.ts") + read("player.ts") + read("pair.ts") + read("desk.ts") + read(`${name}.ts`));
  const html = `<!doctype html><html lang="ru"><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline' 'wasm-unsafe-eval'; worker-src blob:">
<title>Lumi ${name}</title><style>${css}</style>${read(`${name}.html`)}<script>${js}</script></html>`;
  writeFileSync(join(process.argv[2], `${name}.html`), html);
}
