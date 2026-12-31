// Один раз создаёт ключ, которым подписываются обновления. Закрытая половина лежит вне проекта: ~/.lumi/update.pem.
// Потерять её — значит больше не суметь обновить уже установленные Lumi. Показывать её нельзя никому.
import { createPrivateKey, createPublicKey, generateKeyPairSync } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

export const file = join(homedir(), ".lumi", "update.pem");
export const open = (pem) => { const j = createPublicKey(createPrivateKey(pem)).export({ format: "jwk" }); return Buffer.concat([j.x, j.y].map((s) => Buffer.from(s, "base64url"))).toString("hex"); };

if (process.argv[1] === import.meta.filename) {
  if (!existsSync(file)) {
    mkdirSync(join(homedir(), ".lumi"), { recursive: true });
    writeFileSync(file, generateKeyPairSync("ec", { namedCurve: "P-256" }).privateKey.export({ type: "pkcs8", format: "pem" }), { mode: 0o600, flag: "wx" });
  }
  writeFileSync(join(import.meta.dirname, "../src/update.pub"), open(readFileSync(file, "utf8")) + "\n");
  console.log("ключ на месте, открытая половина записана в src/update.pub");
}
