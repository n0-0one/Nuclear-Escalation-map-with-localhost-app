//! Updates of the app itself.
//!
//! How every open copy learns of a new version: the address
//! `.../releases/latest/download/SHA256SUMS.txt` always leads to the newest
//! release, and GitHub answers with a redirect that names its version. The
//! question is tiny and does not count against GitHub's limit for programs, so
//! [`watch`] asks once a minute: publishing a release is the signal.
//!
//! Every download is checked against the SHA-256 in that SHA256SUMS.txt.
//!
//! * An installed copy runs the new installer in the background and closes so
//!   it can work: `/S` shows no window at all, `/UPDATE` keeps the shortcuts
//!   and the taskbar pin, `/R` starts the app again when done.
//! * A portable copy unpacks the new ZIP over its own folder and restarts.
//!   The running program is renamed to `.old` first (Windows allows that),
//!   the old `data` folder to `data.old`; both are removed on the next start.
//!   The `user-data` folder with settings and recordings is never touched.
//! * On Linux an AppImage puts the new one in its own place and starts it; a
//!   package is installed by the system's package manager, which asks for the
//!   password (see `linux.rs`).

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;
use crate::linux;
use tauri::Emitter;

const OWNER: &str = "n0-0one";
const REPO: &str = "Nuclear-Escalation-map-with-localhost-app";
const INSTALLER: &str = "Nuclear-Thunder-Live-Setup.exe";
const PORTABLE: &str = "Nuclear-Thunder-Live-Portable.zip";
const APP_IMAGE: &str = "Nuclear-Thunder-Live-Linux.AppImage";
const PACKAGE: &str = "Nuclear-Thunder-Live-Linux.deb";
const SUMS: &str = "SHA256SUMS.txt";
const MAX_INSTALLER: u64 = 300 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub portable: bool,
    /// The user already let the app install this version, but it is still the old one.
    pub stuck: bool,
}

/// How often [`watch`] asks for a new version.
const EVERY: Duration = Duration::from_secs(60);
/// How often it looks for new map data.
const EVERY_DATA: Duration = Duration::from_secs(20 * 60);

/// This copy's version. The build pretends to be an older one to try out updating.
fn current_version() -> String {
    std::env::var("NTL_PRETEND_VERSION")
        .ok()
        .filter(|v| version(v).is_some())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

fn version(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse::<u32>().ok());
    Some((
        parts.next()??,
        parts.next()??,
        parts.next().flatten().unwrap_or(0),
    ))
}

/// The NSIS installer leaves an uninstaller next to the program; a copy
/// unpacked from the portable ZIP has none. (Linux has other kinds of copies.)
pub fn is_portable() -> bool {
    if cfg!(target_os = "linux") {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    let Some(dir) = exe.parent() else { return true };
    !dir.join("uninstall.exe").exists()
}

fn trouble(error: ureq::Error) -> String {
    match error {
        ureq::Error::Status(404, _) => "This release is not complete yet. Try again in a few minutes.".into(),
        ureq::Error::Status(403 | 429, _) => "GitHub is limiting requests right now. Try again in a few minutes.".into(),
        ureq::Error::Status(code, _) => format!("GitHub answered with error {code}."),
        ureq::Error::Transport(_) => "Could not reach GitHub. Check your internet connection.".into(),
    }
}

/// Downloads a file; `progress` hears about every percent of it.
fn get(agent: &ureq::Agent, url: &str, limit: u64, progress: &dyn Fn(u8)) -> Result<Vec<u8>, String> {
    let response = agent.get(url).call().map_err(trouble)?;
    let size = response.header("Content-Length").and_then(|v| v.parse::<u64>().ok()).filter(|n| *n > 0);
    let mut reader = response.into_reader().take(limit + 1);
    let (mut body, mut part, mut told) = (Vec::new(), vec![0u8; 256 * 1024], 0);
    loop {
        let n = reader.read(&mut part).map_err(|e| format!("The download was interrupted ({e})."))?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&part[..n]);
        if let Some(size) = size {
            let percent = (body.len() as u64 * 100 / size).min(100) as u8;
            if percent > told {
                told = percent;
                progress(percent);
            }
        }
    }
    if body.len() as u64 > limit {
        return Err("The download was larger than allowed.".into());
    }
    if size.is_some_and(|size| size != body.len() as u64) {
        return Err("The download was cut off.".into());
    }
    Ok(body)
}

