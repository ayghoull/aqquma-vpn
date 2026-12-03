import fs from "node:fs/promises";
import path from "node:path";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
const repository = process.env.GITHUB_REPOSITORY || process.argv[2];
if (
  !repository ||
  !/^[A-Za-z0-9_-]+\/[A-Za-z0-9_.-]+$/.test(repository) ||
  repository.includes("..")
)
  throw Error("Expected GitHub owner/repository");
const version = JSON.parse(await fs.readFile("package.json", "utf8")).version;
if (
  process.env.GITHUB_REF_TYPE === "tag" &&
  process.env.GITHUB_REF_NAME !== `v${version}`
)
  throw Error("Tag and application version differ");
const nsis = path.join(
  process.env.CARGO_TARGET_DIR || "src-tauri/target",
  "release/bundle/nsis",
);
const installer = (await fs.readdir(nsis)).find(
  (n) => n.endsWith("-setup.exe") && n.includes(`_${version}_`),
);
if (!installer) throw Error("Missing installer");
const signature = (
  await fs.readFile(path.join(nsis, `${installer}.sig`), "utf8")
).trim();
const bytes = await fs.readFile(path.join(nsis, installer));
const out = "release";
await fs.mkdir(out, { recursive: true });
const name = `AQQUMA-VPN-${version}-Setup.exe`;
await fs.writeFile(path.join(out, name), bytes);
await fs.writeFile(path.join(out, `${name}.sig`), signature + "\n");
await fs.writeFile(
  path.join(out, "SHA256SUMS.txt"),
  `${createHash("sha256").update(bytes).digest("hex")}  ${name}\n`,
);
const portableName = `AQQUMA-VPN-${version}-Portable.zip`;
const sourceName = `AQQUMA-VPN-${version}-Source.zip`;
execFileSync(
  "git",
  ["archive", "--format=zip", "--output", path.join(out, sourceName), "HEAD"],
  { stdio: "inherit" },
);
const source = await fs.readFile(path.join(out, sourceName));
await fs.appendFile(
  path.join(out, "SHA256SUMS.txt"),
  `${createHash("sha256").update(source).digest("hex")}  ${sourceName}\n`,
);
try {
  const portable = await fs.readFile(path.join(out, portableName));
  await fs.appendFile(
    path.join(out, "SHA256SUMS.txt"),
    `${createHash("sha256").update(portable).digest("hex")}  ${portableName}\n`,
  );
} catch (error) {
  if (error.code !== "ENOENT") throw error;
}
await fs.writeFile(
  path.join(out, "latest.json"),
  JSON.stringify(
    {
      version,
      notes: await fs.readFile("docs/RELEASE-NOTES.md", "utf8"),
      pub_date: new Date().toISOString(),
      platforms: {
        "windows-x86_64": {
          signature,
          url: `https://github.com/${repository}/releases/download/v${version}/${name}`,
        },
      },
    },
    null,
    2,
  ) + "\n",
);
console.log(`Prepared signed Windows release ${version}`);
