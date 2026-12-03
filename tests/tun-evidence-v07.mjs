import assert from "node:assert/strict";
import { correlatedTunRelay } from "../scripts/tun-evidence.mjs";
const inbound =
  "INFO[0001] [2964797000 0ms] inbound/tun[tun-in]: inbound connection to 198.51.100.42:443\n";
const outbound =
  "INFO[0001] [2964797000 2ms] outbound/trojan[s-fixture]: outbound connection to 198.51.100.42:443\n";
const relay =
  "INFO[0001] [1633885454 1ms] inbound/trojan[ci-relay]: [0] inbound connection to 198.51.100.42:443\n";
assert.ok(correlatedTunRelay(inbound + outbound, relay));
assert.ok(correlatedTunRelay(inbound + outbound, relay.replace("[0] ", "")));
assert.equal(
  correlatedTunRelay(
    "INFO[0000] inbound/tun[tun-in]: started at AQQUMA-CI",
    relay,
  ),
  false,
);
assert.equal(
  correlatedTunRelay(inbound + outbound.replace("2964797000", "0001"), relay),
  false,
);
assert.equal(correlatedTunRelay(inbound + outbound, ""), false);
console.log(
  "PASS: real sing-box log formats correlate by connection ID and reject startup-only/mismatched evidence.",
);
