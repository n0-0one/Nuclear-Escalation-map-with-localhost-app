// Uses the finished Windows app the way a person would and checks that it
// answers: sliders, sizes, mini map window and, with --uninstall, the
// "Delete everything" button. Runs in the build (see .github/workflows/ci.yml);
// needs the npm package playwright-core. The window has to be told to listen on
// port 9333, on a build machine by this registry value (Windows ignores the
// environment variable for programs run as administrator):
//
//   reg add HKLM\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments
//       /v * /t REG_SZ /d --remote-debugging-port=9333
//
//   node tools/try-windows-app.mjs <program.exe> <folder for screenshots> [--uninstall]

import { execFileSync, spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { basename, join } from "node:path";
import { createRequire } from "node:module";

const { chromium } = createRequire(join(process.cwd(), "package.json"))("playwright-core");
const [exe, out, ...flags] = process.argv.slice(2);
const PORT = 9333;
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const check = (ok, what) => {
  if (!ok) throw new Error(what);
  console.log(`ok  ${what}`);
};
async function until(what, seconds, test) {
  const end = Date.now() + seconds * 1000;
  for (;;) {
    const value = await Promise.resolve().then(test).catch(() => null);
    if (value) return value;
    if (Date.now() > end) throw new Error(`Waited ${seconds} s in vain: ${what}`);
    await sleep(250);
  }
}

mkdirSync(out, { recursive: true });
const app = spawn(exe, [], {
  env: { ...process.env, NTL_DEMO: "northern_islands" },
  stdio: "ignore",
});
let exited = null;
app.on("exit", (code) => (exited = code ?? "signal"));

try {
  const browser = await until("the app's window", 60, () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  const pages = () => browser.contexts().flatMap((c) => c.pages());
  const main = await until("the main window", 30, () => pages().find((p) => !p.url().includes("overlay")));
  const errors = [];
  main.on("pageerror", (e) => errors.push(String(e)));
  await main.locator(".map-ground, canvas").first().waitFor();
  await main.getByText("Demo", { exact: true }).first().waitFor({ timeout: 30000 });
  await sleep(6000);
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
  check(errors.length === 0, `no errors in the window ${errors.join("; ")}`);

  if (flags.includes("--uninstall")) {
    await main.getByRole("button", { name: "Uninstall…" }).click();
    await main.locator(".removal li").first().waitFor({ timeout: 20000 });
    await sleep(600);
    await main.screenshot({ path: join(out, `uninstall-${basename(exe, ".exe")}.png`) });
    console.log((await main.locator(".removal li").allInnerTexts()).map((t) => `    ${t.replace(/\s+/g, " ")}`).join("\n"));
    await main.getByRole("button", { name: "Delete everything" }).click().catch(() => {});
    await until("the app to close", 30, () => exited !== null);
    check(true, "the app closed by itself");
  } else {
    app.kill();
  }
  process.exit(0);
} catch (error) {
  console.error(error);
  console.error(`The app ${exited === null ? "is running" : `closed with code ${exited}`}.`);
  try {
    const list = "Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'nuclear|webview2' } | ForEach-Object { $_.ProcessId.ToString() + ' ' + $_.CommandLine }";
    console.error(execFileSync("powershell", ["-NoProfile", "-Command", list], { encoding: "utf8" }).split("\n").map((l) => l.slice(0, 900)).join("\n"));
    console.error(await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).text());
  } catch (more) {
    console.error(String(more));
  }
  app.kill();
  process.exit(1);
}
