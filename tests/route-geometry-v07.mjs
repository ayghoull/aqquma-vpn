import assert from "node:assert/strict";
import { realpathSync } from "node:fs";
import { test } from "node:test";
import { chromium } from "playwright";
import { Vector3 } from "three";
import { createServer } from "vite";

test("the raised Moscow arc is finite for short, coincident and antipodal endpoints", async () => {
  const { MOSCOW, point, RaisedRoute } =
    await import("../src/lib/route-geometry.ts");
  assert.deepEqual(MOSCOW, { lat: 55.7558, lng: 37.6173 });
  const from = point(MOSCOW.lat, MOSCOW.lng);
  for (const [lat, lng] of [
    [55.756, 37.618],
    [55.7558, 37.6173],
    [-55.7558, -142.3827],
    [-55.7557, -142.3826],
  ]) {
    const to = point(lat, lng);
    const route = new RaisedRoute(from, to);
    const samples = route.getPoints(128);
    assert.ok(samples.every((p) => p.toArray().every(Number.isFinite)));
    assert.ok(samples.every((p) => p.length() > 1));
    assert.ok(samples[0].clone().normalize().distanceTo(from) < 1e-8);
    assert.ok(samples.at(-1).clone().normalize().distanceTo(to) < 1e-8);
    assert.ok(
      samples.every((p, i) => i === 0 || p.distanceTo(samples[i - 1]) < 0.04),
    );
    if (from.distanceTo(to) > 0.01) {
      assert.ok(samples[64].length() > samples[0].length() + 0.045);
    }
  }
});

test("the route camera bows off the route plane and keeps distant endpoints in the safe frame", async () => {
  const { MOSCOW, point, RaisedRoute, fitRoute } =
    await import("../src/lib/route-geometry.ts");
  const from = point(MOSCOW.lat, MOSCOW.lng);
  for (const [lat, lng] of [
    [60.1699, 24.9384],
    [40.7128, -74.006],
    [35.6762, 139.65],
    [-33.8688, 151.2093],
    [-55.7558, -142.3827],
  ]) {
    const to = point(lat, lng);
    const route = new RaisedRoute(from, to);
    for (const aspect of [0.6, 1, 1.8]) {
      const { rotation, distance } = fitRoute(route, aspect, 40);
      assert.ok(Number.isFinite(distance) && distance > 1);
      const view = new Vector3(0, 0, 1).applyQuaternion(
        rotation.clone().invert(),
      );
      const offPlane =
        (Math.asin(Math.abs(view.dot(route.normal))) * 180) / Math.PI;
      assert.ok(offPlane >= 12 && offPlane <= 16);
      for (const p of route.getPoints(256)) {
        p.applyQuaternion(rotation);
        const depth = Math.tan(Math.PI / 9) * (distance - p.z);
        assert.ok(Math.abs(p.x / (aspect * depth)) < 0.82);
        assert.ok(p.y / depth > -0.45 && p.y / depth < 0.8);
      }
    }
  }
});