/// A shaky connection gets two more chances.
fn patiently<T>(mut work: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    for pause in [2, 6] {
        if let Ok(done) = work() {
            return Ok(done);
        }
        std::thread::sleep(Duration::from_secs(pause));
    }
    work()
}

/// One published version and where its files are.
#[derive(Debug, PartialEq)]
struct Release {
    tag: String,
    /// `https://github.com/<owner>/<repository>/releases/download/<tag>/`
    files: String,
}

/// Reads the version out of the address of one of this project's release files:
/// `https://github.com/<owner>/<repository>/releases/download/<tag>/<name>`.
/// The repository may be called differently by now, but the owner may not.
fn release_in(url: &str, name: &str) -> Option<Release> {
    let rest = url.strip_prefix(&format!("https://github.com/{OWNER}/"))?;
    let parts: Vec<&str> = rest.split('/').collect();
    let [repository, "releases", "download", tag, file] = parts[..] else {
        return None;
    };
    (file == name && !repository.is_empty() && repository != ".." && version(tag).is_some()).then(|| Release {
        tag: tag.to_string(),
        files: format!("https://github.com/{OWNER}/{repository}/releases/download/{tag}/"),
    })
}

/// Asks which version is the newest one.
fn newest() -> Result<Release, String> {
    // the answer is in the redirect itself, so it must not be followed
    let agent = crate::update::agent_with(0)?;
    let mut url = format!("https://github.com/{OWNER}/{REPO}/releases/latest/download/{SUMS}");
    for _ in 0..4 {
        let response = agent.get(&url).call().map_err(trouble)?;
        let next = response.header("Location").unwrap_or_default().to_string();
        if let Some(release) = release_in(&next, SUMS) {
            return Ok(release);
        }
        // renamed since: GitHub first says where the project is now
        if !next.starts_with(&format!("https://github.com/{OWNER}/")) {
            break;
        }
        url = next;
    }
    Err("GitHub's answer could not be read.".into())
}

pub fn check(data_root: &Path) -> Result<Check, String> {
    let release = newest()?;
    let current = current_version();
    let newer = version(&release.tag) > version(&current);
    let latest = release.tag.trim_start_matches('v').to_string();
    Ok(Check {
        stuck: newer && std::fs::read_to_string(attempt_file(data_root)).is_ok_and(|tried| tried.trim() == latest),
        latest,
        current,
        newer,
        portable: is_portable(),
    })
}

/// Remembers which version the user let the app install.
fn attempt_file(data_root: &Path) -> PathBuf {
    data_root.join("update-attempt.txt")
}

/// Tells the interface about new versions and new map data for as long as the app runs.
pub fn watch(app: tauri::AppHandle, pack_dir: PathBuf, data_root: PathBuf) {
    std::thread::spawn(move || {
        let (mut pause, mut data_at) = (EVERY, None::<std::time::Instant>);
        std::thread::sleep(Duration::from_secs(3)); // the window first
        loop {
            match check(&data_root) {
                Ok(found) => {
                    pause = EVERY;
                    if found.newer {
                        let _ = app.emit("app-update", &found);
                    }
                }
                // no connection, or GitHub asks for a break
                Err(_) => pause = (pause * 2).min(Duration::from_secs(600)),
            }
            if data_at.map_or(true, |at| at.elapsed() > EVERY_DATA) {
                data_at = Some(std::time::Instant::now());
                if let Ok(crate::update::Outcome::Downloaded { game_version }) = crate::update::update(&pack_dir, &data_root) {
                    let _ = app.emit("data-updated", game_version);
                }
            }
            std::thread::sleep(pause);
        }
    });
}

