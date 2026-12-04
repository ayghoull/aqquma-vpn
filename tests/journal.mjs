import assert from "node:assert/strict";
import { chromium } from "playwright";

const origin = process.env.AQQUMA_UI_ORIGIN ?? "http://127.0.0.1:1420";
const browser = await chromium.launch({
  args: ["--enable-unsafe-swiftshader"],
});
try {
  const page = await browser.newPage({
    viewport: { width: 1400, height: 940 },
  });
  await page.route("**/*", (route) =>
    new URL(route.request().url()).origin === origin
      ? route.continue()
      : route.abort(),
  );
  await page.addInitScript(() => {
    const time = 1796386470;
    const deadline = (connection, address, tag) =>
      `+0300 2026-12-04 15:14:30 ERROR [${connection} 15.4s] connection: open connection to ${address} using ${tag}: context deadline exceeded`;
    const entry = (message, connectionGeneration, level = "error") => ({
      message,
      connectionGeneration,
      level,
      time,
    });
    const callbacks = new Map(),
      listeners = new Map();
    let counter = 0;
    window.isTauri = true;
    window.addPreviousError = () =>
      listeners.get("vpn-log")?.({
        payload: entry(
          deadline(19, "192.0.2.19:443", "outbound/vless[sweden]"),
          4,
        ),
      });
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "main" } },
      transformCallback(callback) {
        callbacks.set(++counter, callback);
        return counter;
      },
      async invoke(command, args) {
        switch (command) {
          case "get_state": {
            const { empty } = await import("/src/lib/api.ts");
            return {
              ...empty,
              status: "connected",
              verified: true,
              connectionGeneration: 5,
              logs: [
                entry(
                  deadline(10, "192.0.2.10:443", "outbound/vless[sweden]"),
                  4,
                ),
                entry("Выход через Авто проверен", 5, "info"),
                entry(
                  deadline(20, "192.0.2.20:443", "outbound/socks[auto]"),
                  5,
                ),
                entry(deadline(21, "192.0.2.21:80", "outbound/socks[auto]"), 5),
                entry("FATAL: не удалось запустить ядро", 5),
              ],
            };
          }
          case "environment":
            return { isAdmin: false, preview: false };
          case "plugin:event|listen":
            listeners.set(args.event, callbacks.get(args.handler));
            return 1;
          case "plugin:event|unlisten":
            return;
          default:
            throw new Error("Unmocked: " + command);
        }
      },
    };
  });

  await page.goto(origin);
  await page.getByRole("button", { name: "Журнал", exact: true }).click();
  const journal = page.getByRole("log", { name: "Журнал ядра" });
  await journal.getByText("Выход через Авто проверен").waitFor();
  assert.equal(await journal.getByText(/192\.0\.2\.10/).count(), 0);
  await page.evaluate(() => window.addPreviousError());
  assert.equal(await journal.getByText(/192\.0\.2\.19/).count(), 0);
  assert.equal(await journal.getByText(/FATAL/).count(), 1);
  await journal.getByText("Тайм-аут соединения ×2").click();
  assert.ok(await journal.getByText(/192\.0\.2\.20/).isVisible());
  assert.ok(await journal.getByText(/192\.0\.2\.21/).isVisible());
  await page.getByRole("button", { name: "Показать предыдущие" }).click();
  assert.ok(await journal.getByText(/192\.0\.2\.10/).isVisible());
  assert.ok(await journal.getByText(/192\.0\.2\.19/).isVisible());
  console.log(
    "PASS: current connection journal, late cross-session events, expandable duplicate timeouts and visible fatal errors",
  );
} finally {
  await browser.close();
}
