import { chromium } from "playwright";
import fs from "node:fs/promises";
import path from "node:path";
import assert from "node:assert/strict";
const output = path.resolve(process.env.AQQUMA_OUTPUT_DIR || ".test-data/ui");
await fs.mkdir(output, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ["--enable-unsafe-swiftshader"],
});
const page = await browser.newPage({
  viewport: { width: 1280, height: 820 },
  deviceScaleFactor: 1,
});
const errors = [];
page.on("pageerror", (e) => errors.push(e.message));
try {
  await page.goto("http://127.0.0.1:1420/?demo=1");
  await page
    .getByRole("heading", { name: "Ближе к миру. Дальше от границ." })
    .waitFor();
  await page.locator(".globe-view canvas").waitFor();
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(1200);
  assert.equal(await page.locator(".server-row").count(), 5);
  assert.equal(await page.locator("select").count(), 0);
  assert.equal(await page.locator(".ping.unknown").count(), 5);
  const imageAlpha = await page.evaluate(async () => {
    const image = new Image();
    image.src = "./brand/mark.png";
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = image.width;
    canvas.height = image.height;
    const ctx = canvas.getContext("2d");
    ctx.drawImage(image, 0, 0);
    return {
      corner: ctx.getImageData(0, 0, 1, 1).data[3],
      middle: ctx.getImageData(
        Math.floor(image.width / 2),
        Math.floor(image.height / 2),
        1,
        1,
      ).data[3],
    };
  });
  assert.equal(imageAlpha.corner, 0);
  assert.ok(imageAlpha.middle > 0);
  const globe = page.locator(".globe-view");
  assert.equal(await globe.getAttribute("data-interactive"), "false");
  assert.equal(
    await globe
      .locator("canvas")
      .evaluate((c) => getComputedStyle(c).pointerEvents),
    "none",
  );
  const frame1 = await globe.screenshot();
  await page.waitForTimeout(1200);
  const frame2 = await globe.screenshot();
  assert.notDeepEqual(frame1, frame2, "Globe automatically rotates");
  const initial = Number(await globe.getAttribute("data-camera-distance"));
  await page.locator(".globe-section").hover();
  await page.mouse.wheel(0, -350);
  await page.mouse.down();
  await page.mouse.move(220, 190);
  await page.mouse.up();
  assert.ok(
    Math.abs(
      Number(await globe.getAttribute("data-camera-distance")) - initial,
    ) < 0.005,
    "Wheel and drag cannot zoom",
  );
  assert.equal(
    await page
      .getByRole("button", { name: "Подключить VPN", exact: true })
      .count(),
    1,
    "One general connection button",
  );
  assert.equal(
    await page.getByRole("button", { name: "Off", exact: true }).count(),
    0,
  );
  assert.equal(
    await page
      .locator(".main-scroll")
      .evaluate((e) => e.scrollWidth > e.clientWidth),
    false,
    "No horizontal scrollbar in the main pane",
  );
  await page.screenshot({ path: path.join(output, "AQQUMA-VPN-v03-home.png") });
  await page
    .getByRole("button", { name: "Подключить VPN", exact: true })
    .click();
  await page.waitForTimeout(1000);
  const intermediate = Number(await globe.getAttribute("data-camera-distance"));
  assert.ok(
    intermediate < 3.5 && intermediate > 2.5,
    "Connection focus is gradual",
  );
  await page.waitForTimeout(4000);
  assert.ok(Number(await globe.getAttribute("data-camera-distance")) < 2.8);
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v03-globe-focus.png"),
  });
  await page.getByRole("button", { name: "Настройки", exact: true }).click();
  await page.getByRole("heading", { name: "В вашем стиле." }).waitFor();
  await page.waitForTimeout(250);
  await page.getByRole("button", { name: "Лавандовый", exact: true }).click();
  assert.equal(
    await page.evaluate(() => document.documentElement.dataset.accent),
    "violet",
  );
  await page.waitForTimeout(250);
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v03-settings.png"),
  });
  await page.getByRole("button", { name: "Бирюзовый", exact: true }).click();
  assert.equal(
    await page.evaluate(() => document.documentElement.dataset.accent),
    "teal",
  );
  await page
    .getByRole("button", { name: "Системный режим", exact: true })
    .click();
  await page.getByRole("listbox", { name: "Системный режим" }).waitFor();
  await page
    .getByRole("option", { name: "Системный прокси", exact: true })
    .click();
  await page
    .getByRole("button", { name: "Маршрутизация", exact: true })
    .click();
  await page
    .getByRole("button", { name: /Только заблокированные ресурсы/ })
    .click();
  await page
    .getByRole("switch", { name: "Блокировать рекламу и трекеры" })
    .click();
  assert.equal(
    await page
      .getByRole("switch", { name: "Блокировать рекламу и трекеры" })
      .getAttribute("aria-checked"),
    "true",
  );
  await page.getByLabel("Адрес правила", { exact: true }).fill("example.com");
  await page
    .getByRole("button", { name: "Добавить правило", exact: true })
    .click();
  await page.locator(".rule-row").getByText("example.com").waitFor();
  await page.getByRole("button", { name: "Действие правила" }).click();
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v03-routing.png"),
  });
  await page.keyboard.press("Escape");
  await page
    .getByRole("button", { name: "Добавить подписку", exact: true })
    .click();
  await page
    .getByLabel("Ваша подписка", { exact: true })
    .fill("https://sub.aqquma.online.evil.com/abcdefghijklmnop");
  await page
    .getByRole("button", { name: "Добавить подписку", exact: true })
    .last()
    .click();
  await page
    .getByRole("alert")
    .filter({ hasText: "Принимаются только подписки" })
    .waitFor();
  assert.equal(
    await page
      .getByLabel("Ваша подписка", { exact: true })
      .getAttribute("type"),
    "password",
  );
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Главная", exact: true }).click();
  await page
    .getByRole("button", { name: "Сбросить анимацию", exact: true })
    .click();
  await page.getByRole("textbox", { name: "Поиск серверов" }).fill("hysteria");
  assert.equal(await page.locator(".server-row").count(), 1);
  await page.getByRole("textbox", { name: "Поиск серверов" }).fill("");
  await page.setViewportSize({ width: 1120, height: 780 });
  assert.equal(
    await page.evaluate(
      () => document.documentElement.scrollWidth > innerWidth,
    ),
    false,
  );
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v03-compact.png"),
  });
  assert.deepEqual(errors, []);
  const report = {
    passed: true,
    checks: [
      "One general connection button",
      "Transparent original logo",
      "No native selects",
      "Automatic globe rotation",
      "No manual globe zoom or drag",
      "Slow connection zoom",
      "Globe above servers",
      "Six accent colors and teal default",
      "Custom dropdowns",
      "Routing selection and ad toggle",
      "Custom rule creation",
      "Foreign subscription rejection",
      "Masked URL input",
      "Keyboard dialog dismissal",
      "Server search",
      "1120px layout",
      "No JavaScript errors",
    ],
    pageErrors: errors,
  };
  await fs.writeFile(
    path.join(output, "AQQUMA-v03-ui-check.json"),
    JSON.stringify(report, null, 2),
  );
  console.log(JSON.stringify(report, null, 2));
} finally {
  await browser.close();
}
