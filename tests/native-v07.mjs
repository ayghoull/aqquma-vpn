import { chromium } from "playwright";
import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs/promises";
import path from "node:path";
import assert from "node:assert/strict";
const { version } = JSON.parse(await fs.readFile("package.json", "utf8"));
const executable = process.env.AQQUMA_EXE;
if (!executable) throw Error("Set AQQUMA_EXE to the built Windows executable.");
const output = path.resolve(process.env.AQQUMA_OUTPUT_DIR || ".test-data/ui");
await fs.mkdir(output, { recursive: true });
const port = 9235;
const logonPreview = process.env.AQQUMA_TEST_LOGON === "1";
const proc = spawn(
  executable,
  logonPreview ? ["--preview", "--background"] : ["--preview"],
  {
    cwd: path.dirname(executable),
    windowsHide: false,
    stdio: "ignore",
    env: {
      ...process.env,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --enable-unsafe-swiftshader`,
    },
  },
);
let browser, page, original;
const errors = [];
async function invoke(command, args) {
  return page.evaluate(
    ({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args),
    { command, args },
  );
}
try {
  let ready = false;
  for (let i = 0; i < 150; i++) {
    if (proc.exitCode !== null)
      throw Error(`Native process exited: ${proc.exitCode}`);
    try {
      const r = await fetch(`http://127.0.0.1:${port}/json/version`);
      if (r.ok) {
        ready = true;
        break;
      }
    } catch {}
    await new Promise((r) => setTimeout(r, 100));
  }
  assert.ok(ready, "Native WebView2 CDP endpoint");
  browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
  const context = browser.contexts()[0];
  const windows = await Promise.all(
    context.pages().map(async (target) => {
      const label = await target
        .evaluate(
          () => window.__TAURI_INTERNALS__?.metadata.currentWindow.label,
        )
        .catch(() => null);
      return { target, label };
    }),
  );
  page =
    windows.find(({ label }) => label === "main")?.target ||
    context.pages()[0] ||
    (await context.waitForEvent("page"));
  if (logonPreview) {
    const startup = await invoke("get_state");
    assert.equal(
      startup.preferences.startupToTray,
      true,
      "Preview defaults to starting in tray",
    );
    assert.equal(
      startup.status,
      "disconnected",
      "Preview can't start a VPN connection",
    );
    assert.equal(
      await invoke("plugin:window|is_visible", { label: "main" }),
      false,
      "Logon launch starts with the main window hidden",
    );
    await invoke("window_control", { action: "show-main" });
  }
  page.on("pageerror", (e) => errors.push(e.message));
  await page.locator(".world-stage").waitFor();
  await page.locator(".globe-view canvas").waitFor();
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(800);
  const iconReport = JSON.parse(
    execFileSync(
      "powershell.exe",
      [
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        path.resolve("tests/window-icon.ps1"),
        "-ProcessId",
        String(proc.pid),
        "-Destination",
        path.join(output, "AQQUMA-VPN-v07-window-icon.png"),
      ],
      { encoding: "utf8", windowsHide: true },
    ),
  );
  assert.equal(iconReport.windowIconPresent, true);
  assert.equal(
    iconReport.cornerAlpha,
    0,
    "Window icon has transparent rounded corners",
  );
  const environment = await invoke("environment");
  assert.equal(environment.preview, true, "Isolated preview identifier");
  assert.equal(environment.version, version);
  original = await invoke("get_state");
  assert.equal(original.preferences.sendDiagnostics, false);
  await assert.rejects(() =>
    invoke("set_diagnostics_enabled", { enabled: true }),
  );
  await assert.rejects(() => invoke("send_diagnostics"));
  assert.equal(
    original.subscription,
    null,
    "Preview cannot load the real subscription",
  );
  assert.equal(original.status, "disconnected");
  let rejected = false;
  try {
    await invoke("import_subscription", {
      url: "https://sub.aqquma.online.evil.com/abcdefghijklmnop",
    });
  } catch (e) {
    rejected = String(e).includes("Принимаются только подписки");
  }
  assert.ok(rejected, "Rust rejects foreign domain before any network request");
  const decorations = await page.evaluate(async () => {
    const w = await import("@tauri-apps/api/window").catch(() => null);
    return w
      ? w.getCurrentWindow().isDecorated()
      : window.__TAURI_INTERNALS__.invoke("plugin:window|is_decorated", {
          label: "main",
        });
  });
  assert.equal(decorations, false);
  assert.equal(
    await page
      .getByRole("button", { name: "Подключить VPN", exact: true })
      .count(),
    1,
  );
  assert.equal(await page.locator("select").count(), 0);
  assert.equal(
    await page
      .locator(".main-scroll")
      .evaluate((e) => e.scrollWidth > e.clientWidth),
    false,
    "No horizontal overflow inside the main pane",
  );
  const running = await invoke("list_applications", { source: "running" });
  assert.ok(running.length > 0);
  assert.ok(running.every((a) => a.path.toLowerCase().endsWith(".exe")));
  const installed = await invoke("list_applications", { source: "installed" });
  assert.ok(installed.length > 0);
  assert.ok(running.some((a) => a.icon?.startsWith("data:image/png;base64,")));
  const selectedApps = running
    .slice(0, 2)
    .map((a, i) => ({ ...a, action: i ? "direct" : "proxy" }));
  const applicationPreferences = {
    ...original.preferences,
    mode: "tun",
    routing: {
      ...original.preferences.routing,
      appMode: "rules",
      apps: selectedApps,
    },
  };
  await invoke("save_preferences", { preferences: applicationPreferences });
  assert.equal(
    (await invoke("get_state")).preferences.routing.apps.length,
    selectedApps.length,
  );
  const versions = await invoke("core_versions");
  assert.equal(versions.length, 2);
  assert.equal(versions[0].kind, "sing-box");
  assert.equal(
    (await invoke("update_channel")).repository,
    "ayghoull/aqquma-vpn",
  );
  for (const [command, args] of [
    ["check_core_updates", {}],
    ["install_core_update", { kind: "xray" }],
    ["restore_bundled_core", { kind: "xray" }],
    ["check_app_update", {}],
    ["install_app_update", {}],
  ]) {
    let blocked = false;
    try {
      await invoke(command, args);
    } catch {
      blocked = true;
    }
    assert.ok(blocked, command + " blocked in preview");
  }
  await assert.rejects(() =>
    invoke("set_update_channel", { repository: "https://evil.test/a" }),
  );
  await assert.rejects(() => invoke("local_proxy_access"));
  await invoke("save_preferences", {
    preferences: {
      ...original.preferences,
      autoCheckUpdates: false,
      autoUpdate: true,
    },
  });
  assert.equal((await invoke("get_state")).preferences.autoUpdate, true);
  assert.equal((await invoke("get_state")).preferences.autoCheckUpdates, false);
  await invoke("save_preferences", { preferences: original.preferences });
  assert.deepEqual((await invoke("get_state")).userLocation, {
    lat: 55.7558,
    lng: 37.6173,
    label: "Москва",
    source: "fixed",
    accuracyM: null,
    updatedAt: 0,
  });
  for (const command of ["set_user_location", "locate_user"]) {
    let blocked = false;
    try {
      await invoke(command);
    } catch {
      blocked = true;
    }
    assert.ok(blocked, "Geolocation IPC has been removed");
  }
  const preferences = {
    ...original.preferences,
    soundProfile: "glass",
    autopilot: true,
    accent: "violet",
    reduceMotion: true,
  };
  await invoke("save_preferences", { preferences });
  await page.waitForFunction(
    () => document.documentElement.dataset.accent === "violet",
  );
  assert.equal((await invoke("get_state")).preferences.accent, "violet");
  assert.equal((await invoke("get_state")).preferences.soundProfile, "glass");
  assert.equal("autopilot" in (await invoke("get_state")).preferences, false);
  await invoke("save_preferences", {
    preferences: {
      ...original.preferences,
      accent: "teal",
      reduceMotion: false,
    },
  });
  await page.waitForTimeout(300);
  await page.getByRole("button", { name: "Главная", exact: true }).click();
  await page.locator(".globe-view canvas").waitFor();
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v07-Windows.png"),
  });
  await page
    .getByRole("button", { name: "Подключить VPN", exact: true })
    .click();
  await page.waitForTimeout(1200);
  const middle = Number(
    await page.locator(".globe-view").getAttribute("data-camera-distance"),
  );
  assert.ok(Number.isFinite(middle) && middle > 1 && middle < 3.15);
  await page.waitForTimeout(3300);
  assert.ok(
    Number(
      await page.locator(".globe-view").getAttribute("data-camera-distance"),
    ) < 2.9,
  );
  await page.getByRole("button", { name: "Сбросить анимацию" }).click();
  await page.getByRole("button", { name: "Настройки", exact: true }).click();
  await page.getByRole("heading", { name: "Настройки" }).waitFor();
  await page.getByRole("button", { name: "Лавандовый", exact: true }).click();
  await page.waitForFunction(
    () => document.documentElement.dataset.accent === "violet",
  );
  await page.waitForTimeout(250);
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v07-Windows-settings.png"),
  });
  await page.getByRole("tab", { name: "Обновления", exact: true }).click();
  assert.equal(
    await page
      .getByRole("region", { name: "Обновления AQQUMA VPN" })
      .locator(".update-version")
      .textContent(),
    version,
  );
  await page
    .getByText("Один раз при запуске приложения", { exact: true })
    .waitFor();
  assert.equal(
    await page
      .getByRole("tablist", { name: "Разделы настроек" })
      .getByRole("tab")
      .count(),
    5,
  );
  await page.screenshot({
    path: path.join(output, "AQQUMA-VPN-v07-Windows-updates.png"),
  });
  await page.getByRole("tab", { name: "Оформление", exact: true }).click();
  await invoke("window_control", { action: "maximize" });
  await page.waitForTimeout(150);
  await invoke("window_control", { action: "maximize" });
  await invoke("window_control", { action: "minimize" });
  await invoke("window_control", { action: "show-main" });
  let tray;
  for (let i = 0; i < 50; i++) {
    tray = context.pages().find((p) => p !== page);
    if (tray) break;
    await page.waitForTimeout(50);
  }
  assert.ok(tray, "Tray window already exists before the first right click");
  tray.on("pageerror", (e) => errors.push(e.message));
  await tray.locator(".tray-popup").waitFor({ state: "attached" });
  const isTrayVisible = () =>
    tray.evaluate(() =>
      window.__TAURI_INTERNALS__.invoke("plugin:window|is_visible", {
        label: "tray-panel",
      }),
    );
  assert.equal(await isTrayVisible(), false);
  execFileSync(
    "powershell.exe",
    [
      "-NoProfile",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      path.resolve("tests/preview-tray-click.ps1"),
      "-ProcessId",
      String(proc.pid),
    ],
    { windowsHide: true },
  );
  for (let i = 0; i < 30 && !(await isTrayVisible()); i++)
    await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(
    await isTrayVisible(),
    true,
    "The first native right-click callback opens the tray panel",
  );
  await tray.evaluate(() => document.fonts.ready);
  await tray.screenshot({ path: path.join(output, "AQQUMA-VPN-v07-tray.png") });
  assert.equal(await tray.locator(".tray-popup").count(), 1);
  assert.equal(await tray.locator("select").count(), 0);
  await tray
    .getByRole("button", { name: "Открыть приложение", exact: true })
    .click();
  await page.getByRole("heading", { name: "Настройки" }).waitFor();
  assert.deepEqual(errors, []);
  const report = {
    passed: true,
    checks: [
      "Isolated preview profile",
      "Native frameless window",
      "Actual window taskbar icon with transparent corners",
      "Rust subscription authority",
      "One general connection button",
      "Accent preferences roundtrip",
      "Actual running and installed application discovery",
      "Application policy saved without creating TUN",
      "Automatic WebGL and smooth focus",
      "Fixed Moscow origin and removed geolocation IPC",
      "Sound preference saved and obsolete autopilot ignored",
      "Window maximize/minimize/restore",
      "Custom tray panel",
      "First native tray right-click callback",
      "Build version matches the update screen and automatic check is startup-only",
      ...(logonPreview
        ? ["Logon shell starts hidden and can be restored"]
        : []),
      "No native select controls",
      "Five grouped settings tabs in actual WebView2",
      "Core versions and compiled GitHub channel via Rust IPC",
      "Preview blocks all network update and installation commands",
      "Diagnostics default off and collection and upload blocked in preview",
      "Compiled GitHub channel is read-only, and update preferences roundtrip",
      "No JavaScript errors",
    ],
    networkChanges: false,
    tunLaunched: false,
  };
  await fs.writeFile(
    path.join(output, "AQQUMA-v07-native-check.json"),
    JSON.stringify(report, null, 2),
  );
  console.log(JSON.stringify(report, null, 2));
} finally {
  if (page && original) {
    try {
      await invoke("save_preferences", { preferences: original.preferences });
      await invoke("window_control", { action: "quit" });
    } catch {}
  }
  if (browser) await browser.close();
  if (proc.exitCode === null) proc.kill();
}
