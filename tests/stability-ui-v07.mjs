import { chromium } from "playwright";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import path from "node:path";
const out = path.resolve(process.env.AQQUMA_OUTPUT_DIR || ".test-data/ui");
await fs.mkdir(out, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ["--enable-unsafe-swiftshader"],
});
const page = await browser.newPage({ viewport: { width: 1400, height: 940 } }),
  checks = [],
  errors = [];
await page.addInitScript(() => {
  window.__geoCalls = 0;
  Object.defineProperty(navigator, "geolocation", {
    value: {
      getCurrentPosition() {
        window.__geoCalls++;
        throw Error("Real geolocation is forbidden");
      },
    },
  });
});
page.on("pageerror", (e) => errors.push(e.message));
try {
  await page.goto("http://127.0.0.1:1420/?demo=1");
  await page.locator(".globe-view canvas").waitFor();
  await page.evaluate(() => document.fonts.ready);
  assert.equal(
    await page
      .getByRole("checkbox", { name: "Автопилот", exact: true })
      .count(),
    0,
    "Global autopilot removed",
  );
  checks.push("No global autopilot control or fastest-server marker");
  assert.equal(await page.locator(".fastest-mark").count(), 0);
  await page.getByRole("button", { name: "Измерить пинг" }).click();
  await page.waitForTimeout(300);
  assert.equal(
    await page.locator(".notice").count(),
    0,
    "Ping must never show a popup",
  );
  assert.ok(
    await page
      .locator(".ping")
      .allTextContents()
      .then((x) => x.every((t) => t.includes("n/a"))),
  );
  checks.push("Unavailable ping renders n/a without popups");
  assert.equal(
    await page.locator(".globe-view").getAttribute("data-origin"),
    "moscow",
  );
  assert.equal(await page.locator(".user-pin").textContent(), "Вы");
  assert.equal(await page.evaluate(() => window.__geoCalls), 0);
  checks.push("Moscow origin without any geolocation request");
  await page
    .getByRole("button", { name: "Подключить VPN", exact: true })
    .click();
  await page.waitForTimeout(2700);
  assert.ok(
    Number(
      await page.locator(".globe-view").getAttribute("data-arc-draw-count"),
    ) > 0,
  );
  await page.screenshot({ path: path.join(out, "AQQUMA-VPN-v07-route.png") });
  await page.getByRole("button", { name: "Сбросить анимацию" }).click();
  await page.waitForTimeout(150);
  await page
    .getByRole("button", { name: "Подключить VPN", exact: true })
    .click();
  await page.waitForTimeout(300);
  const progress = Number(
    await page.locator(".globe-view").getAttribute("data-arc-progress"),
  );
  assert.ok(progress > 0 && progress < 0.9);
  checks.push("Route restarts when reconnecting to the same server");
  await page.getByRole("button", { name: "Настройки", exact: true }).click();
  await page.getByRole("tab", { name: "Подключение", exact: true }).click();
  assert.equal(
    await page
      .getByRole("button", { name: "Определить местоположение" })
      .count(),
    0,
  );
  assert.equal(await page.getByText("Моя точка", { exact: true }).count(), 0);
  checks.push("Geolocation settings removed");
  assert.deepEqual(errors, []);
  checks.push("No JavaScript errors");
  const report = {
    passed: true,
    checks,
    tunLaunched: false,
    networkChanges: false,
  };
  await fs.writeFile(
    path.join(out, "AQQUMA-v07-ui-check.json"),
    JSON.stringify(report, null, 2),
  );
  console.log(JSON.stringify(report, null, 2));
} finally {
  await browser.close();
}
