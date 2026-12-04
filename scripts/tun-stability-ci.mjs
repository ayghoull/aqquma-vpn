// Only an explicitly enabled, disposable Windows runner may create an adapter.
if (
  process.env.GITHUB_ACTIONS !== "true" ||
  process.env.RUNNER_OS !== "Windows" ||
  process.env.AQQUMA_ALLOW_CI_TUN !== "1"
) {
  console.error(
    "Refusing real TUN test outside an explicitly enabled disposable GitHub Windows runner.",
  );
  process.exit(2);
}
const { spawn, execFileSync } = await import("node:child_process");
const { isDeepStrictEqual } = await import("node:util");
const fs = await import("node:fs/promises"),
  path = await import("node:path"),
  net = await import("node:net"),
  dgram = await import("node:dgram"),
  https = await import("node:https");
const { correlatedTunRelay } = await import("./tun-evidence.mjs");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ps = (script) =>
  execFileSync(
    "powershell.exe",
    ["-NoProfile", "-NonInteractive", "-Command", script],
    { encoding: "utf8", windowsHide: true, timeout: 15000 },
  ).trim();
if (
  ps(
    "([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)",
  ) !== "True"
)
  throw Error("CI runner is not elevated");
const dir = path.resolve(".test-data/ci-tun");
await fs.mkdir(dir, { recursive: true });
const bin = path.resolve(
  "src-tauri/binaries/sing-box-x86_64-pc-windows-msvc.exe",
);
const cert = path.resolve("tests/fixtures/localhost-cert.pem");
const port = () =>
  new Promise((resolve, reject) => {
    const s = net.createServer();
    s.on("error", reject);
    s.listen(0, "127.0.0.1", () => {
      const p = s.address().port;
      s.close(() => resolve(p));
    });
  });
const [peer, mixed, api] = await Promise.all([port(), port(), port()]);
const received = new Set();
const target = https.createServer(
  {
    cert: await fs.readFile(cert),
    key: await fs.readFile("tests/fixtures/localhost-key.pem"),
  },
  (req, res) => {
    received.add(req.url);
    res.writeHead(204);
    res.end();
  },
);
await new Promise((r) => target.listen(0, "127.0.0.1", r));
const snapshot = () =>
  JSON.parse(
    ps(
      `$r=@(Get-NetRoute -ErrorAction SilentlyContinue|Sort-Object InterfaceIndex,DestinationPrefix,NextHop,RouteMetric|Select-Object InterfaceIndex,DestinationPrefix,NextHop,RouteMetric);$d=@(Get-DnsClientServerAddress|Where-Object {$_.ServerAddresses.Count -gt 0}|Sort-Object InterfaceIndex,AddressFamily|Select-Object InterfaceIndex,AddressFamily,ServerAddresses);$a=@(Get-NetAdapter -IncludeHidden -Name 'AQQUMA-CI' -ErrorAction SilentlyContinue|Select-Object ifIndex,Name);@{routes=$r;dns=$d;testAdapters=$a}|ConvertTo-Json -Depth 6 -Compress`,
    ),
  );
const before = snapshot();
if (before.testAdapters.length)
  throw Error("Unexpected pre-existing test adapter");
const report = {
  passed: false,
  fixture: "synthetic Trojan TLS relay + request-token HTTPS target",
  scope:
    "raw production TUN configuration cycles; app cancel/recovery covered separately",
  cycles: [],
  crashes: 0,
  tunInboundObserved: false,
  baselineRestored: false,
  tunLaunched: true,
  userMachine: false,
};
let server,
  client,
  clientLogs = "",
  relayLogs = "",
  allLogs = "";
const start = (name, suffix = "") => {
  const c = spawn(bin, ["run", "-c", path.join(dir, `${name}${suffix}.json`)], {
    windowsHide: true,
    stdio: ["ignore", "ignore", "pipe"],
  });
  c.stderr.on("data", (b) => {
    const t = b.toString().replace(/\x1b\[[0-9;]*m/g, "");
    if (name === "client") {
      clientLogs += t;
      allLogs += t;
    } else relayLogs += t;
  });
  return c;
};
const { stopChild: stop, hasExited } = await import("./process-lifecycle.mjs");
const networkCheckUrl = "https://1.1.1.1/cdn-cgi/trace";
function directHttpsStatus() {
  try {
    return execFileSync(
      "curl.exe",
      [
        "--noproxy",
        "*",
        "--connect-timeout",
        "4",
        "--max-time",
        "8",
        "--silent",
        "--output",
        "NUL",
        "--write-out",
        "%{http_code}",
        networkCheckUrl,
      ],
      { encoding: "utf8", windowsHide: true, timeout: 9000 },
    ).trim();
  } catch {
    return null;
  }
}

async function checkDirectTun() {
  const logStart = clientLogs.length;
  const status = directHttpsStatus();
  await sleep(100);
  const logs = clientLogs.slice(logStart);
  const incoming = logs.match(
    /\[(\d+)\s[^\]]+\]\s+inbound\/tun\[tun-in\]: inbound connection to 1\.1\.1\.1:443/,
  );
  const routed =
    incoming &&
    logs
      .split("\n")
      .some(
        (line) =>
          line.includes("[" + incoming[1] + " ") &&
          line.includes(
            "outbound/direct[direct]: outbound connection to 1.1.1.1:443",
          ),
      );
  if (status !== "200" || !routed)
    throw Error("Direct TUN HTTPS failed: " + logs);

  const apiUrl = new URL(`http://127.0.0.1:${api}/proxies/direct/delay`);
  apiUrl.search = new URLSearchParams({
    url: networkCheckUrl,
    timeout: "4000",
  });
  const response = await fetch(apiUrl, {
    headers: { Authorization: "Bearer ci-local-api" },
    signal: AbortSignal.timeout(4800),
  });
  if (!response.ok || !(await response.json()).delay) {
    throw Error("Core direct recovery check failed");
  }
}

