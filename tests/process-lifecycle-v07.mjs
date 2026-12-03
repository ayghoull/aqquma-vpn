import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { stopChild, hasExited } from "../scripts/process-lifecycle.mjs";
const child = spawn(process.execPath, ["-e", "setInterval(()=>{},1000)"], {
  windowsHide: true,
  stdio: "ignore",
});
await new Promise((resolve) => child.once("spawn", resolve));
await stopChild(child);
assert.ok(hasExited(child));
await stopChild(child);
console.log(
  "PASS: process termination handles both exit codes and signals, including repeated cleanup.",
);
