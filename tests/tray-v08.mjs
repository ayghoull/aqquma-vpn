import { chromium } from "playwright";
import assert from "node:assert/strict";
import { test } from "node:test";
import { mkdir } from "node:fs/promises";
import path from "node:path";

const base = new URL(process.env.AQQUMA_UI_ORIGIN ?? "http://127.0.0.1:1420")
  .origin;
const out = path.resolve(process.env.AQQUMA_OUTPUT_DIR ?? ".test-data/tray");
await mkdir(out, { recursive: true });

test("tray renders all profiles and issues an explicit connection command for the chosen server", async (t) => {
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 330, height: 398 } });
  page.setDefaultTimeout(4000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.route("**/*", (route) =>
    new URL(route.request().url()).origin === base
      ? route.continue()
      : route.abort(),
  );
  await page.addInitScript(() => {
    const servers = Array.from({ length: 13 }, (_, index) => ({
      id: String(index),
      name:
        ["⚡ Авто", "Финляндия", "Нидерланды", "Германия"][index] ??
        `Профиль №${index}`,
      city: ["", "Хельсинки", "Амстердам", "Франкфурт"][index] ?? "Стокгольм",
      country: ["??", "FI", "NL", "DE"][index] ?? "SE",
      protocol: index === 0 ? "Auto · Xray" : "VLESS · REALITY",
      isAuto: index === 0,
      lat: 0,
      lng: 0,
      ping: [null, 46, null, 184][index] ?? null,
      latencyKind: "tcp",
      load: null,
    }));
    const snapshot = {
      status: "disconnected",
      verified: false,
      selectedId: "0",
      error: null,
      preferences: { accent: "teal", mode: "proxy" },
      subscription: { servers },
    };
    const callbacks = new Map(),
      listeners = new Map();
    let counter = 0;
    window.isTauri = true;
    window.commands = [];
    window.sendState = (next) => {
      Object.assign(snapshot, next);
      listeners.get("vpn-state")?.({ payload: { ...snapshot } });
    };
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "tray-panel" } },
      transformCallback(callback) {
        callbacks.set(++counter, callback);
        return counter;
      },
      async invoke(command, args) {
        switch (command) {
          case "get_state":
            return { ...snapshot };
          case "plugin:event|listen":
            listeners.set(args.event, callbacks.get(args.handler));
            return 1;
          case "plugin:event|unlisten":
            return;
          case "connect_server":
            window.commands.push([command, args]);
            window.sendState({ status: "connecting", selectedId: args.id });
            return;
          case "disconnect":
            window.commands.push([command, args]);
            window.sendState({ status: "disconnected" });
            return;
          case "window_control":
            window.commands.push([command, args]);
            return;
          default:
            throw new Error("Unmocked: " + command);
        }
      },
    };
  });
  await page.goto(base + "/?view=tray");
  const popup = page.locator(".tray-popup");
  const profiles = popup.getByRole("region", { name: /Серверы/ });
  const auto = page.getByRole("button", { name: /Авто/ });
  await auto.waitFor();
  assert.equal(await profiles.getByRole("button").count(), 13);
  assert.ok(!(await auto.textContent()).includes("⚡"));
  assert.equal(await auto.locator("svg.lucide-zap").count(), 1);
  assert.ok(
    (await auto
      .locator("strong")
      .evaluate((text) => +getComputedStyle(text).fontWeight)) >= 750,
  );
  assert.equal(await page.getByText("n/a", { exact: true }).count(), 11);
  await page.screenshot({
    path: path.join(out, "tray-330.png"),
    animations: "disabled",
  });
  await page.getByRole("button", { name: /Профиль №12/ }).click();
  assert.deepEqual(await page.evaluate(() => window.commands), []);
  assert.equal(
    await profiles.getByRole("button", { pressed: true }).count(),
    1,
  );
  await page.getByRole("button", { name: "Подключиться", exact: true }).click();
  assert.deepEqual(await page.evaluate(() => window.commands.at(-1)), [
    "connect_server",
    { id: "12" },
  ]);
  await page
    .getByRole("button", { name: "Отменить подключение", exact: true })
    .click();
  assert.equal(
    await page.evaluate(() => window.commands.at(-1)[0]),
    "disconnect",
  );
  await page.evaluate(() =>
    window.sendState({
      status: "connected",
      verified: true,
      selectedId: "12",
      preferences: { accent: "violet", mode: "tun" },
    }),
  );
  await page
    .getByRole("button", { name: "Отключиться", exact: true })
    .waitFor();
  await page.waitForFunction(
    () => document.documentElement.dataset.accent === "violet",
  );
  assert.match(
    await profiles.getByRole("button").first().textContent(),
    /Профиль №12/,
  );
  assert.equal(
    await popup
      .locator(".server-auto-icon")
      .evaluate((icon) => getComputedStyle(icon).color),
    "rgb(177, 154, 255)",
  );
  await page.getByRole("button", { name: /Авто/ }).click();
  await page
    .getByRole("button", { name: "Сменить сервер", exact: true })
    .waitFor();
  await page.screenshot({
    path: path.join(out, "tray-violet.png"),
    animations: "disabled",
  });
  await page.setViewportSize({ width: 284, height: 370 });
  await page
    .getByRole("button", { name: /Профиль №12/ })
    .scrollIntoViewIfNeeded();
  await page.screenshot({
    path: path.join(out, "tray-compact.png"),
    animations: "disabled",
  });
  assert.ok(
    await popup.locator("footer").evaluate((footer) => {
      const { right, bottom } = footer.getBoundingClientRect();
      return right <= innerWidth && bottom <= innerHeight;
    }),
  );
  await page.keyboard.press("Escape");
  assert.deepEqual(await page.evaluate(() => window.commands.at(-1)), [
    "window_control",
    { action: "hide-tray" },
  ]);
  await page
    .getByRole("button", { name: "Сменить сервер", exact: true })
    .click();
  assert.deepEqual(await page.evaluate(() => window.commands.at(-1)), [
    "connect_server",
    { id: "0" },
  ]);
  await page.keyboard.press("Escape");
  assert.deepEqual(await page.evaluate(() => window.commands.at(-1)), [
    "window_control",
    { action: "hide-tray" },
  ]);
  await page.getByRole("button", { name: "Открыть приложение" }).click();
  assert.deepEqual(await page.evaluate(() => window.commands.at(-1)), [
    "window_control",
    { action: "show-main" },
  ]);
  await page.getByRole("button", { name: "Выйти из AQQUMA" }).click();
  assert.deepEqual(await page.evaluate(() => window.commands.at(-1)), [
    "window_control",
    { action: "quit" },
  ]);
  assert.deepEqual(errors, []);
});
