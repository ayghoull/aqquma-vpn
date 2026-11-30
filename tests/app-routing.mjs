// Browser-only UI fixture. No executable is launched by selecting an application.
import { chromium } from "playwright";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import path from "node:path";
const output = path.resolve(process.env.AQQUMA_OUTPUT_DIR || ".test-data/ui");
await fs.mkdir(output, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ["--enable-unsafe-swiftshader"],
});
const page = await browser.newPage({ viewport: { width: 1400, height: 940 } });
const errors = [];
page.on("pageerror", (e) => errors.push(e.message));
try {
  await page.goto("http://127.0.0.1:1420/?demo=1");
  await page
    .getByRole("heading", { name: "Ближе к миру. Дальше от границ." })
    .waitFor();
  await page.evaluate(() => document.fonts.ready);
  await page.locator("canvas").waitFor();
  await page.waitForTimeout(600);
  assert.ok(
    (
      await page.locator("h1").evaluate((e) => getComputedStyle(e).fontFamily)
    ).includes("AQQUMA SF"),
  );
  assert.equal(
    await page.locator("body").evaluate((e) => getComputedStyle(e).userSelect),
    "none",
  );
  assert.ok(
    await page
      .locator(".server-info>small")
      .first()
      .evaluate((e) => parseFloat(getComputedStyle(e).fontSize) >= 10),
  );
  assert.equal(
    await page.locator(".server-toolbar").getByRole("button").count(),
    2,
  );
  assert.equal(
    await page
      .getByRole("button", { name: "Подключить VPN", exact: true })
      .count(),
    1,
  );
  await page.screenshot({ path: path.join(output, "AQQUMA-VPN-v03-home.png") });
  await page.getByRole("button", { name: "Приложения", exact: true }).click();
  await page.getByRole("heading", { name: "Каждому — свой путь." }).waitFor();
  await page
    .getByRole("button", { name: "Добавить приложения", exact: true })
    .click();
  await page.getByRole("checkbox").filter({ hasText: "Firefox" }).click();
  await page.getByRole("checkbox").filter({ hasText: "Discord" }).click();
  await page.getByRole("button", { name: "Добавить выбранные · 2" }).click();
  assert.equal(await page.locator(".configured-app").count(), 2);
  await page
    .getByRole("button", { name: "Добавить приложения", exact: true })
    .click();
  await page.getByRole("tab", { name: "Установленные", exact: true }).click();
  await page.getByRole("checkbox").filter({ hasText: "Steam" }).click();
  await page.getByRole("button", { name: "Добавить выбранные · 1" }).click();
  assert.equal(await page.locator(".configured-app").count(), 3);
  await page
    .getByRole("button", { name: "Добавить приложения", exact: true })
    .click();
  await page.getByRole("tab", { name: "По пути", exact: true }).click();
  await page
    .getByLabel("Полные пути к приложениям")
    .fill("C:\\Programs\\Music\\music.exe\nC:\\Games\\Game\\game.exe");
  await page
    .getByRole("button", { name: "Добавить по пути", exact: true })
    .click();
  assert.equal(await page.locator(".configured-app").count(), 5);
  await page
    .getByRole("button", { name: "Маршрутизация приложений", exact: true })
    .click();
  await page
    .getByRole("option", { name: "Только выбранные через VPN", exact: true })
    .click();
  await page
    .getByRole("button", { name: "Применить маршруты", exact: true })
    .click();
  await page
    .getByRole("button", { name: "Выбрать TUN", exact: true })
    .waitFor();
  assert.equal(
    await page
      .getByRole("button", { name: "Выбрать TUN", exact: true })
      .getAttribute("aria-pressed"),
    "true",
  );
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(output, "AQQUMA-VPN-v03-apps.png") });
  await page.getByRole("button", { name: "Журнал", exact: true }).click();
  await page.getByRole("heading", { name: "Всё на виду." }).waitFor();
  assert.ok(
    await page
      .locator(".console")
      .evaluate((e) => getComputedStyle(e).backdropFilter.includes("blur")),
  );
  await page.screenshot({ path: path.join(output, "AQQUMA-VPN-v03-logs.png") });
  await page.getByRole("button", { name: "Настройки", exact: true }).click();
  await page.getByRole("heading", { name: "В вашем стиле." }).waitFor();
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v03-settings.png"),
  });
  await page.setViewportSize({ width: 1120, height: 780 });
  assert.equal(
    await page.evaluate(
      () => document.documentElement.scrollWidth > innerWidth,
    ),
    false,
  );
  await page.getByRole("button", { name: "Приложения", exact: true }).click();
  await page.getByRole("heading", { name: "Каждому — свой путь." }).waitFor();
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v03-compact.png"),
  });
  assert.deepEqual(errors, []);
  const report = {
    passed: true,
    checks: [
      "Attached SF font",
      "Larger metadata text",
      "Interface text selection disabled",
      "Ping and refresh next to server list",
      "One shared connect button",
      "Multiple running apps",
      "Installed app selection",
      "Multiple explicit EXE paths",
      "Include policy switches to TUN without connecting",
      "Soft panel blur",
      "1120px layout",
      "No JavaScript errors",
    ],
    networkChanges: false,
    tunLaunched: false,
  };
  await fs.writeFile(
    path.join(output, "AQQUMA-v03-apps-check.json"),
    JSON.stringify(report, null, 2),
  );
  console.log(JSON.stringify(report, null, 2));
} finally {
  await browser.close();
}
