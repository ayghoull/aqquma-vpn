import fs from "node:fs";
import path from "node:path";
import os from "node:os";
const sections = [
  "AQQUMA VPN — THIRD PARTY NOTICES\n\nOriginal logo and avatar: AQQUMA project materials. No trademark or artwork license is granted by the client MIT license.\n\nSF-Pro-Expanded-Black.ttf was supplied by the owner for this local build. It remains subject to its own font license and is not licensed under the client MIT license.\n\nThe separately distributed sing-box executable and SRS datasets use GPL-3.0; see CORE-LICENSE.txt and UPSTREAM.md.",
];
sections.push(
  "Xray-core 26.11.9 is separately distributed under Mozilla Public License 2.0. See XRAY-LICENSE.txt and the included matching source archive. The embedded notification sounds were synthesized for this project.",
);
function append(dir, title) {
  if (!fs.existsSync(dir)) return;
  const files = fs
    .readdirSync(dir)
    .filter((n) => /^(license|licence|copying|notice|ofl)(\.|-|$)/i.test(n));
  for (const name of files) {
    const p = path.join(dir, name);
    if (fs.statSync(p).isFile() && fs.statSync(p).size < 200000)
      sections.push(
        `\n${"=".repeat(72)}\n${title} / ${name}\n${"=".repeat(72)}\n${fs.readFileSync(p, "utf8")}`,
      );
  }
}
const pending = Object.keys(
    JSON.parse(fs.readFileSync("package.json", "utf8")).dependencies,
  ),
  seen = new Set();
while (pending.length) {
  const name = pending.shift();
  if (seen.has(name)) continue;
  seen.add(name);
  const dir = path.resolve("node_modules", name);
  if (!fs.existsSync(path.join(dir, "package.json"))) continue;
  const p = JSON.parse(fs.readFileSync(path.join(dir, "package.json"), "utf8"));
  append(dir, `npm ${name}@${p.version}`);
  pending.push(...Object.keys(p.dependencies || {}));
}
const lock = fs.readFileSync("src-tauri/Cargo.lock", "utf8");
const registry = path.join(os.homedir(), ".cargo", "registry", "src");
const roots = fs.readdirSync(registry).map((n) => path.join(registry, n));
for (const block of lock.split("[[package]]").slice(1)) {
  const name = block.match(/^\s*name = "([^"]+)"/m)?.[1],
    version = block.match(/^version = "([^"]+)"/m)?.[1];
  if (!name || !version || !block.includes("registry+")) continue;
  for (const root of roots) {
    const dir = path.join(root, `${name}-${version}`);
    if (fs.existsSync(dir)) {
      append(dir, `Rust ${name}@${version}`);
      break;
    }
  }
}
fs.writeFileSync("docs/THIRD-PARTY-NOTICES.txt", sections.join("\n\n"));
console.log(`Collected ${sections.length - 1} license/notice files.`);