/// Where the updater puts the installers it downloads.
pub fn download_dir() -> PathBuf {
    std::env::temp_dir().join("nuclear-thunder-live-update")
}

/// Opens a folder or a github.com page with the system's default handler.
pub fn open_path(target: &str) -> Result<(), String> {
    // Explorer cuts addresses with a question mark short; the shell itself does not.
    #[cfg(target_os = "windows")]
    if target.starts_with("http") {
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        // SAFETY: the address lives until the call returns; the result is only a number.
        let result = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL) };
        return if result.0 as usize > 32 { Ok(()) } else { Err("The browser could not be opened.".into()) };
    }
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer").arg(target).spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = linux::without_our_libraries(&mut std::process::Command::new("xdg-open")).arg(target).spawn();
    result
        .map(|_| ())
        .map_err(|e| format!("Could not open it ({e})."))
}

/// The page of the newest version, for when the app cannot install it itself.
pub fn open_release_page() -> Result<(), String> {
    open_path(&format!("https://github.com/{OWNER}/{REPO}/releases/latest"))
}

/// The form for problem reports on GitHub, filled in as far as an address can carry it.
pub fn open_report_form(title: &str, details: &str) -> Result<(), String> {
    let escape = |text: &str, most: usize| -> String {
        text.chars().take(most).collect::<String>().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
    };
    open_path(&format!("https://github.com/{OWNER}/{REPO}/issues/new?template=problem.yml&title={}&what={}", escape(title, 120), escape(details, 1200)))
}

/// Opens the folder of a file with the file selected, where the system can do that.
pub fn show_file(file: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        return std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", file.display())).spawn().map(|_| ()).map_err(|e| format!("Could not open the folder ({e})."));
    }
    #[cfg(not(target_os = "windows"))]
    open_path(&file.parent().unwrap_or(file).display().to_string())
}

/// Downloads one release file and checks it against SHA256SUMS.txt.
fn verified(agent: &ureq::Agent, sums: &str, name: &str, url: &str, progress: &dyn Fn(u8)) -> Result<Vec<u8>, String> {
    let expected = sums
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let hash = parts.next()?;
            let file = parts.next()?.trim_start_matches('*');
            (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
                .then(|| hash.to_ascii_lowercase())
        })
        .ok_or("The release does not list a checksum for this download.")?;
    let bytes = get(agent, url, MAX_INSTALLER, progress)?;
    let actual: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if actual != expected {
        return Err("The download did not match its checksum, so it was not used.".into());
    }
    Ok(bytes)
}

