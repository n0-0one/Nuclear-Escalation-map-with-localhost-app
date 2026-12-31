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

use crate::firewall;
use crate::linux::{self, Copy};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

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
    /// The app's icon where the user pinned it (taskbar, Start menu).
    pub pins: Vec<PathBuf>,
    /// Installers downloaded by the updater.
    pub updates: PathBuf,
    /// How the app came onto a Linux computer.
    pub linux: Option<Copy>,
    /// Process ids of the browser component behind the app's window.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub browsers: Vec<u32>,
}

/// Shortcuts in this folder that start this program.
pub fn shortcuts_to(program: &Path, folder: &Path) -> Vec<PathBuf> {
    let path = program.display().to_string().to_ascii_lowercase();
    let wide: Vec<u8> = path.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .filter(|file| {
            // a shortcut holds the path of its program as plain text, in one encoding or both
            let content = std::fs::read(file).unwrap_or_default().to_ascii_lowercase();
            [path.as_bytes(), &wide].iter().any(|p| content.windows(p.len()).any(|w| w == *p))
        })
        .collect()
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
    std::fs::read_to_string(path).is_ok_and(|text| text.contains(PRODUCT) || text.contains("n0-0one"))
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
        for name in ["README.md", "NOTICE.md", "LICENSE"] {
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
    match &places.linux {
        Some(Copy::AppImage(file)) => {
            add("The program and its map data", file, None);
            for copy in linux::unpacked_copies() {
                add("The same, unpacked to run on this system", &copy, None);
            }
        }
        // the package manager knows its files; the password is asked for
        Some(Copy::Package) => add("The installed package (the system asks for your password)", Path::new("/usr/lib/Nuclear Thunder Live"), None),
        Some(Copy::Loose) => {}
        None if places.portable => {
            add("The program", &places.exe, None);
            for file in places.portable_files() {
                let what = if file.is_dir() { "Map data" } else { "A file that came with it" };
                add(what, &file, None);
            }
        }
        None => add("The program and its map data", places.program(), None),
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
    for pin in &places.pins {
        add("Its icon on the taskbar", pin, None);
    }
    add("Downloaded updates", &places.updates, None);
    if firewall::has_any_entry() {
        items.push(Item { what: "Its entry in Windows' firewall, for phones (Windows will ask you)", path: "Windows Defender Firewall".into(), bytes: 0, files: 0 });
    }
    if !places.portable && places.linux.is_none() {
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
    static ASKED: AtomicBool = AtomicBool::new(false);
    if firewall::has_any_entry() && firewall::forget().is_err() && !ASKED.swap(true, Relaxed) {
        return Err("The app's entry in Windows' firewall can only be removed when you answer Yes to Windows. Nothing has been deleted yet. Press the button again to retry, or to delete everything else and leave that entry.".into());
    }
    if let Some(copy) = &places.linux {
        // First what can fail: without the password nothing is deleted at all.
        match copy {
            Copy::AppImage(file) => std::fs::remove_file(file).map_err(|e| format!("The program could not be deleted ({e}). Nothing else was."))?,
            Copy::Package => linux::remove_package()?,
            Copy::Loose => return Err("This copy was not installed from a release. Delete its folder yourself.".into()),
        }
        let folders: Vec<&PathBuf> = places.profile.iter().chain([&places.data, &places.updates]).collect();
        for folder in &folders {
            let _ = std::fs::remove_dir_all(folder);
        }
        // this program may be running out of one of them
        let unpacked = linux::unpacked_copies();
        linux::remove_again_later(&folders.into_iter().chain(&unpacked).collect::<Vec<_>>());
        return Ok(());
    }
    // First what can fail: it waits for the app to close, so nothing is lost if it does.
    finish(places)?;
    if places.portable {
        for file in places.portable_files() {
            let _ = if file.is_dir() { std::fs::remove_dir_all(&file) } else { std::fs::remove_file(&file) };
        }
        for shortcut in &places.shortcuts {
            let _ = std::fs::remove_file(shortcut);
        }
        // Only when it is empty. On Windows the program is still in it; the last step does it there.
        let _ = std::fs::remove_dir(places.program());
    }
    Ok(())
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
        .env("NTL_APP", &places.exe)
        .env("NTL_DATA", &places.data)
        .env("NTL_UPDATES", &places.updates)
        .env("NTL_BROWSERS", places.browsers.iter().map(u32::to_string).collect::<Vec<_>>().join(" "));
    for (name, folder) in ["NTL_PROFILE_1", "NTL_PROFILE_2"].iter().zip(&places.profile) {
        command.env(name, folder);
    }
    for (name, pin) in ["NTL_PIN_1", "NTL_PIN_2", "NTL_PIN_3"].iter().zip(&places.pins) {
        command.env(name, pin);
    }
    if places.portable {
        // the app deletes these itself in a moment; whatever something still holds on to goes later
        for (number, file) in places.portable_files().iter().enumerate() {
            command.env(format!("NTL_OWN_{}", number + 1), file);
        }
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
            pins: Vec::new(),
            updates: root.join("Temp/updates"),
            linux: None,
            browsers: Vec::new(),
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
    fn finds_the_pinned_icon_by_the_program_it_starts() {
        let folder = std::env::temp_dir().join(format!("ntl-pins-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = Path::new(r"C:\Games\Nuclear-Thunder-Live\Nuclear-Thunder-Live.exe");
        let text = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let link = |path: &str| [vec![0x4c, 0, 0, 0], text(path), vec![0, 0]].concat();
        std::fs::write(folder.join("Map.lnk"), link(r"c:\games\nuclear-thunder-live\NUCLEAR-THUNDER-LIVE.EXE")).unwrap();
        std::fs::write(folder.join("War Thunder.lnk"), link(r"C:\Games\War Thunder\launcher.exe")).unwrap();
        std::fs::write(folder.join("Nuclear Thunder Live.lnk"), link(r"D:\another copy\Nuclear-Thunder-Live.exe")).unwrap();
        assert_eq!(shortcuts_to(program, &folder), [folder.join("Map.lnk")]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_app_image_goes_with_everything_it_wrote_and_nothing_else() {
        let (root, mut places) = scene("image");
        let image = root.join("Downloads/App.AppImage");
        std::fs::create_dir_all(root.join("Downloads")).unwrap();
        std::fs::write(&image, "program").unwrap();
        std::fs::write(root.join("Downloads/holiday.jpg"), "mine").unwrap();
        places.portable = false;
        places.linux = Some(Copy::AppImage(image.clone()));
        let items = plan(&places);
        assert!(items.iter().any(|i| i.path == image.display().to_string()) && !items.iter().any(|i| i.what.contains("Windows")));
        run(&places).unwrap();
        assert!(!image.exists() && !places.data.exists() && !places.profile[1].exists());
        assert!(root.join("Downloads/holiday.jpg").exists() && places.exe.exists(), "nothing else is touched");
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
