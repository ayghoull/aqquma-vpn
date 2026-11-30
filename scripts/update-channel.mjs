import fs from "node:fs";
const repository = process.argv[2] || process.env.GITHUB_REPOSITORY;
if (
  !repository ||
  !/^[A-Za-z0-9_-]+\/[A-Za-z0-9_.-]+$/.test(repository) ||
  repository.includes("..")
)
  throw Error("Expected GitHub owner/repository");
fs.writeFileSync(
  "docs/update-channel.json",
  JSON.stringify({ repository }) + "\n",
);
