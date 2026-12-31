// Uses the finished Windows app the way a person would and checks that it
// answers. Runs in the build (see .github/workflows/ci.yml); needs the npm
// package playwright-core. The window has to be told to listen on port 9333, on
// a build machine by this registry value (Windows ignores the environment
// variable for programs run as administrator):
//
//   reg add HKLM\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments
//       /v * /t REG_SZ /d --remote-debugging-port=9333
//
//   node tools/try-windows-app.mjs <program.exe> <folder for screenshots> [what to do]
//
//   --use         sliders, sizes and the mini map window
//   --uninstall   the "Delete everything" button
//   --recover     ends or freezes the processes that draw the window, one after the other
//   --update      presses Update in a copy that is made to believe it is an old one
//   --update-now  presses Update in a copy that really is an old one
//   --takeover <old.exe>  starts while the old version, on the same data, is still closing
//   --restarts <times>    opens and closes it again and again

import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const { chromium } = createRequire(join(process.cwd(), "package.json"))("playwright-core");
const [exe, out, ...flags] = process.argv.slice(2);
const PORT = 9333;
const HERE = dirname(fileURLToPath(import.meta.url));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const check = (ok, what) => {
  if (!ok) throw new Error(what);
  console.log(`ok  ${what}`);
};
async function until(what, seconds, test) {
  const end = Date.now() + seconds * 1000;
  let trouble = "";
  for (;;) {
    const value = await Promise.resolve().then(test).catch((error) => void (trouble = ` (${error})`));
    if (value) return value;
    if (Date.now() > end) throw new Error(`Waited ${seconds} s in vain: ${what}${trouble}`);
    await sleep(250);
  }
}
const powershell = (command) => execFileSync("pwsh", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();
const version = () => powershell(`(Get-Item -LiteralPath '${resolve(exe).replaceAll("'", "''")}').VersionInfo.ProductVersion`);
/** Processes of this very program, wherever they were started from. */
const running = () => JSON.parse(powershell(`ConvertTo-Json -Compress @(Get-Process | Where-Object { $_.Path -eq '${resolve(exe).replaceAll("'", "''")}' } | ForEach-Object { $_.Id })`));

mkdirSync(out, { recursive: true });
let app = null, exited = null, said = "";
function start(program, more = {}) {
  exited = null;
  const started = spawn(program, [], { env: { ...process.env, NTL_DEMO: "northern_islands", ...more }, stdio: ["ignore", "ignore", "pipe"] });
  started.stderr.on("data", (text) => (said += text)); // a crash says where it happened
  started.on("exit", (code) => app === started && (exited = code ?? "signal"));
  return started;
}

let browser = null;
/** The main window's page, once it shows the demo battle (or, without one, just the map). */
async function mainPage(seconds = 60, battle = true) {
  return until(`the app's window${battle ? " with its battle" : ""}`, seconds, async () => {
    if (!browser?.isConnected()) browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`, { timeout: 5000 });
    for (const page of browser.contexts().flatMap((c) => c.pages())) {
      if (page.url().includes("overlay")) continue;
      const alive = battle ? page.getByText("Demo", { exact: true }).first().isVisible() : page.locator(".capsule").first().isVisible();
      if (await Promise.race([alive, sleep(2000).then(() => false)])) return page;
    }
    // a page that came back may only be seen on a new connection
    await browser.close().catch(() => {});
    browser = null;
    return null;
  });
}

/** One command to a page or to the browser, over a connection of its own that a crash cannot spoil. */
async function tell(target, method, params = {}, answer = true) {
  const at = target ?? (await (await fetch(`http://127.0.0.1:${PORT}/json/version`)).json()).webSocketDebuggerUrl;
  const socket = new WebSocket(at);
  try {
    return await Promise.race([
      new Promise((done, failed) => {
        socket.onopen = () => (socket.send(JSON.stringify({ id: 1, method, params })), answer || setTimeout(done, 300));
        socket.onmessage = (event) => {
          const message = JSON.parse(event.data);
          if (message.id === 1) message.error && answer ? failed(new Error(message.error.message)) : done(message.result);
        };
        socket.onerror = () => (answer ? failed(new Error("no connection")) : done());
      }),
      sleep(4000).then(() => { throw new Error(`no answer to ${method}`); }),
    ]);
  } finally {
    socket.close();
  }
}
async function mainTarget() {
  const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
  return list.find((t) => t.type === "page" && !t.url.includes("overlay"))?.webSocketDebuggerUrl;
}
/** Asks the main window's page for something. */
async function ask(expression) {
  const { result } = await tell(await mainTarget(), "Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  return result.value;
}
let pictures = 0;
/** What is really on the screen. */
function look(name) {
  const file = resolve(out, `${String(++pictures).padStart(2, "0")}-${name}.png`);
  const seen = JSON.parse(powershell(`& '${join(HERE, "look-at-window.ps1")}' -Id ${app.pid} -Out '${file}'`));
  console.log(`    on the screen: ${JSON.stringify(seen)}`);
  return seen;
}

async function use(main) {
  const errors = [];
  main.on("pageerror", (e) => errors.push(String(e)));
  const pages = () => browser.contexts().flatMap((c) => c.pages());
  // a fresh copy shows no changelog, an updated one does
  await main.keyboard.press("Escape");
  if (await main.locator(".scrim").count()) await main.locator(".scrim").first().click({ position: { x: 4, y: 4 } });
  await main.screenshot({ path: join(out, "app.png") });

  // ---- a slider keeps what it was set to
  await main.getByTitle("Settings").click();
  const slider = main.locator("label.field", { hasText: "Blast radius to plan with" }).locator("input[type=range]");
  const box = await slider.boundingBox();
  await main.mouse.move(box.x + box.width * 0.2, box.y + box.height / 2);
  await main.mouse.down();
  for (let i = 0; i <= 20; i++) await main.mouse.move(box.x + box.width * (0.2 + i * 0.03), box.y + box.height / 2);
  await main.mouse.up();
  const set = await slider.inputValue();
  await sleep(1500);
  check((await slider.inputValue()) === set && Number(set) > 2500, `a slider keeps its place (${set} m)`);
  await main.screenshot({ path: join(out, "settings.png") });

  // ---- the whole app can be made bigger
  const before = await main.evaluate(() => devicePixelRatio);
  await main.getByRole("button", { name: "Bigger" }).first().click();
  await until("a bigger app", 5, async () => (await main.evaluate(() => devicePixelRatio)) > before);
  check(true, "the whole app can be made bigger");
  await main.getByRole("button", { name: "Smaller" }).first().click();
  await until("the old size", 5, async () => Math.abs((await main.evaluate(() => devicePixelRatio)) - before) < 0.01);

  // ---- the mini map opens and the app keeps answering
  await main.getByRole("button", { name: "Show", exact: true }).click();
  const mini = await until("the mini map window", 20, () => pages().find((p) => p.url().includes("overlay")));
  await sleep(2500);
  await mini.screenshot({ path: join(out, "mini-map.png") });
  // the battle's clock is drawn from what the engine sends: it only moves while both work
  const clock = () => main.locator(".cap-clock").innerText();
  const first = await clock();
  await until("the battle to go on after the mini map opened", 10, async () => (await clock()) !== first);
  check(true, "the app goes on after the mini map opened");
  await main.getByRole("button", { name: "Hide", exact: true }).click();
  await main.keyboard.press("Escape");
  await phone(main);
  await report(main);
  check(errors.length === 0, `no errors in the window ${errors.join("; ")}`);
}

/** Switches the page for phones on and comes in the way a phone does: over the network, with the code. */
async function phone(main) {
  await main.getByTitle("Show the map on your phone").click();
  if (await main.getByText("Connect a phone").count()) await main.getByText("Connect a phone").click();
  await main.locator(".qr").waitFor({ timeout: 45000 });
  await main.screenshot({ path: join(out, "phone.png") });
  const [address, code] = (await main.locator(".share u").allInnerTexts()).map((t) => t.trim());
  const page = await (await fetch(`http://${address}/phone`)).text();
  check(page.includes("apple-mobile-web-app"), `the page for phones is at ${address}`);
  check((await fetch(`http://${address}/api/lite`)).status === 401, "nobody gets in without the code");
  const { key } = await (await fetch(`http://${address}/api/pair`, { method: "POST", body: JSON.stringify({ code }) })).json();
  const battle = await (await fetch(`http://${address}/api/lite`, { headers: { "X-Key": key } })).json();
  check(battle.set.now.link === "battle" && battle.set.convoys, "with the code the battle is there");
  check((await fetch(`http://${address}/api/cmd`, { method: "POST", headers: { "X-Key": key }, body: JSON.stringify({ cmd: "reset_battle" }) })).status === 403, "a phone cannot change the app");
  const local = await fetch(`http://127.0.0.1:${address.split(":")[1]}/`);
  check(local.ok && (await local.text()).includes("Nuclear Thunder Live"), "the browser tab on this computer works too");
  const entry = powershell("(Get-NetFirewallRule -DisplayName 'Nuclear Thunder Live (phones in the home network)' | Get-NetFirewallAddressFilter).RemoteAddress");
  check(/LocalSubnet/i.test(entry), `Windows' firewall lets in the local network and nobody else (${entry})`);
  await until("the app to see the visitor", 10, async () => /Connected/.test(await main.locator(".people").innerText()));
  await main.keyboard.press("Escape");
}

/** Makes a problem report and looks into it. */
async function report(main) {
  await main.getByTitle("Settings").click();
  await main.getByRole("button", { name: "Report…" }).click();
  await main.locator(".report textarea").fill("Made by the build.");
  await main.getByRole("button", { name: "Make the report" }).click();
  await main.locator(".file").waitFor({ timeout: 20000 });
  await main.screenshot({ path: join(out, "report.png") });
  const [name, place] = (await main.locator(".file").innerText()).split("\n");
  const file = join(place.split(" · ")[0], name);
  check(existsSync(file), `the report is where it says: ${file}`);
  const inside = powershell(`Add-Type -A System.IO.Compression.FileSystem; $z=[IO.Compression.ZipFile]::OpenRead('${file}'); $r=[IO.StreamReader]::new($z.GetEntry('report.json').Open()).ReadToEnd(); $z.Dispose(); $r`);
  const told = JSON.parse(inside);
  check(told.what_happened === "Made by the build." && /Windows/.test(told.app.computer.os) && told.battle.battle.level, `it knows the system: ${told.app.computer.os}, ${told.app.webview}, ${told.page.graphics}`);
  powershell(`Remove-Item -LiteralPath '${file}'`);
  await main.keyboard.press("Escape");
}

async function uninstall(main) {
  if (!(await main.locator(".dialog").count())) await main.getByTitle("Settings").click();
  await main.getByRole("button", { name: "Uninstall…" }).click();
  await main.locator(".removal li").first().waitFor({ timeout: 20000 });
  await sleep(600);
  await main.screenshot({ path: join(out, `uninstall-${basename(exe, ".exe")}.png`) });
  const plan = (await main.locator(".removal li").allInnerTexts()).map((t) => `    ${t.replace(/\s+/g, " ")}`).join("\n");
  console.log(plan);
  if (flags.includes("--use")) check(/firewall/.test(plan), "the entry in the firewall is on the list");
  await main.getByRole("button", { name: "Delete everything" }).click().catch(() => {});
  await until("the app to close", 30, () => exited !== null);
  check(exited === 0, `the app closed by itself (code ${exited})`);
}

/** Everything that makes a window go black, white or stiff. The app has to bring it back alone. */
async function recover(main) {
  await main.getByTitle("Settings").click();
  await main.getByRole("button", { name: "Show", exact: true }).click(); // the mini map has to survive as well
  await main.keyboard.press("Escape");
  await sleep(4000);
  const whole = look("before");
  check(whole.colours > 200 && whole.windows.length === 2, "the map and the mini map are on the screen");
  const clock = () => ask(`document.querySelector(".cap-clock")?.innerText`);

  async function after(what, name, harm, seconds = 40) {
    console.log(`--- ${what}`);
    const start = Date.now();
    await harm();
    await sleep(2500);
    const first = await until("the page to show the battle again", seconds, clock);
    await until("the battle to go on", 15, async () => ((await clock()) ?? first) !== first);
    const took = ((Date.now() - start) / 1000).toFixed(0);
    await sleep(3500);
    const seen = look(name);
    check(exited === null, "the app itself kept running");
    check(seen.colours > whole.colours * 0.6, `the map is back on the screen ${took} s after: ${what} (${seen.colours} of ${whole.colours} colours)`);
    check(seen.mains === 1 && seen.windows.length === 2, "one window and one mini map, no more and no less");
    check(seen.place === whole.place, `in the same place (${seen.place})`);
  }

  await browser.close();
  browser = null;
  await after("the graphics process ends", "graphics", () => tell(null, "Browser.crashGpuProcess", {}, false));
  await after("the page crashes", "page", async () => tell(await mainTarget(), "Page.crash", {}, false));
  await after("the whole browser behind the window ends", "browser", () =>
    powershell(`Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.ParentProcessId -eq ${app.pid} -and $_.CommandLine -notmatch '--type=' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }`));
  await sleep(32000); // it has to work for a while before new trouble counts as new
  await after("the page freezes", "frozen", async () => {
    powershell(`(New-Object -ComObject WScript.Shell).AppActivate(${app.pid})`);
    await tell(await mainTarget(), "Runtime.evaluate", { expression: "for (;;);" }, false);
  }, 260);

  console.log("--- the page keeps crashing");
  const old = app.pid;
  await sleep(32000);
  for (let i = 0; i < 3 && exited === null; i++) {
    await tell(await until("the page", 40, mainTarget), "Page.crash", {}, false).catch(() => {});
    await sleep(5000);
  }
  await until("the app to start itself again", 30, () => exited !== null);
  const [now] = await until("the new copy", 30, () => {
    const ids = running().filter((id) => id !== old);
    return ids.length ? ids : null;
  });
  await until("its window with the battle", 60, clock);
  app = { pid: now, kill: () => powershell(`Stop-Process -Id ${now} -Force`) };
  await sleep(4000);
  check(look("restarted").colours > whole.colours * 0.6, "in the end the app started itself again, and the map is on the screen");
  console.log((await ask(`window.__TAURI_INTERNALS__.invoke("recent_problems")`)).map((line) => `    ${line}`).join("\n"));
}

/** Opens and closes the app the way a person does, sooner or later after it has opened. */
async function restarts(times) {
  for (let i = 1; i <= times; i++) {
    app = start(exe);
    await until("the window", 60, () => ask(`!!document.querySelector(".cap-clock")`));
    await sleep((i * 730) % 3100);
    powershell(`(Get-Process -Id ${app.pid}).CloseMainWindow()`);
    await until("the app to close", 20, () => exited !== null);
    if (exited !== 0) throw new Error(`Closing it for time ${i} ended with code ${exited} (0x${(exited >>> 0).toString(16)}).`);
  }
  check(true, `opened and closed ${times} times`);
}

/** The button in the app: download, check, install, restart. */
async function update(main) {
  const [old, before, start] = [app.pid, version(), Date.now()];
  const offer = main.locator(".update");
  await until("the Update button", 240, async () => {
    if (await offer.count()) return true;
    if (Date.now() - start > 20000) {
      // it may have been told to wait by GitHub: ask again the way a person would
      if (!(await main.locator(".dialog").count())) await main.getByTitle("Settings").click();
      await main.getByRole("button", { name: "Check now" }).click();
      await sleep(8000);
      console.log(`    Settings say: ${await main.locator(".hint.strong").innerText().catch(() => "nothing")}`);
      await main.keyboard.press("Escape");
      await sleep(15000);
    }
    return false;
  });
  await sleep(500);
  await main.screenshot({ path: join(out, "update-offered.png") });
  const latest = (await offer.innerText()).match(/[\d.]+/)[0];
  console.log(`    this is ${before}, the newest published version is ${latest}`);
  const banner = main.getByRole("button", { name: "Update now" });
  await ((await banner.count()) ? banner : offer).click();
  await sleep(700);
  await main.screenshot({ path: join(out, "update-running.png") }).catch(() => {});
  await until("the app to close for the update", 180, () => exited !== null);
  check(true, "the app downloaded the new version and made way for it");
  await until("the new version in place", 120, () => version() === latest);
  check(true, `version ${latest} is in place`);
  const [now] = await until("the new version to start by itself", 60, () => {
    const ids = running().filter((id) => id !== old);
    return ids.length ? ids : null;
  });
  browser = null;
  const page = await mainPage(60, false); // the installer starts it without our demo switch
  await sleep(2000);
  await page.screenshot({ path: join(out, "update-done.png") });
  check(true, "its window is open");
  powershell(`Stop-Process -Id ${now} -Force`);
}

try {
  if (flags.includes("--restarts")) {
    await restarts(Number(flags[flags.indexOf("--restarts") + 1]));
    process.exit(0);
  }
  const old = flags.includes("--takeover") && flags[flags.indexOf("--takeover") + 1];
  if (old) {
    check(existsSync(old), `the version before is there: ${old}`);
    app = start(old);
    await mainPage();
    // the way the portable copy updates itself: the new one starts, the old one closes a moment later
    const [before, closing] = [app, sleep(1200)];
    app = start(exe);
    await closing;
    before.kill();
    browser = null;
    await sleep(1500);
  } else {
    app = start(exe, flags.includes("--update") ? { NTL_PRETEND_VERSION: "1.0.0" } : {});
  }
  const main = await mainPage(90);
  const updating = flags.includes("--update") || flags.includes("--update-now");
  await sleep(updating ? 500 : 5000);
  if (old) check(look("takeover").colours > 200, "the new version opened its window while the old one was closing");
  if (flags.includes("--use")) await use(main);
  if (flags.includes("--recover")) await recover(main);
  if (updating) await update(main);
  if (flags.includes("--uninstall")) await uninstall(main);
  else app.kill();
  process.exit(0);
} catch (error) {
  console.error(error);
  console.error(`The app ${exited === null ? "is running" : `closed with code ${exited}`}.${said && ` It said: ${said}`}`);
  try {
    look("failed");
    const list = "Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'nuclear|webview2' } | ForEach-Object { $_.ProcessId.ToString() + ' ' + $_.CommandLine }";
    console.error(powershell(list).split("\n").map((l) => l.slice(0, 400)).join("\n"));
    const data = [join(process.env.APPDATA ?? "", "io.github.n0-0one.nuclear-thunder-live"), join(dirname(resolve(exe)), "user-data")].map((d) => join(d, "problems.log")).filter(existsSync);
    for (const file of data) console.error(file, "\n", powershell(`Get-Content -LiteralPath '${file}' -Tail 30`));
    console.error(await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).text());
  } catch (more) {
    console.error(String(more));
  }
  app?.kill();
  process.exit(1);
}