/// Removes what the last update left behind.
pub fn cleanup_previous(data_root: &Path) {
    let _ = std::fs::remove_dir_all(download_dir());
    let tried = std::fs::read_to_string(attempt_file(data_root)).unwrap_or_default();
    if version(&tried).is_some_and(|tried| Some(tried) <= version(&current_version())) {
        let _ = std::fs::remove_file(attempt_file(data_root)); // it worked
    }
    if cfg!(target_os = "linux") {
        linux::remove_old_copies();
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else { return };
    let _ = std::fs::remove_dir_all(dir.join("data.old"));
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().ends_with(".exe.old") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Unpacks the new portable ZIP over the folder this copy runs from.
fn update_portable(zip_bytes: Vec<u8>) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("Unknown program folder.")?.to_path_buf();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .map_err(|_| "The downloaded ZIP could not be opened.".to_string())?;

    // Everything in the ZIP sits under one top folder; files go into `dir`
    // without it. Nothing may land outside `dir` or inside `user-data`.
    let mut files: Vec<(usize, PathBuf)> = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(path) = entry.enclosed_name() else {
            return Err("The ZIP contains an unsafe file name.".into());
        };
        let relative: PathBuf = path.components().skip(1).collect();
        if relative.as_os_str().is_empty() || relative.starts_with("user-data") {
            continue;
        }
        files.push((index, relative));
    }
    let new_exe = files
        .iter()
        .find(|(_, path)| {
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                && path.components().count() == 1
        })
        .map(|(_, path)| dir.join(path))
        .ok_or("The ZIP does not contain the program.")?;

    // Make way: the running program and the data folder are renamed, not deleted.
    let old_exe = exe.with_extension("exe.old");
    let _ = std::fs::remove_file(&old_exe);
    std::fs::rename(&exe, &old_exe).map_err(|e| format!("Could not replace the program ({e})."))?;
    let data = dir.join("data");
    let data_old = dir.join("data.old");
    let _ = std::fs::remove_dir_all(&data_old);
    if data.exists() {
        if let Err(error) = std::fs::rename(&data, &data_old) {
            let _ = std::fs::rename(&old_exe, &exe);
            return Err(format!("Could not replace the map data ({error})."));
        }
    }
    let result = (|| -> Result<(), String> {
        for (index, relative) in &files {
            let mut entry = archive.by_index(*index).map_err(|e| e.to_string())?;
            let target = dir.join(relative);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = std::fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        // Put the working copy back.
        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::rename(&data_old, &data);
        let _ = std::fs::remove_file(&exe);
        let _ = std::fs::rename(&old_exe, &exe);
        return Err(format!(
            "The update could not be unpacked ({error}); nothing was changed."
        ));
    }
    Ok(new_exe)
}

/// Updates this copy. Returns a message for the user. When it returns `Ok`, the
/// app has to close.
pub fn install(data_root: &Path, progress: &dyn Fn(u8)) -> Result<String, String> {
    let agent = crate::update::agent()?;
    let release = patiently(newest)?;
    let sums = patiently(|| get(&agent, &format!("{}{SUMS}", release.files), 64 * 1024, &|_| {}))?;
    let sums = String::from_utf8_lossy(&sums).to_string();
    let file = |name: &str| patiently(|| verified(&agent, &sums, name, &format!("{}{name}", release.files), progress));
    let version = release.tag.trim_start_matches('v');
    if cfg!(target_os = "linux") {
        match linux::this_copy() {
            linux::Copy::AppImage(image) => {
                linux::replace_image(&image, &file(APP_IMAGE)?)?;
                let _ = std::fs::write(attempt_file(data_root), version);
                linux::start(&image)?;
            }
            linux::Copy::Package => {
                // asked for now: once the package is replaced, the system calls this program "(deleted)"
                let program = std::env::current_exe().map_err(|e| e.to_string())?;
                let path = download_dir().join(PACKAGE);
                let bytes = file(PACKAGE)?;
                std::fs::create_dir_all(download_dir()).and_then(|()| std::fs::write(&path, bytes)).map_err(|e| format!("The package could not be saved ({e})."))?;
                linux::install_package(&path)?;
                let _ = std::fs::write(attempt_file(data_root), version);
                linux::start(&program)?;
            }
            linux::Copy::Loose => return Err("This copy was not installed from a release, so it cannot update itself.".into()),
        }
        return Ok("Updated. The new version is starting.".into());
    }
    if is_portable() {
        let bytes = file(PORTABLE)?;
        let new_exe = update_portable(bytes)?;
        let _ = std::fs::write(attempt_file(data_root), version);
        std::process::Command::new(&new_exe).spawn().map_err(|e| {
            format!("Updated, but the new version could not be started ({e}). Start it yourself.")
        })?;
        return Ok("Updated. The new version is starting.".into());
    }
    let bytes = file(INSTALLER)?;
    let dir = download_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path: PathBuf = dir.join(format!("Nuclear-Thunder-Live-Setup-{version}.exe"));
    std::fs::write(&path, &bytes).map_err(|e| format!("The installer could not be saved ({e})."))?;
    std::process::Command::new(&path)
        .args(["/S", "/UPDATE", "/R"])
        .spawn()
        .map_err(|e| format!("The installer could not be started ({e}). A security program may have blocked it."))?;
    let _ = std::fs::write(attempt_file(data_root), version);
    Ok("Restarting with the new version.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(version("v2.2.0") > version("2.1.0"));
        assert!(version("v2.10.0") > version("v2.9.3"));
        assert_eq!(version("2.1"), Some((2, 1, 0)));
        assert_eq!(version("beta"), None);
    }

    #[test]
    fn downloads_come_from_this_owner_even_after_a_rename() {
        let of = |repository: &str| release_in(&format!("https://github.com/n0-0one/{repository}/releases/download/v3.0.1/{SUMS}"), SUMS);
        let found = of(REPO).unwrap();
        assert_eq!(found.tag, "v3.0.1");
        assert_eq!(found.files, format!("https://github.com/{OWNER}/{REPO}/releases/download/v3.0.1/"));
        assert!(of("Nuclear-Escalation-map-with-localhost-app-V2").unwrap().files.contains("-V2/"));
        for url in [
            "https://github.com/someone/Nuclear-Escalation-map-with-localhost-app/releases/download/v3.0.1/SHA256SUMS.txt",
            "https://github.com/n0-0one-x/app/releases/download/v3.0.1/SHA256SUMS.txt",
            "https://github.com.example.org/n0-0one/app/releases/download/v3.0.1/SHA256SUMS.txt",
            "http://github.com/n0-0one/app/releases/download/v3.0.1/SHA256SUMS.txt",
            "https://github.com/n0-0one/app/releases/download/v3.0.1/Other.txt",
            "https://github.com/n0-0one/app/releases/download/v3.0.1/x/SHA256SUMS.txt",
            "https://github.com/n0-0one/../someone/releases/download/v3.0.1/SHA256SUMS.txt",
            "https://github.com/n0-0one/app/releases/download/latest/SHA256SUMS.txt",
            "https://github.com/n0-0one/app/releases/latest/download/SHA256SUMS.txt",
            "",
        ] {
            assert_eq!(release_in(url, SUMS), None, "{url}");
        }
    }

    /// Asks GitHub for real: `cargo test -p ntl-desktop -- --ignored`.
    #[test]
    #[ignore = "needs the internet"]
    fn finds_the_newest_release_and_its_files() {
        let release = newest().unwrap();
        println!("newest: {release:?}");
        assert!(version(&release.tag) >= Some((3, 0, 0)));
        let agent = crate::update::agent().unwrap();
        let sums = String::from_utf8(get(&agent, &format!("{}{SUMS}", release.files), 64 * 1024, &|_| {}).unwrap()).unwrap();
        let seen = std::cell::RefCell::new(Vec::new());
        let bytes = verified(&agent, &sums, INSTALLER, &format!("{}{INSTALLER}", release.files), &|p| seen.borrow_mut().push(p)).unwrap();
        println!("{} bytes, {} steps of progress", bytes.len(), seen.borrow().len());
        assert!(bytes.len() > 5_000_000 && seen.borrow().last() == Some(&100));
    }

    #[test]
    fn a_shaky_connection_gets_more_chances() {
        let mut tries = 0;
        let start = std::time::Instant::now();
        let result = patiently(|| {
            tries += 1;
            if tries < 2 { Err("cut off".into()) } else { Ok(tries) }
        });
        assert_eq!(result, Ok(2));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn knows_when_an_update_did_not_go_through() {
        let root = std::env::temp_dir().join(format!("ntl-attempt-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(attempt_file(&root), "99.0.0").unwrap();
        cleanup_previous(&root);
        assert!(attempt_file(&root).exists(), "still the old version: remember it");
        std::fs::write(attempt_file(&root), env!("CARGO_PKG_VERSION")).unwrap();
        cleanup_previous(&root);
        assert!(!attempt_file(&root).exists(), "it worked");
        std::fs::remove_dir_all(root).unwrap();
    }
}