function queryTunAddress(domain, type = 1, expectAnswers = true) {
  const socket = dgram.createSocket("udp4");
  const query = Buffer.from([
    0x4a,
    0x19,
    1,
    0,
    0,
    1,
    0,
    0,
    0,
    0,
    0,
    0,
    ...domain
      .split(".")
      .flatMap((label) => [label.length, ...Buffer.from(label)]),
    0,
    0,
    type,
    0,
    1,
  ]);
  return new Promise((resolve, reject) => {
    const timer = setTimeout(
      () => reject(Error(`No TUN DNS reply for ${domain}`)),
      6500,
    );
    socket.once("error", reject);
    socket.on("message", (reply) => {
      if (
        reply.length >= 12 &&
        reply.readUInt16BE(0) === query.readUInt16BE(0)
      ) {
        const code = reply.readUInt16BE(2) & 15;
        const count = reply.readUInt16BE(6);
        if (code === 0 && (expectAnswers ? count > 0 : count === 0))
          resolve(count);
        else
          reject(
            Error(
              `TUN DNS failed for ${domain} (RCODE ${code}, ${count} answers)`,
            ),
          );
      }
    });
    socket.send(query, 53, "172.19.0.2");
    socket.once("close", () => clearTimeout(timer));
  }).finally(() => socket.close());
}

async function checkCachedYandexIpv6() {
  const token = "/ci-yandex-" + crypto.randomUUID();
  const logStart = clientLogs.length;
  const tls = await import("node:tls");
  const certificateAuthority = await fs.readFile(cert);
  const status = await new Promise((resolve, reject) => {
    const request = https.get(
      {
        hostname: "2001:db8::42",
        servername: "yandex.ru",
        path: token,
        ca: certificateAuthority,
        checkServerIdentity: (_, certificate) =>
          tls.checkServerIdentity("localhost", certificate),
        timeout: 6000,
      },
      (response) => {
        response.resume();
        resolve(response.statusCode);
      },
    );
    request.on("timeout", () =>
      request.destroy(Error("Cached IPv6 TLS timed out")),
    );
    request.on("error", reject);
  });
  if (
    status !== 204 ||
    !received.has(token) ||
    !clientLogs
      .slice(logStart)
      .includes("inbound connection to [2001:db8::42]:443")
  ) {
    throw Error("The TUN failed to recover cached IPv6 for yandex.ru");
  }
}

