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
  + (entry.manual ? ` **Version ${entry.manual} or older** looks for updates at the project's old address: this one time, download \`Nuclear-Thunder-Live-Setup.exe\` below and run it. Your settings are kept.` : "");
lines.push("---", "", update, "", "**New here?** Download `Nuclear-Thunder-Live-Setup.exe` below, or the portable ZIP.");
console.log(lines.join("\n"));
