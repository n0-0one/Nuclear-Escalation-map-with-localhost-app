// Prints a release's notes from the changelog the app itself shows.
import { readFileSync } from "node:fs";

const wanted = (process.argv[2] ?? "").replace(/^v/, "");
const log = JSON.parse(readFileSync(new URL("../ui/src/changelog.json", import.meta.url), "utf8"));
const entry = log.find((e) => e.version === wanted) ?? log[0];
const lines = [];
for (const section of entry.sections) {
  lines.push(`### ${section.title}`, "", ...section.items.map((item) => `- ${item}`), "");
}
// "manual": the newest version that cannot find this release by itself
const update = "**Already have the app?** Press the blue *Update* button at the top: it restarts with the new version by itself."
  + (entry.manual ? ` **Version ${entry.manual} or older** looks for updates at the project's old address: this one time, download the Windows installer below and run it. Your settings are kept.` : "");
const site = "https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/blob/main/docs/guide.md#in-the-browser";
/** A file's name that downloads it. */
const file = (name) => `[${name}](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/releases/download/v${entry.version}/${name})`;
const files = [
  "## Which file do I need?", "", "Click its name to download it.", "",
  "| You have | Take this |", "|---|---|",
  `| **Windows 10 or 11** | ${file("Nuclear-Thunder-Live-Setup.exe")} |`,
  `| Windows, without installing anything | ${file("Nuclear-Thunder-Live-Portable.zip")} |`,
  `| **Linux or Steam Deck** | ${file("Nuclear-Thunder-Live-Linux.AppImage")} |`,
  `| Ubuntu, Debian or Mint, as a package | ${file("Nuclear-Thunder-Live-Linux.deb")} |`,
  "| **iPhone, iPad or Android** | nothing: start the app on your PC, click the phone at the top right and scan the code |",
  `| Only a browser | nothing: open the [browser version](${site}) on the PC that runs the game |`, "",
  update, "",
];
console.log([...files, "## What is new", "", ...lines].join("\n").trimEnd());
