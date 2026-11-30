import fs from "node:fs";
import { execFileSync } from "node:child_process";
const version = JSON.parse(fs.readFileSync("package.json", "utf8")).version;
const tag = `v${version}`,
  repo = process.env.GITHUB_REPOSITORY;
if (!repo) throw Error("GITHUB_REPOSITORY is required");
let existing;
try {
  existing = JSON.parse(
    execFileSync(
      "gh",
      ["release", "view", tag, "--repo", repo, "--json", "isDraft"],
      { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] },
    ),
  );
} catch {}
if (existing && !existing.isDraft) {
  console.log(
    `Release ${tag} is already published; keeping its tested artifacts.`,
  );
  process.exit(0);
}
const files = fs
  .readdirSync("release")
  .filter((name) => fs.statSync(`release/${name}`).isFile())
  .map((name) => `release/${name}`);
if (existing) {
  execFileSync(
    "gh",
    ["release", "upload", tag, ...files, "--repo", repo, "--clobber"],
    { stdio: "inherit" },
  );
  execFileSync(
    "gh",
    [
      "release",
      "edit",
      tag,
      "--repo",
      repo,
      "--draft=false",
      "--latest",
      "--title",
      `AQQUMA VPN ${version}`,
      "--notes-file",
      "docs/RELEASE-NOTES.md",
    ],
    { stdio: "inherit" },
  );
} else {
  execFileSync(
    "gh",
    [
      "release",
      "create",
      tag,
      ...files,
      "--repo",
      repo,
      "--target",
      process.env.GITHUB_SHA || "main",
      "--title",
      `AQQUMA VPN ${version}`,
      "--notes-file",
      "docs/RELEASE-NOTES.md",
    ],
    { stdio: "inherit" },
  );
}
