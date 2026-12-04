import { chromium } from "playwright";
import fs from "node:fs/promises";
import path from "node:path";
import assert from "node:assert/strict";
const out = path.resolve(process.env.AQQUMA_OUTPUT_DIR || ".test-data/ui");
await fs.mkdir(out, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ["--enable-unsafe-swiftshader"],
});
const page = await browser.newPage({ viewport: { width: 1400, height: 940 } }),
  checks = [],
  errors = [];
page.on("pageerror", (e) => errors.push(e.message));
await page.route("**/src/lib/api.ts*", async (route) => {
  const response = await route.fetch();
  const body = await response.text();
  await route.fulfill({
    response,
    body:
      body +
      `\nfor(let i=0;i<demoServers.length;i++){const s=demoServers[i];s.ping=[80,81,400,null,null][i];s.pingQuality=['good','good','bad','',''][i];s.latencyKind='tcp';s.pingJitter=10;s.pingFailures=0;}demoServers[0].exitCheck={checkedAt:1,delayMs:247};demoServers[2].exitCheck={checkedAt:1,delayMs:null};\n`,
  });
});
try {
  await page.goto("http://127.0.0.1:1420/?demo=1");
  await page.locator(".globe-view canvas").waitFor();
  await page.evaluate(() => document.fonts.ready);
  await page.getByRole("textbox", { name: "Поиск серверов" }).fill(" ");
  await page.getByRole("textbox", { name: "Поиск серверов" }).fill("");
  for (const width of [1400, 1120]) {
    await page.setViewportSize({ width, height: 940 });
    await page.waitForTimeout(150);
    const rows = await page.locator(".server-main").evaluateAll((elements) =>
      elements.map((e) => {
        const country = e.querySelector("strong").getBoundingClientRect(),
          city = e.querySelector(".server-city").getBoundingClientRect(),
          protocol = e
            .querySelector(".server-protocol")
            .getBoundingClientRect();
        const style = getComputedStyle(e.querySelector(".server-protocol"));
        return {
          countryBottom: country.bottom,
          aligned:
            Math.abs(
              country.y + country.height / 2 - (city.y + city.height / 2),
            ) < 5,
          cityBottom: city.bottom,
          protocolY: protocol.y,
          height: protocol.height,
          lineHeight: parseFloat(style.lineHeight),
          rowHeight: e.getBoundingClientRect().height,
          nowrap: style.whiteSpace,
          overflow: e.scrollWidth > e.clientWidth,
        };
      }),
    );
    assert.ok(rows.length >= 5);
    assert.ok(
      rows.every(
        (r) =>
          r.aligned &&
          r.countryBottom <= r.protocolY + 2 &&
          r.cityBottom <= r.protocolY + 1 &&
          r.rowHeight <= 63 &&
          r.height < r.lineHeight + 2 &&
          r.nowrap === "nowrap" &&
          !r.overflow,
      ),
    );
  }
  checks.push(
    "Compact rows with country and city together and a single-line protocol below",
  );
  await page.setViewportSize({ width: 1400, height: 940 });
  assert.equal(await page.locator(".ping-good").count(), 1);
  assert.equal(await page.locator(".ping-medium").count(), 1);
  assert.equal(await page.locator(".ping-bad").count(), 1);
  const colors = await Promise.all(
    ["good", "medium", "bad"].map((k) =>
      page.locator(`.ping-${k}`).evaluate((e) => getComputedStyle(e).color),
    ),
  );
  assert.equal(new Set(colors).size, 3);
  assert.match(
    await page.locator(".ping-good").getAttribute("title"),
    /TCP до узла напрямую · 80 мс.*Стабильный/,
  );
  assert.match(
    await page.locator(".ping-medium").getAttribute("title"),
    /TCP до узла напрямую · 81 мс/,
  );
  checks.push("Green yellow red latency levels with TCP tooltip");
  assert.equal(
    await page.locator(".server-exit.reachable").innerText(),
    "247 мс",
  );
  assert.equal(
    await page.locator(".server-exit.unavailable").innerText(),
    "n/a",
  );
  const first = page.locator(".server-row").first();
  await first.getByRole("button", { name: /^Действия/ }).click();
  assert.ok(
    await first.getByRole("button", { name: "Проверить сервер" }).isVisible(),
  );
  await first.getByRole("button", { name: "В избранное", exact: true }).click();
  const favorites = page.getByRole("button", { name: "Только избранные" });
  await favorites.click();
  assert.equal(await page.locator(".server-row").count(), 1);
  assert.ok(await page.locator(".server-favorite").isVisible());
  await favorites.click();
  checks.push(
    "TCP and HTTPS displayed independently, plus a server action menu and favorites",
  );
  await page.screenshot({ path: path.join(out, "AQQUMA-VPN-v06-home.png") });
  await page.getByRole("button", { name: "Настройки", exact: true }).click();
  const tabs = page.getByRole("tablist", { name: "Разделы настроек" });
  await tabs.waitFor();
  assert.equal(await tabs.getAttribute("aria-orientation"), "vertical");
  const menuBox = await tabs.boundingBox(),
    panelBox = await page.getByRole("tabpanel").boundingBox();
  assert.ok(menuBox.x + menuBox.width < panelBox.x);
  assert.equal(await tabs.getByRole("tab").count(), 5);
  for (const [name, heading] of [
    ["Оформление", "Цветовой акцент"],
    ["Подключение", "Системный режим"],
    ["Звуки", "Подключение и отключение"],
    ["Приложение", "Сворачивать в трей"],
  ]) {
    await tabs.getByRole("tab", { name, exact: true }).click();
    assert.equal(
      await tabs
        .getByRole("tab", { name, exact: true })
        .getAttribute("aria-selected"),
      "true",
    );
    assert.ok(
      await page
        .getByRole("tabpanel")
        .getByText(heading, { exact: true })
        .isVisible(),
    );
    assert.ok(
      await page
        .getByRole("tabpanel")
        .evaluate((e) => e.scrollWidth <= e.clientWidth),
    );
  }
  await tabs.getByRole("tab", { name: "Приложение", exact: true }).focus();
  await page.keyboard.press("ArrowRight");
  assert.equal(
    await tabs
      .getByRole("tab", { name: "Обновления", exact: true })
      .getAttribute("aria-selected"),
    "true",
  );
  checks.push(
    "Five settings tabs group options and support keyboard navigation",
  );
  await page.getByRole("tab", { name: "Обновления", exact: true }).click();
  const cores = page.getByRole("region", { name: "Обновления ядер" }),
    app = page.getByRole("region", { name: "Обновления AQQUMA VPN" });
  await cores.scrollIntoViewIfNeeded();
  assert.equal(
    await cores.getByRole("button", { name: "Обновить", exact: true }).count(),
    2,
  );
  assert.ok(await cores.getByText("sing-box", { exact: false }).isVisible());
  assert.ok(await cores.getByText("Xray-core", { exact: false }).isVisible());
  assert.ok(
    await cores.getByRole("button", { name: "Проверить ядра" }).isDisabled(),
  );
  checks.push(
    "Separate sing-box and Xray update controls; browser cannot execute updates",
  );
  await app.scrollIntoViewIfNeeded();
  const auto = app.getByRole("switch", {
    name: "Устанавливать обновления автоматически",
  });
  assert.equal(await auto.getAttribute("aria-checked"), "false");
  await auto.click();
  assert.equal(await auto.getAttribute("aria-checked"), "true");
  await auto.click();
  const check = app.getByRole("switch", {
    name: "Проверять обновления автоматически",
  });
  assert.equal(await check.getAttribute("aria-checked"), "true");
  assert.equal(await app.getByRole("textbox").count(), 0);
  assert.equal(await app.getByText("ayghoull/aqquma-vpn").count(), 0);
  checks.push("Fixed release channel, auto-check and opt-in idle auto-install");
  await page.screenshot({ path: path.join(out, "AQQUMA-VPN-v06-updates.png") });
  assert.deepEqual(errors, []);
  checks.push("No JavaScript errors");
  const report = {
    passed: true,
    checks,
    tunLaunched: false,
    networkChanges: false,
  };
  await fs.writeFile(
    path.join(out, "AQQUMA-v06-feature-check.json"),
    JSON.stringify(report, null, 2),
  );
  console.log(JSON.stringify(report, null, 2));
} finally {
  await browser.close();
}
