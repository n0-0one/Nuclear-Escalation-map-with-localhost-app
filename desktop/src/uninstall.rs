//! Removes the app completely, from its own settings.
//!
//! [`plan`] lists everything the app has put on this computer, so the user can
//! read it before agreeing. [`run`] then removes it. Two rules:
//!
//! * Nothing of the app stays: program, map data, settings, recordings, the
//!   window's own data, shortcuts, registry entries, downloaded installers.
//! * Nothing else is touched. A portable copy may have been unpacked into a
//!   folder with other files, so there only files that are recognised as the
//!   app's own are deleted, and the folder itself only when it is empty.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Runs after the app has closed, because a program cannot delete itself.
const LAST_STEP: &str = include_str!("../uninstall.cmd");
const PRODUCT: &str = "Nuclear Thunder Live";
const PUBLISHER_KEY: &str = r"HKCU\Software\n0-0one";
/// Named here because the interface warns about them: they cannot be made again.
const RECORDINGS: &str = "Your battle recordings";

/// One thing that will be removed.
#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub what: &'static str,
    pub path: String,
    pub bytes: u64,
    pub files: u64,
}

/// Where this copy of the app keeps its things.
#[derive(Debug, Clone)]
pub struct Places {
    pub exe: PathBuf,
    pub portable: bool,
    /// Settings, downloaded map data and recordings.
    pub data: PathBuf,
    /// The app's folders in the user's profile (roaming and local).
    pub profile: Vec<PathBuf>,
    /// Shortcuts the installer may have made.
    pub shortcuts: Vec<PathBuf>,
    /// Installers downloaded by the updater.
    pub updates: PathBuf,
}

fn measure(path: &Path) -> (u64, u64) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if !meta.is_dir() {
        return (meta.len(), 1);
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return (0, 0);
    };
    entries.flatten().fold((0, 0), |(bytes, files), entry| {
        let (b, f) = measure(&entry.path());
        (bytes + b, files + f)
    })
}

fn mentions_the_app(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| text.contains(PRODUCT))
}

impl Places {
    fn program(&self) -> &Path {
        self.exe.parent().unwrap_or(Path::new(""))
    }

    /// The files of a portable copy, each one recognised as the app's own.
    fn portable_files(&self) -> Vec<PathBuf> {
        let dir = self.program();
        let mut found = Vec::new();
        for name in ["data", "data.old"] {
            let folder = dir.join(name);
            if folder.join("core.json").is_file() && folder.join("levels").is_dir() {
                found.push(folder);
            }
        }
        for name in ["README.md", "NOTICE.md"] {
            if mentions_the_app(&dir.join(name)) {
                found.push(dir.join(name));
            }
        }
        // what an earlier update left behind
        let old = self.exe.with_extension("exe.old");
        if old.is_file() {
            found.push(old);
        }
        found
    }
}

/// Everything that will be removed, in the order it is shown.
pub fn plan(places: &Places) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut add = |what: &'static str, path: &Path, without: Option<&Path>| {
        if path.exists() {
            let ((bytes, files), (less_bytes, less_files)) =
                (measure(path), without.map_or((0, 0), measure));
            items.push(Item {
                what,
                path: path.display().to_string(),
                bytes: bytes - less_bytes,
                files: files - less_files,
            });
        }
    };
    if places.portable {
        add("The program", &places.exe, None);
        for file in places.portable_files() {
            let what = if file.is_dir() { "Map data" } else { "A file that came with it" };
            add(what, &file, None);
        }
    } else {
        add("The program and its map data", places.program(), None);
    }
    let recordings = places.data.join("recordings");
    add(RECORDINGS, &recordings, None);
    add("Settings and downloaded map data", &places.data, Some(&recordings));
    for folder in places.profile.iter().filter(|folder| **folder != places.data) {
        add("What the window remembers: filters, sizes, map position", folder, None);
    }
    for shortcut in &places.shortcuts {
        add("Shortcut", shortcut, None);
    }
    add("Downloaded updates", &places.updates, None);
    if !places.portable {
        items.push(Item {
            what: "Its entry in Windows' list of installed apps",
            path: format!(r"{PUBLISHER_KEY}\{PRODUCT}"),
            bytes: 0,
            files: 0,
        });
    }
    items
}

/// Removes everything. When this returns `Ok` the app has to close at once.
pub fn run(places: &Places) -> Result<(), String> {
    if places.portable {
        for file in places.portable_files() {
            let _ = if file.is_dir() { std::fs::remove_dir_all(&file) } else { std::fs::remove_file(&file) };
        }
    }
    for shortcut in places.shortcuts.iter().filter(|_| places.portable) {
        let _ = std::fs::remove_file(shortcut);
    }
    finish(places)
}

