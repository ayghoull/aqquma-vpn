export function correlatedTunRelay(clientLogs, relayLogs) {
  const incoming = clientLogs.match(
    /\[(\d+)\s[^\]]+\]\s+inbound\/tun\[tun-in\]: inbound connection to 198\.51\.100\.42:443/,
  );
  return (
    !!incoming &&
    clientLogs
      .split("\n")
      .some(
        (line) =>
          line.includes("[" + incoming[1] + " ") &&
          line.includes("outbound/trojan[") &&
          line.includes("198.51.100.42:443"),
      ) &&
    /inbound\/trojan\[ci-relay\]: (?:\[\d+\] )?inbound connection to 198\.51\.100\.42:443/.test(
      relayLogs,
    )
  );
}