test("the globe retains its renderer and distinguishes phase changes, new sessions and unknown endpoints", async (t) => {
  const server = await createServer({
    cacheDir: ".test-data/globe-vite",
    server: {
      host: "127.0.0.1",
      port: 0,
      fs: { allow: [process.cwd(), realpathSync("node_modules")] },
    },
    plugins: [
      {
        name: "globe-route-probe",
        configureServer(vite) {
          vite.middlewares.use(
            "/__globe_route_probe",
            async (_request, response) => {
              const html = await vite.transformIndexHtml(
                "/__globe_route_probe",
                `
            <!doctype html><div id="root" class="world-stage" style="width: 750px; height: 660px"></div>
            <script type="module">
              import { createElement } from "react";
              import { createRoot } from "react-dom/client";
              import Globe from "/src/components/Globe.tsx";
              import "/src/styles.css";
              import "/src/comfort.css";
              import "/src/world.css";
              import "/src/updates.css";
              const root = createRoot(document.querySelector("#root"));
              const servers = [
                { id: "hel", name: "Helsinki", city: "Хельсинки", country: "FI", lat: 60.1699, lng: 24.9384 },
                { id: "ny", name: "New York", city: "Нью-Йорк", country: "??", lat: 40.7128, lng: -74.006 },
                { id: "nearanti", name: "Near antipode", city: "Near antipode", country: "??", lat: -55.6, lng: -141.8 },
                { id: "anti", name: "Antipode", city: "Antipode", country: "??", lat: -55.7558, lng: -142.3827 },
                { id: "auto", name: "Auto", city: "", country: "??", lat: 0, lng: 0, isAuto: true },
              ].map(server => ({ protocol: "vless", ping: null, latencyKind: "", load: null, ...server }));
              const props = { servers, selected: "hel", phase: "idle", accent: "#48cfb5", reduced: false };
              window.setGlobe = next => root.render(createElement(Globe, Object.assign(props, next)));
              window.setGlobe({});
              window.reorderServers = () => window.setGlobe({ servers: [...servers].reverse() });
            </script>
          `,
              );
              response.setHeader("Content-Type", "text/html");
              response.end(html);
            },
          );
        },
      },
    ],
  });
  t.after(() => server.close());
  await server.listen();
  const browser = await chromium.launch({
    headless: true,
    args: ["--enable-unsafe-swiftshader"],
  });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 720 } });
  page.setDefaultTimeout(5000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (message) => {
    if (message.type() === "error" && message.text().includes("THREE.WebGL")) {
      errors.push(message.text());
    }
  });
  await page.goto(
    new URL("__globe_route_probe", server.resolvedUrls.local[0]).href,
  );
  const globe = page.locator(".globe-view");
  await globe.locator("canvas").waitFor();
  await page.evaluate(() => {
    window.originalCanvas = document.querySelector(".globe-view canvas");
  });

  await t.test(
    "stationary Moscow origin and live canvas survive profile reorder",
    async () => {
      assert.equal(await globe.locator(".user-pin").textContent(), "Вы");
      await page.evaluate(() => window.reorderServers());
      await page.waitForTimeout(100);
      assert.ok(
        await page.evaluate(
          () =>
            window.originalCanvas ===
            document.querySelector(".globe-view canvas"),
        ),
      );
      assert.equal(await globe.locator("canvas").count(), 1);
    },
  );

  await t.test(
    "connecting to connected continues and same-profile reconnect starts from Moscow",
    async () => {
      const progress = async () =>
        Number(await globe.getAttribute("data-arc-progress"));
      await page.evaluate(() =>
        window.setGlobe({ phase: "connecting", sessionKey: 10 }),
      );
      await page.waitForFunction(
        () =>
          Number(document.querySelector(".globe-view").dataset.arcProgress) >
          0.3,
      );
      await page.evaluate(() => window.setGlobe({ phase: "connected" }));
      await page.waitForTimeout(120);
      assert.ok((await progress()) > 0.3);
      await page.waitForFunction(
        () =>
          document.querySelector(".globe-view").dataset.arcProgress === "1.000",
      );
      await page.evaluate(() => window.setGlobe({ phase: "connecting" }));
      await page.waitForFunction(
        () =>
          Number(document.querySelector(".globe-view").dataset.arcProgress) <
          0.2,
      );
      assert.ok((await progress()) < 0.2);
      await page.waitForFunction(
        () =>
          Number(document.querySelector(".globe-view").dataset.arcProgress) >
          0.3,
      );
      await page.evaluate(() => window.setGlobe({ sessionKey: 11 }));
      await page.waitForFunction(
        () =>
          Number(document.querySelector(".globe-view").dataset.arcProgress) <
          0.2,
      );
    },
  );

  await t.test(
    "disconnect fades the route before returning to idle",
    async () => {
      await page.evaluate(() =>
        window.setGlobe({ phase: "connected", reduced: false }),
      );
      await page.waitForFunction(
        () =>
          document.querySelector(".globe-view").dataset.arcProgress === "1.000",
      );
      await page.evaluate(() => window.setGlobe({ phase: "idle" }));
      await page.waitForTimeout(150);
      const opacity = Number(await globe.getAttribute("data-arc-opacity"));
      assert.ok(
        opacity > 0 && opacity < 1,
        "disconnect must fade rather than hide the route on its first frame",
      );
      await page.waitForFunction(
        () =>
          document.querySelector(".globe-view").dataset.arcDrawCount === "0",
      );
      await page.evaluate(() => window.setGlobe({ phase: "connected" }));
    },
  );

  await t.test(
    "reduced motion shows individual routes and all Auto routes immediately",
    async () => {
      await page.evaluate(() =>
        window.setGlobe({ selected: "ny", reduced: true }),
      );
      await globe.locator(".globe-pin").getByText("Нью-Йорк").waitFor();
      await page.waitForFunction(
        () =>
          document.querySelector(".globe-view").dataset.arcProgress === "1.000",
      );
      assert.ok(Number(await globe.getAttribute("data-arc-draw-count")) > 100);
      assert.equal(
        await globe
          .locator(".user-pin")
          .evaluate((element) => element.style.opacity),
        "1",
      );
      assert.equal(
        await globe
          .locator(".globe-pin")
          .evaluate((element) => element.style.opacity),
        "1",
      );
      await page.evaluate(() => window.setGlobe({ selected: "auto" }));
      await page.waitForFunction(
        () => document.querySelector(".globe-view").dataset.arcCount === "4",
      );
      assert.equal(await globe.getAttribute("data-arc-progress"), "1.000");
      assert.equal(
        await globe.locator(".globe-pin").evaluate((e) => e.style.opacity),
        "0",
      );
    },
  );

  await t.test(
    "raised markers above the limb retain their labels on distant routes",
    async () => {
      for (const selected of ["nearanti", "anti"]) {
        await page.evaluate(
          (selected) =>
            window.setGlobe({ selected, phase: "connected", reduced: true }),
          selected,
        );
        await page.waitForTimeout(120);
        assert.equal(
          await globe.locator(".user-pin").evaluate((e) => e.style.opacity),
          "1",
        );
        assert.equal(
          await globe.locator(".globe-pin").evaluate((e) => e.style.opacity),
          "1",
        );
      }
    },
  );
  assert.deepEqual(errors, []);
});
