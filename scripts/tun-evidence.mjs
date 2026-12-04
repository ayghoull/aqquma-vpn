export function correlatedTunRelay(clientLogs, relayLogs, protocol = "trojan") {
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
          line.includes(`outbound/${protocol}[`) &&
          line.includes("198.51.100.42:443"),
      ) &&
    relayLogs
      .split("\n")
      .some(
        (line) =>
          line.includes(`inbound/${protocol}[ci-relay]:`) &&
          line.includes("inbound connection to 198.51.100.42:443"),
      )
  );
}
