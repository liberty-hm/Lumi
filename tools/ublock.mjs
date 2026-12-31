// Собирает vendor/ublock.json — заглушки и скрипты uBlock Origin для блокировщика рекламы (src/ads.rs).
// node tools/ublock.mjs <папка с исходниками uBlock Origin>: нужны src/js/resources, src/js/redirect-resources.js и src/web_accessible_resources
import { mkdtempSync, cpSync, readFileSync, writeFileSync, existsSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, extname, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const from = resolve(process.argv[2]), work = mkdtempSync(join(tmpdir(), "ublock-"));
cpSync(join(from, "src/js"), join(work, "js"), { recursive: true });
writeFileSync(join(work, "package.json"), '{"type":"module"}');
// href-sanitizer тянет за собой ещё один файл и нам не нужен
const all = join(work, "js/resources/scriptlets.js");
writeFileSync(all, readFileSync(all, "utf8").replace("import './href-sanitizer.js';", ""));

const { builtinScriptlets } = await import(pathToFileURL(all));
const { default: redirects } = await import(pathToFileURL(join(work, "js/redirect-resources.js")));
const b64 = (s) => Buffer.from(s).toString("base64"), list = (v) => (Array.isArray(v) ? v : v ? [v] : []);
const out = [], seen = new Set();
const put = (r) => {
  if (seen.has(r.name)) return;
  seen.add(r.name);
  r.aliases = r.aliases.filter((a) => !seen.has(a) && seen.add(a));
  out.push(r);
};
for (const s of builtinScriptlets) {
  put({
    name: s.name, aliases: list(s.aliases), kind: { mime: s.name.endsWith(".fn") ? "fn/javascript" : "application/javascript" },
    content: b64(s.fn.toString()), dependencies: list(s.dependencies), ...(s.requiresTrust ? { permission: 1 } : {}),
  });
}
const mimes = { ".js": "application/javascript", ".gif": "image/gif", ".png": "image/png", ".html": "text/html", ".css": "text/css", ".json": "application/json", ".txt": "text/plain", ".xml": "text/xml", ".mp3": "audio/mp3", ".mp4": "video/mp4", "": "text/plain" };
for (const [name, r] of redirects) {
  const file = join(from, "src/web_accessible_resources", name);
  if (r.params || !existsSync(file)) continue;
  put({ name, aliases: list(r.alias), kind: { mime: mimes[extname(name)] }, content: readFileSync(file).toString("base64") });
}
rmSync(work, { recursive: true });
writeFileSync(join(import.meta.dirname, "../vendor/ublock.json"), JSON.stringify(out));
const known = new Set(out.map((r) => r.name)), lost = out.flatMap((r) => (r.dependencies ?? []).filter((d) => !known.has(d)));
console.log(`${out.length} записей; без зависимостей: ${lost.join(" ") || "нет"}; не функции: ${builtinScriptlets.filter((s) => !/^(async )?function |^class /.test(s.fn.toString())).map((s) => s.name).join(" ") || "нет"}`);