/// Whether an installed copy is on this computer (asked by a portable one).
pub fn installed_copy_exists() -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let key = format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{PRODUCT}");
        std::process::Command::new("reg.exe")
            .args(["query", &key])
            .creation_flags(0x0800_0000)
            .output()
            .is_ok_and(|out| out.status.success())
    }
    #[cfg(not(target_os = "windows"))]
    false
}

/// The part that has to wait until this program is gone.
#[cfg(target_os = "windows")]
fn finish(places: &Places) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = std::env::temp_dir().join("nuclear-thunder-live-uninstall.cmd");
    std::fs::write(&script, LAST_STEP.replace("\r\n", "\n").replace('\n', "\r\n"))
        .map_err(|e| format!("The uninstaller could not be prepared ({e})."))?;
    let mut command = std::process::Command::new("cmd.exe");
    command
        .args(["/D", "/C"])
        .arg(&script)
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW)
        .env("NTL_PROGRAM", places.program())
        .env("NTL_DATA", &places.data)
        .env("NTL_UPDATES", &places.updates);
    for (name, folder) in ["NTL_PROFILE_1", "NTL_PROFILE_2"].iter().zip(&places.profile) {
        command.env(name, folder);
    }
    if places.portable {
        command.env("NTL_EXE", &places.exe);
    } else {
        command
            .env("NTL_KEY", format!(r"{PUBLISHER_KEY}\{PRODUCT}"))
            .env("NTL_PUBLISHER", PUBLISHER_KEY);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("The uninstaller could not be started ({e})."))
}

/// Other systems let a running program be deleted, so nothing has to wait.
#[cfg(not(target_os = "windows"))]
fn finish(places: &Places) -> Result<(), String> {
    let _ = LAST_STEP;
    let _ = std::fs::remove_file(&places.exe);
    for folder in places.profile.iter().chain([&places.data, &places.updates]) {
        let _ = std::fs::remove_dir_all(folder);
    }
    let _ = std::fs::remove_dir(places.program());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(name: &str) -> (PathBuf, Places) {
        let root = std::env::temp_dir().join(format!("ntl-uninstall-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = root.join("Desktop");
        for folder in ["data/levels", "user-data/recordings", "user-data/webview/EBWebView"] {
            std::fs::create_dir_all(app.join(folder)).unwrap();
        }
        for (file, text) in [
            ("Nuclear-Thunder-Live.exe", "program"),
            ("data/core.json", "{}"),
            ("data/levels/a.json", "{}"),
            ("README.md", "# Nuclear Thunder Live"),
            ("user-data/settings.json", "{}"),
            ("user-data/recordings/battle-1.jsonl", "0123456789"),
            ("user-data/webview/EBWebView/x", "x"),
        ] {
            std::fs::write(app.join(file), text).unwrap();
        }
        let places = Places {
            exe: app.join("Nuclear-Thunder-Live.exe"),
            portable: true,
            data: app.join("user-data"),
            profile: vec![root.join("Roaming/app"), root.join("Local/app")],
            shortcuts: Vec::new(),
            updates: root.join("Temp/updates"),
        };
        std::fs::create_dir_all(places.profile[1].join("EBWebView")).unwrap();
        (root, places)
    }

    #[test]
    fn lists_recordings_and_settings_with_their_size() {
        let (root, places) = scene("plan");
        let items = plan(&places);
        let recordings = items.iter().find(|i| i.what == RECORDINGS).unwrap();
        assert_eq!((recordings.bytes, recordings.files), (10, 1));
        let settings = items.iter().find(|i| i.path.ends_with("user-data")).unwrap();
        assert_eq!((settings.bytes, settings.files), (3, 2), "recordings are counted once");
        assert!(items.iter().any(|i| i.what == "Map data"));
        assert!(!items.iter().any(|i| i.what == "Downloaded updates"), "only what exists is listed");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn portable_copy_on_the_desktop_leaves_other_files_alone() {
        let (root, places) = scene("mixed");
        let desktop = places.program().to_path_buf();
        std::fs::write(desktop.join("holiday.jpg"), "mine").unwrap();
        std::fs::write(desktop.join("NOTICE.md"), "my own note").unwrap();
        run(&places).unwrap();
        let mut left: Vec<_> = std::fs::read_dir(&desktop).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["NOTICE.md", "holiday.jpg"]);
        assert!(!places.profile[1].exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn portable_copy_in_its_own_folder_takes_the_folder_with_it() {
        let (root, places) = scene("alone");
        let folder = places.program().to_path_buf();
        run(&places).unwrap();
        assert!(!folder.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_data_folder_that_is_not_ours_is_not_listed() {
        let (root, places) = scene("foreign");
        std::fs::remove_file(places.program().join("data/core.json")).unwrap();
        assert!(!plan(&places).iter().any(|i| i.what == "Map data"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
