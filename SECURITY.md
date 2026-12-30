# Security

## Reporting a problem

If the [Security tab](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/security) shows *Report a vulnerability*, please use that; only the maintainer can read it. Otherwise open an [issue](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/issues) that says you have found something, without the details, and you will be contacted. For everything that cannot harm anyone, a normal issue is fine.

Fixes go into a new release; the app offers it by itself. Only the newest version is supported.

## What the app can do

- **Reads** `http://127.0.0.1:8111`, the page War Thunder serves on the same computer.
- **Downloads** map data from `raw.githubusercontent.com` and new versions from `github.com`, over HTTPS only. A new version is only installed when it comes from a release of this repository's owner and matches the SHA-256 published with it. Map data is only used when every file matches the checksum in its list. The installer fetches Microsoft WebView2 from Microsoft if Windows does not have it yet.
- **Writes** only to its own folders (listed in the [user guide](docs/guide.md#folders)), its shortcuts and its entry in the list of installed apps.
- **Does not** run as administrator, open network ports, read or change the game's files or memory, or simulate keys and mouse clicks.
- Its window shows only files that come with the app; the content security policy blocks scripts and connections to anywhere else.

## Checking a download

Releases are built from the tagged source code by GitHub Actions and carry a signed statement about it:

```bash
gh attestation verify Nuclear-Thunder-Live-Setup.exe --repo n0-0one/Nuclear-Escalation-map-with-localhost-app
```

Without GitHub's command line tool, compare the file's checksum with `SHA256SUMS.txt` in the release:

```powershell
Get-FileHash Nuclear-Thunder-Live-Setup.exe
```
