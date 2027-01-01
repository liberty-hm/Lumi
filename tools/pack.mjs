// Готовит то, чем можно поделиться: dist/Lumi-Setup.exe и исходники к нему.
// Сначала .\cargo.ps1 build --release, потом node tools/pack.mjs
import { createPublicKey, sign, verify } from "node:crypto";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { file as keyFile, open } from "./key.mjs";

const root = join(import.meta.dirname, ".."), from = process.argv[2] ?? "target/release", dist = join(root, process.argv[3] ?? "dist");
const read = (p) => readFileSync(join(root, p)), name = (p) => read(p).toString("utf8").replace(/\r/g, "").trim();
const licenses = [
  "Lumi распространяется по лицензии GNU GPL версии 3: в него встроены скрипты uBlock Origin с этой же лицензией.\nИсходный код лежит рядом с установщиком, в файле Lumi-source.zip: получивший Lumi имеет право и на него.",
  "Встроенные проекты:\n- uBlock Origin 1.78.2, GPL-3.0, https://github.com/gorhill/uBlock\n- adblock-rust, MPL-2.0, https://github.com/brave/adblock-rust\n- Dark Reader, MIT, https://github.com/darkreader/darkreader\n- jsQR, Apache-2.0, https://github.com/cozmo/jsQR\n- Tesseract, tesseract.js-core и tessdata_fast, Apache-2.0, https://github.com/tesseract-ocr\n- библиотеки Rust из Cargo.lock, их лицензии указаны на https://crates.io",
  `===== GNU GPL 3 =====\n\n${name("LICENSE")}`, `===== Dark Reader =====\n\n${name("vendor/darkreader-LICENSE")}`, `===== jsQR =====\n\n${name("vendor/jsqr-LICENSE")}`, `===== Tesseract =====\n\n${name("vendor/ocr/LICENSE")}`,
].join("\n\n").replace(/\n/g, "\r\n");
const files = [["lumi.exe", read(`${from}/lumi.exe`)], ["WebView2Loader.dll", read("vendor/WebView2Loader.dll")], ["Лицензии.txt", Buffer.from("\ufeff" + licenses)]];
const list = Buffer.from(files.map(([n, d]) => `${n}\t${d.length}\n`).join("")), size = Buffer.alloc(4);
size.writeUInt32LE(list.length);
const setup = Buffer.concat([read(`${from}/lumi-setup.exe`), ...files.map((f) => f[1]), list, size, Buffer.from("LUMIPACK")]);

// Имя пользователя и папки этого компьютера чужим знать незачем
const home = homedir(), user = home.split(/[\\/]/).at(-1);
const leaks = (d) => [home, home.replaceAll("\\", "/"), `Users\\${user}`, `Users/${user}`].some((s) => d.includes(s) || d.includes(Buffer.from(s, "utf16le")));
if (from.includes("release") && leaks(setup)) throw new Error("в файле остались личные пути: собери через cargo.ps1 build --release");

mkdirSync(dist, { recursive: true });
writeFileSync(join(dist, "Lumi-Setup.exe"), setup);
// Подпись, без которой установленные Lumi это обновление не примут
if (from.includes("release")) {
  const pem = existsSync(keyFile) && readFileSync(keyFile, "utf8"), version = /^version = "(.+)"/m.exec(name("Cargo.toml"))[1];
  if (!pem || open(pem) !== name("src/update.pub")) throw new Error(`ключ обновлений не тот или потерян: ${keyFile}`);
  const all = Buffer.concat([Buffer.from(`Lumi ${version}\n`), setup]), s = sign("sha256", all, { key: pem, dsaEncoding: "ieee-p1363" });
  if (!verify("sha256", all, { key: createPublicKey(pem), dsaEncoding: "ieee-p1363" }, s)) throw new Error("подпись не сошлась");
  writeFileSync(join(dist, "Lumi-Setup.exe.sig"), s);
}
const sources = execFileSync("git", ["ls-files", "-co", "--exclude-standard", "-z"], { cwd: root }).toString().split("\0").filter(Boolean);
for (const f of sources) if (leaks(read(f))) throw new Error(`личный путь в ${f}`);
rmSync(join(dist, "Lumi-source.zip"), { force: true });
execFileSync("C:\\Windows\\System32\\tar.exe", ["-a", "-cf", join(dist, "Lumi-source.zip"), ...sources], { cwd: root });
console.log(`Lumi-Setup.exe ${(setup.length / 1048576).toFixed(1)} МБ, исходников ${sources.length}`);
