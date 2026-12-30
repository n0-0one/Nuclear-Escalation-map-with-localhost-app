// Prints a release's notes from the changelog the app itself shows.
import { readFileSync } from "node:fs";

const wanted = (process.argv[2] ?? "").replace(/^v/, "");
const log = JSON.parse(readFileSync(new URL("../ui/src/changelog.json", import.meta.url), "utf8"));
const entry = log.find((e) => e.version === wanted) ?? log[0];
const lines = [];
for (const section of entry.sections) {
  lines.push(`### ${section.title}`, "", ...section.items.map((item) => `- ${item}`), "");
}
const update = entry.manual
  ? "**Already have the app?** This one time, download `Nuclear-Thunder-Live-Setup.exe` below and run it: older versions look for updates at the project's old address. Your settings are kept, and later updates install themselves again."
  : "**Already have the app?** Press the blue *Update* button at the top: it restarts with the new version by itself.";
lines.push("---", "", update, "", "**New here?** Download `Nuclear-Thunder-Live-Setup.exe` below, or the portable ZIP.");
console.log(lines.join("\n"));
