import assert from "node:assert/strict";
import { createServer } from "vite";
import { chromium } from "playwright";
const server = await createServer({
  server: { host: "127.0.0.1", port: 0 },
  plugins: [
    {
      name: "session-hook-test",
      enforce: "pre",
      resolveId(source, importer) {
        if (
          source === "./api" &&
          importer?.replaceAll("\\", "/").endsWith("/src/lib/useVPN.ts")
        )
          return "\0session-api";
      },
      load(id) {
        if (id === "\0session-api")
          return `export const native=true;export const empty={status:'disconnected',preferences:{}};export const call=(command)=>window.testCall(command);export const subscribe=async()=>()=>{};`;
      },
      configureServer(vite) {
        vite.middlewares.use("/__session_test", async (_req, res) => {
          res.setHeader("Content-Type", "text/html");
          res.end(
            await vite.transformIndexHtml(
              "/__session_test",
              `<div id="root"></div><script type="module">
 import {createElement} from 'react';import {createRoot} from 'react-dom/client';import {useVPN} from '/src/lib/useVPN.ts';
 const state={status:'disconnected',preferences:{}};window.commands=[];window.testCall=command=>{window.commands.push(command);if(command==='get_state')return Promise.resolve(state);return new Promise(resolve=>{window[command+'Done']=()=>resolve(command==='connect_server'?{...state,status:'connected'}:state);});};
 function App(){const vpn=useVPN();window.run=vpn.run;return createElement('output',{'data-busy':String(vpn.operationBusy),'data-status':vpn.state.status},vpn.notice?.text||'');}createRoot(document.querySelector('#root')).render(createElement(App));
 </script>`,
            ),
          );
        });
      },
    },
  ],
});
let browser;
try {
  await server.listen();
  browser = await chromium.launch({ headless: true });
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(new URL("__session_test", server.resolvedUrls.local[0]).href);
  await page.waitForFunction(() => !!window.run);
  await page.evaluate(() => {
    void window.run("connect_server");
  });
  await page.waitForFunction(
    () => document.querySelector("output").dataset.busy === "true",
  );
  await page.evaluate(() => {
    void window.run("disconnect");
    void window.run("disconnect");
  });
  assert.equal(
    await page.evaluate(
      () => window.commands.filter((c) => c === "disconnect").length,
    ),
    1,
    "Cancel reaches IPC while connect is pending, without duplicate cancellation",
  );
  await page.evaluate(() => window.disconnectDone());
  assert.equal(
    await page.locator("output").getAttribute("data-busy"),
    "true",
    "An unfinished launch keeps the operation count busy",
  );
  await page.evaluate(() => window.connect_serverDone());
  await page.waitForFunction(
    () => document.querySelector("output").dataset.busy === "false",
  );
  assert.equal(
    await page.locator("output").getAttribute("data-status"),
    "disconnected",
  );
  assert.equal(await page.locator("output").textContent(), "");
  assert.deepEqual(errors, []);
  console.log(
    "PASS: in-flight connection cancellation, duplicate suppression and operation counting; no network or TUN.",
  );
} finally {
  await browser?.close();
  await server.close();
}
