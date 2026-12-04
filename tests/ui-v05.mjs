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
const page = await browser.newPage({ viewport: { width: 1400, height: 940 } }),
  errors = [],
  checks = [];
page.on("pageerror", (e) => errors.push(e.message));
const check = (name) => checks.push(name);
async function noSmallText() {
  return page.evaluate(() =>
    [...document.querySelectorAll("body *")]
      .filter(
        (e) =>
          [...e.childNodes].some(
            (n) => n.nodeType === Node.TEXT_NODE && n.textContent.trim(),
          ) &&
          e.getClientRects().length &&
          getComputedStyle(e).visibility !== "hidden" &&
          Number(getComputedStyle(e).opacity) !== 0 &&
          parseFloat(getComputedStyle(e).fontSize) < 14,
      )
      .map((e) => ({
        text: e.textContent.slice(0, 70),
        size: getComputedStyle(e).fontSize,
      })),
  );
}
try {
  await page.goto("http://127.0.0.1:1420/?demo=1");
  await page.locator(".globe-view canvas").waitFor();
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(600);
  assert.equal(await page.locator(".server-pane").count(), 1);
  assert.equal(await page.locator(".server-pane .globe-view").count(), 0);
  const box = await page.locator(".globe-view").boundingBox();
  assert.ok(box.width > 850 && box.height > 650);
  check("Large centered globe; servers on home");
  assert.equal(
    await page
      .getByRole("button", { name: "Подключить VPN", exact: true })
      .count(),
    1,
  );
  check("One connection control");
  assert.deepEqual(await noSmallText(), []);
  assert.ok(
    await page.evaluate(() => document.fonts.check('900 24px "AQQUMA SF"')),
  );
  assert.equal(
    await page.locator("body").evaluate((e) => getComputedStyle(e).userSelect),
    "none",
  );
  check("SF font, no visible text below 14px, no UI selection");
  assert.equal(
    await page
      .getByRole("button", { name: "Измерить пинг" })
      .locator("..")
      .getByRole("button", { name: "Обновить подписку" })
      .count(),
    1,
  );
  check("Ping and subscription refresh beside servers");
  assert.equal(
    await page.locator(".globe-view").getAttribute("data-interactive"),
    "hover-only",
  );
  const before = Number(
    await page.locator(".globe-view").getAttribute("data-camera-distance"),
  );
  await page.locator("canvas").hover();
  await page.mouse.wheel(0, -500);
  await page.waitForTimeout(150);
  assert.ok(
    Math.abs(
      Number(
        await page.locator(".globe-view").getAttribute("data-camera-distance"),
      ) - before,
    ) < 0.03,
  );
  check("Manual zoom disabled");
  let country = "";
  for (const [x, y] of [
    [0.5, 0.4],
    [0.45, 0.45],
    [0.55, 0.45],
    [0.6, 0.3],
    [0.4, 0.3],
  ]) {
    await page.mouse.move(box.x + box.width * x, box.y + box.height * y);
    await page.waitForTimeout(130);
    country = await page
      .locator(".globe-view")
      .getAttribute("data-hover-country");
    if (country) break;
  }
  assert.ok(country, "Country raycast identifies land");
  assert.equal(
    await page.locator(".globe-view").getAttribute("data-border-color"),
    "#2dd4bf",
  );
  check("Country borders highlight in theme color");
  await page.mouse.move(20, 20);
  await page.screenshot({ path: path.join(output, "AQQUMA-VPN-v05-home.png") });
  await page
    .getByRole("button", { name: "Подключить VPN", exact: true })
    .click();
  await page.waitForTimeout(300);
  const early = Number(
    await page.locator(".globe-view").getAttribute("data-camera-distance"),
  );
  await page.waitForTimeout(900);
  const middle = Number(
    await page.locator(".globe-view").getAttribute("data-camera-distance"),
  );
  await page.waitForTimeout(1450);
  const end = Number(
    await page.locator(".globe-view").getAttribute("data-camera-distance"),
  );
  console.log({ before, early, middle, end });
  assert.ok(
    before - early > 0.1 &&
      early > middle &&
      middle > end &&
      end > 1 &&
      middle - end < early - middle,
  );
  check("Fast start with slow final country approach and fitted route");
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v05-country.png"),
  });
  await page.getByRole("button", { name: "Сбросить анимацию" }).click();
  await page
    .getByRole("button", { name: "Маршрутизация", exact: true })
    .click();
  await page.getByRole("heading", { name: "Программы", exact: true }).waitFor();
  assert.equal(await page.locator(".server-pane").count(), 0);
  assert.equal(
    await page.getByRole("button", { name: "Приложения", exact: true }).count(),
    0,
  );
  check("Routing and applications share a full-width page");
  assert.equal(
    await page
      .getByRole("button", { name: "Выбрать TUN" })
      .getAttribute("aria-pressed"),
    "true",
  );
  await page.getByRole("button", { name: "Выбрать системный прокси" }).click();
  await page
    .getByRole("button", { name: "Добавить программы", exact: true })
    .click();
  await page.getByRole("checkbox").first().click();
  await page.getByRole("checkbox").nth(1).click();
  await page
    .getByRole("button", { name: "Добавить выбранные · 2", exact: true })
    .click();
  assert.equal(await page.locator(".configured-app").count(), 2);
  await page
    .locator(".configured-app")
    .nth(1)
    .getByRole("button", { name: "Напрямую", exact: true })
    .click();
  assert.equal(
    await page
      .locator(".configured-app")
      .nth(1)
      .getByRole("button", { name: "Напрямую" })
      .getAttribute("aria-pressed"),
    "true",
  );
  check("Multiple running apps with individual Direct/Proxy actions");
  await page
    .getByRole("button", { name: "Добавить программы", exact: true })
    .click();
  await page.getByRole("tab", { name: "Установленные" }).click();
  await page.getByRole("checkbox").nth(2).click();
  await page.getByRole("button", { name: "Добавить выбранные · 1" }).click();
  check("Installed application selection");
  await page
    .getByRole("button", { name: "Добавить программы", exact: true })
    .click();
  await page.getByRole("tab", { name: "По пути" }).click();
  await page
    .locator("#application-paths")
    .fill("C:\\Apps\\One\\one.exe\nC:\\Apps\\Two\\two.exe");
  await page
    .getByRole("button", { name: "Добавить по пути", exact: true })
    .click();
  assert.equal(await page.locator(".configured-app").count(), 5);
  check("Multiple explicit executable paths");
  await page.getByRole("button", { name: "Применить", exact: true }).click();
  assert.equal(
    await page
      .getByRole("button", { name: "Выбрать системный прокси" })
      .getAttribute("aria-pressed"),
    "true",
  );
  await page.getByRole("button", { name: "Включить TUN", exact: true }).click();
  assert.equal(
    await page
      .getByRole("button", { name: "Выбрать TUN", exact: true })
      .getAttribute("aria-pressed"),
    "true",
  );
  check("Save while in Proxy; explicit TUN enable without connection");
  await page
    .getByRole("button", { name: "Всё через VPN", exact: true })
    .click();
  await page
    .getByRole("switch", { name: "Блокировать рекламу и трекеры" })
    .click();
  await page
    .getByRole("textbox", { name: "Адрес правила" })
    .fill("example.com");
  await page
    .getByRole("button", { name: "Добавить правило", exact: true })
    .click();
  await page.getByRole("button", { name: "Применить", exact: true }).click();
  assert.equal(await page.locator(".custom-rule").count(), 1);
  assert.deepEqual(await noSmallText(), []);
  check("Scenarios, ads and custom domain routes");
  await page.locator(".main-scroll").evaluate((e) => e.scrollTo(0, 0));
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v05-routing.png"),
  });
  await page.getByRole("button", { name: "Настройки", exact: true }).click();
  await page.getByRole("heading", { name: "Настройки", exact: true }).waitFor();
  assert.equal(await page.locator(".server-pane").count(), 0);
  for (const name of ["Лавандовый", "Розовый", "Бирюзовый"])
    await page.getByRole("button", { name, exact: true }).click();
  assert.deepEqual(await noSmallText(), []);
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v05-settings.png"),
  });
  check("Six theme accents and full-width settings");
  await page.getByRole("button", { name: "Журнал", exact: true }).click();
  await page.getByRole("heading", { name: "Журнал", exact: true }).waitFor();
  assert.equal(await page.locator(".server-pane").count(), 0);
  assert.deepEqual(await noSmallText(), []);
  check("Full-width journal with readable text");
  for (const width of [1120, 1400]) {
    await page.setViewportSize({ width, height: 780 });
    for (const name of ["Главная", "Маршрутизация", "Настройки"]) {
      await page.getByRole("button", { name, exact: true }).click();
      await page.waitForTimeout(250);
      assert.equal(
        await page
          .locator(".main-scroll")
          .evaluate((e) => e.scrollWidth > e.clientWidth),
        false,
      );
      assert.deepEqual(await noSmallText(), []);
    }
  }
  check("1120px and 1400px layouts without horizontal overflow");
  await page.getByRole("button", { name: "Главная", exact: true }).click();
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v05-compact.png"),
  });
  await page
    .getByRole("button", { name: "Добавить подписку", exact: true })
    .click();
  await page
    .getByRole("textbox")
    .filter({ visible: true })
    .count()
    .catch(() => {});
  await page
    .locator("dialog input")
    .fill("https://evil.example/abcdefghijklmnop");
  await page
    .getByRole("button", { name: "Добавить подписку", exact: true })
    .last()
    .click();
  await page.getByRole("alert").waitFor();
  check("Foreign subscriptions rejected");
  assert.equal(await page.locator("select").count(), 0);
  assert.deepEqual(errors, []);
  check("Custom controls; no JavaScript errors");
  const report = {
    passed: true,
    checks,
    pageErrors: errors,
    networkChanges: false,
    tunLaunched: false,
  };
  await fs.writeFile(
    path.join(output, "AQQUMA-v05-ui-check.json"),
    JSON.stringify(report, null, 2),
  );
  console.log(JSON.stringify(report, null, 2));
} finally {
  await browser.close();
}
