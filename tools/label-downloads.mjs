// Gives the files of a release names that say who they are for. The file names
// themselves stay as they are: every installed app looks for exactly those.
//
//   TAG=v4.0.0 GH_TOKEN=… node tools/label-downloads.mjs

const LABELS = {
  "Nuclear-Thunder-Live-Setup.exe": "Windows 10 and 11 · Installer (recommended)",
  "Nuclear-Thunder-Live-Portable.zip": "Windows 10 and 11 · Portable, nothing is installed (ZIP)",
  "Nuclear-Thunder-Live-Linux.AppImage": "Linux · One file for all distributions from 2022 on (AppImage)",
  "Nuclear-Thunder-Live-Linux.deb": "Linux · Ubuntu, Debian and Mint (deb package)",
  "SHA256SUMS.txt": "Checksums of all files (SHA-256)",
};
const repository = process.env.GITHUB_REPOSITORY ?? "n0-0one/Nuclear-Escalation-map-with-localhost-app";
const ask = async (path, options = {}) => {
  const response = await fetch(`https://api.github.com/repos/${repository}/${path}`, {
    ...options,
    headers: { Authorization: `Bearer ${process.env.GH_TOKEN}`, Accept: "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28" },
  });
  if (!response.ok) throw new Error(`${path}: ${response.status} ${await response.text()}`);
  return response.json();
};
const release = await ask(`releases/tags/${process.env.TAG}`);
for (const asset of release.assets) {
  const label = LABELS[asset.name];
  if (!label) throw new Error(`No label for ${asset.name}: say what it is for`);
  await ask(`releases/assets/${asset.id}`, { method: "PATCH", body: JSON.stringify({ name: asset.name, label }) });
  console.log(`${asset.name} → ${label}`);
}
