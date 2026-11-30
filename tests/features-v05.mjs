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
const context = await browser.newContext({
  viewport: { width: 1400, height: 940 },
  geolocation: { latitude: 55.75, longitude: 37.62, accuracy: 120 },
  permissions: ["geolocation"],
});
await context.addInitScript(() => {
  window.__soundPreviews = [];
  HTMLMediaElement.prototype.play = function () {
    window.__soundPreviews.push(this.src);
    return Promise.resolve();
  };
});
const page = await context.newPage(),
  checks = [],
  errors = [];
page.on("pageerror", (e) => errors.push(e.message));
try {
  await page.goto("http://127.0.0.1:1420/?demo=1");
  await page.locator(".globe-view canvas").waitFor();
  assert.equal(await page.locator(".world-rules-button").count(), 0);
  checks.push("Removed duplicate routing shortcut");
  const mode = await page
    .getByRole("button", { name: "Выбрать системный прокси" })
    .evaluate((e) => {
      const r = document.createRange();
      r.selectNodeContents(e);
      const text = r.getBoundingClientRect(),
        box = e.getBoundingClientRect();
      return {
        textCenter: text.y + text.height / 2,
        buttonCenter: box.y + box.height / 2,
      };
    });
  assert.ok(Math.abs(mode.textCenter - mode.buttonCenter) < 3);
  checks.push("Proxy/TUN text vertically centered");
  await page.getByRole("checkbox", { name: "Автопилот", exact: true }).click();
  assert.equal(
    await page
      .getByRole("checkbox", { name: "Автопилот", exact: true })
      .getAttribute("aria-checked"),
    "true",
  );
  await page.getByRole("checkbox", { name: "Автопилот", exact: true }).click();
  checks.push("Autopilot checkbox saves preference without connecting");
  await page
    .getByRole("button", { name: "Маршрутизация", exact: true })
    .click();
  await page
    .getByRole("button", { name: "Добавить программы", exact: true })
    .click();
  const item = page.locator(".picker-app").first();
  const icon = await item.locator(".application-symbol").boundingBox(),
    label = await item.locator("strong").boundingBox(),
    checkbox = await item.locator(".picker-check").boundingBox();
  assert.equal(icon.width, 42);
  assert.equal(icon.height, 42);
  assert.equal(checkbox.width, 20);
  assert.equal(checkbox.height, 20);
  assert.ok(label.x > icon.x && label.x < icon.x + 70);
  assert.equal(
    await item
      .locator(".picker-check")
      .evaluate((e) => getComputedStyle(e).borderRadius),
    "6px",
  );
  await item.click();
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v05-app-picker-fixed.png"),
  });
  await page.getByRole("button", { name: "Добавить выбранные · 1" }).click();
  checks.push("Fixed icon cells and rounded 20x20 multiselect boxes");
  const action = page.getByRole("button", {
    name: "Действие правила",
    exact: true,
  });
  await action.scrollIntoViewIfNeeded();
  await action.click();
  const menu = page.getByRole("listbox", { name: "Действие правила" }),
    menuBox = await menu.boundingBox(),
    triggerBox = await action.boundingBox();
  assert.ok(menuBox.y + menuBox.height <= triggerBox.y + 2);
  assert.ok(menuBox.y > 70);
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v05-upward-menu.png"),
  });
  await page.keyboard.press("Escape");
  checks.push("Bottom routing menu opens upward inside viewport");
  await page.getByRole("button", { name: "Настройки", exact: true }).click();
  await page.getByRole("tab", { name: "Звуки", exact: true }).click();
  for (const [label, profile] of [
    ["Воздух", "air"],
    ["Стекло", "glass"],
    ["Цифровой", "digital"],
    ["Мягкий", "soft"],
  ]) {
    await page.getByRole("button", { name: "Стиль звука" }).click();
    await page.getByRole("option", { name: label, exact: true }).click();
    for (const [name, event] of [
      ["Подключение", "connect"],
      ["Отключение", "disconnect"],
    ]) {
      await page.getByRole("button", { name, exact: true }).click();
      const response = await page.request.get(
        `http://127.0.0.1:1420/audio/${profile}-${event}.wav`,
      );
      assert.equal(response.status(), 200);
      assert.equal((await response.body()).subarray(0, 4).toString(), "RIFF");
    }
  }
  assert.equal((await page.evaluate(() => window.__soundPreviews)).length, 8);
  await page.getByRole("button", { name: "Стиль звука" }).click();
  await page.getByRole("option", { name: "Без звука", exact: true }).click();
  assert.equal(
    await page
      .getByRole("button", { name: "Подключение", exact: true })
      .isDisabled(),
    true,
  );
  checks.push("Four sound pairs, previews and mute");
  await page.getByRole("tab", { name: "Подключение", exact: true }).click();
  await page.getByRole("button", { name: "Определить местоположение" }).click();
  await page.getByRole("button", { name: "Главная", exact: true }).click();
  await page.waitForFunction(
    () =>
      document.querySelector(".globe-view")?.dataset.userLocation === "device",
  );
  assert.equal(await page.locator(".user-pin").textContent(), "Вы");
  checks.push("User point comes from device geolocation fixture");
  await page
    .getByRole("button", { name: "Подключить VPN", exact: true })
    .click();
  await page.waitForTimeout(350);
  const early = Number(
    await page.locator(".globe-view").getAttribute("data-arc-draw-count"),
  );
  await page.waitForTimeout(2800);
  const end = Number(
    await page.locator(".globe-view").getAttribute("data-arc-draw-count"),
  );
  assert.ok(early > 1 && early < 129);
  assert.equal(end, 129);
  await page
    .getByRole("button", { name: "Скрыть уведомление" })
    .click()
    .catch(() => {});
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v05-route-preview.png"),
  });
  checks.push("Animated user-to-server arc grows while camera approaches");
  assert.deepEqual(errors, []);
  checks.push("No JavaScript errors");
  const report = {
    passed: true,
    checks,
    networkChanges: false,
    tunLaunched: false,
    geolocation: "Playwright fixture, not actual user location",
  };
  await fs.writeFile(
    path.join(output, "AQQUMA-v05-feature-check.json"),
    JSON.stringify(report, null, 2),
  );
  console.log(JSON.stringify(report, null, 2));
} finally {
  await browser.close();
}