async function checkBoundPing() {
  const logStart = clientLogs.length;
  execFileSync(
    "cargo",
    [
      "test",
      "--locked",
      "--offline",
      "--manifest-path",
      "src-tauri/Cargo.toml",
      "tcp_ping::tests::actual_tcp_probe_bypasses_active_ci_tun",
      "--",
      "--exact",
      "--nocapture",
    ],
    {
      stdio: "inherit",
      windowsHide: true,
      env: { ...process.env, AQQUMA_CI_DIRECT_PING: "1" },
    },
  );
  await sleep(100);
  if (
    clientLogs
      .slice(logStart)
      .includes("inbound/tun[tun-in]: inbound connection to 1.1.1.1:443")
  ) {
    throw Error("Independent TCP ping entered the active TUN");
  }
}
const restored = async () => {
  let after;
  for (let i = 0; i < 20; i++) {
    after = snapshot();
    if (!after.testAdapters.length && isDeepStrictEqual(before, after))
      return true;
    await sleep(250);
  }
  throw Error(
    "TUN adapter, full route table or DNS baseline not restored: " +
      JSON.stringify(after),
  );
};
const ready = async () => {
  for (let n = 0; n < 100; n++) {
    if (hasExited(client))
      throw Error("TUN core exited: " + clientLogs.slice(-1600));
    try {
      const r = await fetch(`http://127.0.0.1:${api}/version`, {
        headers: { Authorization: "Bearer ci-local-api" },
        signal: AbortSignal.timeout(300),
      });
      if (r.ok) return;
    } catch {}
    await sleep(100);
  }
  throw Error("TUN readiness timeout: " + clientLogs.slice(-1600));
};
const request = async (protocol = "trojan") => {
  const token = "/ci-" + crypto.randomUUID();
  const relayStart = relayLogs.length,
    clientStart = clientLogs.length;
  const response = await new Promise((resolve) => {
    const c = spawn(
      "curl.exe",
      [
        "--noproxy",
        "*",
        "--max-time",
        "12",
        "--connect-timeout",
        "4",
        "--resolve",
        "localhost:443:198.51.100.42",
        "--cacert",
        cert,
        "-sS",
        "-o",
        "NUL",
        "-w",
        "%{http_code}",
        "https://localhost" + token,
      ],
      { windowsHide: true },
    );
    let data = "",
      error = "";
    c.stdout.on("data", (b) => (data += b));
    c.stderr.on("data", (b) => (error += b));
    c.once("exit", (code) => resolve({ code, status: data, error }));
  });
  await sleep(100);
  if (response.code !== 0 || response.status !== "204" || !received.has(token))
    throw Error(
      "TUN HTTPS token not delivered: " +
        JSON.stringify(response) +
        " " +
        clientLogs.slice(-2200),
    );
  const logs = clientLogs.slice(clientStart);
  if (!correlatedTunRelay(logs, relayLogs.slice(relayStart), protocol))
    throw Error(
      "Missing correlated tun-in -> Trojan -> relay evidence: " +
        logs +
        " " +
        relayLogs.slice(relayStart),
    );
  report.tunInboundObserved = true;
  return { requestTokenDelivered: true, correlatedTunConnection: true };
};
try {
  execFileSync(
    "cargo",
    [
      "test",
      "--locked",
      "--manifest-path",
      "src-tauri/Cargo.toml",
      "write_isolated_ci_tun_fixture",
      "--",
      "--nocapture",
    ],
    {
      stdio: "inherit",
      windowsHide: true,
      env: {
        ...process.env,
        AQQUMA_CI_TUN_FIXTURE: "1",
        AQQUMA_CI_PEER_PORT: String(peer),
        AQQUMA_CI_MIXED_PORT: String(mixed),
        AQQUMA_CI_API_PORT: String(api),
        AQQUMA_CI_TARGET_PORT: String(target.address().port),
      },
    },
  );
  for (const name of ["client", "server", "client-hy2", "server-hy2"])
    execFileSync(bin, ["check", "-c", path.join(dir, name + ".json")], {
      stdio: "inherit",
      windowsHide: true,
    });
  const baselineDirectStatus = directHttpsStatus();
  report.directHttps =
    baselineDirectStatus === "200" ? "pending" : "baseline-unavailable";
  server = start("server");
  await sleep(350);
  for (let i = 0; i < 12; i++) {
    const began = performance.now();
    clientLogs = "";
    client = start("client");
    await ready();
    if (i === 0) {
      const domains = ["yandex.ru", "www.gosuslugi.ru", "vk.com"];
      const counts = await Promise.all(
        domains.map((domain) => queryTunAddress(domain)),
      );
      report.regionalDns = Object.fromEntries(
        domains.map((domain, i) => [domain, counts[i]]),
      );
    }
    if (i === 0 && report.directHttps === "pending") {
      await checkDirectTun();
      report.directHttps = "verified-tun-and-core-direct";
      await checkBoundPing();
      report.directPing = "verified-outside-active-tun";
    }
    const evidence = await request();
    await stop(client);
    client = null;
    await restored();
    report.cycles.push({
      cycle: i + 1,
      ...evidence,
      baselineRestored: true,
      elapsedMs: Math.round(performance.now() - began),
    });
  }
  for (let i = 0; i < 3; i++) {
    clientLogs = "";
    client = start("client");
    await ready();
    await request();
    execFileSync("taskkill.exe", ["/PID", String(client.pid), "/F"], {
      windowsHide: true,
      stdio: "ignore",
    });
    await stop(client);
    client = null;
    await restored();
    clientLogs = "";
    client = start("client");
    await ready();
    await request();
    await stop(client);
    client = null;
    await restored();
    report.crashes++;
  }
  await stop(server);
  clientLogs = "";
  server = start("server", "-hy2");
  client = start("client", "-hy2");
  await ready();
  report.compatibleHysteria2 = await request("hysteria2");
  report.compatibleDns = await queryTunAddress("yandex.ru");
  report.compatibleYandexAaaa = await queryTunAddress("yandex.ru", 28, false);
  await checkCachedYandexIpv6();
  report.compatibleYandexCachedIpv6 = true;
  if (report.directHttps === "verified-tun-and-core-direct")
    await checkDirectTun();
  await stop(client);
  client = null;
  await restored();
  report.passed = true;
} catch (error) {
  report.error = String(error);
} finally {
  try {
    await stop(client);
    await stop(server);
    report.baselineRestored = await restored();
  } catch (error) {
    report.cleanupError = String(error);
    report.passed = false;
  }
  await new Promise((r) => target.close(r));
  await fs.writeFile(
    path.join(dir, "tun-stability-report.json"),
    JSON.stringify(report, null, 2),
  );
  await fs.writeFile(path.join(dir, "client-test.log"), allLogs.slice(-200000));
  await fs.writeFile(
    path.join(dir, "relay-test.log"),
    relayLogs.slice(-200000),
  );
  console.log(JSON.stringify(report, null, 2));
}
if (!report.passed) process.exitCode = 1;
