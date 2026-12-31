//! What is different on Linux.
//!
//! * How a window gets drawn depends on the graphics driver, the desktop and the
//!   browser component of the distribution. Some combinations show a white window
//!   or crash at once. [`prepare`] avoids the known ones, and when a start did not
//!   come to anything the next one tries a safer way by itself; the last way out
//!   is a tab in the user's own browser.
//! * The app comes as an AppImage (one file that replaces itself when it updates)
//!   or as a package that the system installs and removes.
//!
//! The decisions are plain functions that are tested on every system.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

pub const PACKAGE: &str = "nuclear-thunder-live";
const FILE: &str = "start.json";
/// The last way out: no window at all.
pub const TAB_ONLY: u8 = 4;

/// How this copy got onto the computer.
#[derive(Debug, Clone, PartialEq)]
pub enum Copy {
    AppImage(PathBuf),
    Package,
    /// Built or unpacked by hand.
    Loose,
}

pub fn this_copy() -> Copy {
    let image = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file());
    let exe = std::env::current_exe().unwrap_or_default();
    match image {
        Some(file) => Copy::AppImage(file),
        None if exe.starts_with("/usr/bin") => Copy::Package,
        None => Copy::Loose,
    }
}

/// How the last start went.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    /// 0: as usual; higher: safer and slower.
    pub mode: u8,
    /// The window has been opened but has not shown a sign of life.
    pub waiting: bool,
    /// The version that tried it.
    pub version: String,
}

impl Start {
    fn read(data_root: &Path) -> Start {
        std::fs::read(data_root.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn write(&self, data_root: &Path) {
        let _ = std::fs::create_dir_all(data_root);
        let _ = std::fs::write(data_root.join(FILE), serde_json::to_vec(self).unwrap_or_default());
    }
    /// The next start: one step safer if the last one came to nothing.
    fn next(&self, safer: bool, version: &str) -> Start {
        let mode = match self.mode {
            // a new version may have a cure: give the window another chance
            TAB_ONLY if self.version != version => 1,
            mode if self.waiting || safer => (mode + 1).min(TAB_ONLY),
            mode => mode,
        };
        Start { mode, waiting: mode < TAB_ONLY, version: version.into() }
    }
}

/// The switches for a way to start. `nvidia`: its own driver is in use.
fn switches(mode: u8, nvidia: bool, x11: bool) -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    // Windows that stay on top, let clicks through and remember their place only exist
    // in the older system, which every desktop still offers. It is also the sturdier one.
    if x11 {
        out.push(("GDK_BACKEND", "x11"));
    }
    // White windows with this driver are a known fault of the browser component.
    if nvidia || mode >= 1 {
        out.push(("WEBKIT_DISABLE_DMABUF_RENDERER", "1"));
    }
    if mode >= 2 {
        out.push(("WEBKIT_DISABLE_COMPOSITING_MODE", "1"));
    }
    if mode >= 3 {
        out.push(("LIBGL_ALWAYS_SOFTWARE", "1"));
    }
    out
}

static ALIVE: AtomicBool = AtomicBool::new(false);

/// Before anything of the window exists. Returns the way this start is made.
#[cfg(target_os = "linux")]
pub fn prepare(data_root: &Path, safer: bool) -> u8 {
    use std::io::IsTerminal;
    use std::os::fd::AsRawFd;
    let start = Start::read(data_root).next(safer, env!("CARGO_PKG_VERSION"));
    start.write(data_root);
    let nvidia = Path::new("/proc/driver/nvidia/version").exists();
    let x11 = std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty());
    for (name, value) in switches(start.mode, nvidia, x11) {
        // what the user has set himself counts
        if std::env::var_os(name).is_none() {
            std::env::set_var(name, value);
        }
    }
    // Started from a menu, everything the window library complains about would be lost.
    if !std::io::stderr().is_terminal() {
        if let Ok(file) = std::fs::File::create(data_root.join("app.log")) {
            // SAFETY: both are open; from here on the second one writes into the file
            unsafe { libc::dup2(file.as_raw_fd(), 2) };
        }
    }
    eprintln!("Nuclear Thunder Live {} starts (way {})", env!("CARGO_PKG_VERSION"), start.mode);
    start.mode
}

/// The window works: this is the way to start from now on.
pub fn alive(data_root: &Path) {
    if !ALIVE.swap(true, Relaxed) {
        let start = Start { waiting: false, ..Start::read(data_root) };
        start.write(data_root);
    }
}

/// Back to the usual way.
pub fn forget(data_root: &Path) {
    let _ = std::fs::remove_file(data_root.join(FILE));
}

/// The user has closed the window. Within the first seconds that says nothing;
/// later, a window that never came to life was probably white.
pub fn closed(data_root: &Path, open_for: Duration) {
    if !ALIVE.load(Relaxed) && open_for < Duration::from_secs(8) {
        let start = Start { waiting: false, ..Start::read(data_root) };
        start.write(data_root);
    }
}

/// An AppImage brings libraries of its own along and tells programs where to find
/// them. The user's browser must not get to see that.
pub fn without_our_libraries(command: &mut std::process::Command) -> &mut std::process::Command {
    let Some(ours) = std::env::var_os("APPDIR").map(|d| d.to_string_lossy().trim_end_matches('/').to_string()).filter(|d| d.len() > 1) else { return command };
    for (name, value) in std::env::vars_os() {
        if let Some(rest) = value.to_str().and_then(|v| clean(v, &ours)) {
            if rest.is_empty() { command.env_remove(&name) } else { command.env(&name, rest) };
        }
    }
    // set by the AppImage as well, without its folder in it
    command.env_remove("GTK_THEME").env_remove("GDK_BACKEND")
}

/// A list of folders without those below `ours`. None: there were none.
fn clean(value: &str, ours: &str) -> Option<String> {
    value.contains(ours).then(|| value.split(':').filter(|part| !part.starts_with(ours)).collect::<Vec<_>>().join(":"))
}

/// Runs a command as administrator; the desktop asks for the password.
fn as_administrator(args: &[&str]) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    // SAFETY: only asks who is running this
    let already = unsafe { libc::geteuid() } == 0;
    #[cfg(not(target_os = "linux"))]
    let already = false;
    let (program, args) = if already { (args[0], &args[1..]) } else { ("pkexec", args) };
    let mut command = std::process::Command::new(program);
    match without_our_libraries(&mut command).args(args).status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) if matches!(status.code(), Some(126 | 127)) => Err("The system was not allowed to do it.".into()),
        Ok(_) => Err("The package manager reported a problem.".into()),
        Err(_) => Err("This system has no way to ask for the password (pkexec).".into()),
    }
}

/// Puts a new AppImage where the old one is and starts it. The running one goes on
/// from its old place until it closes.
pub fn replace_image(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let part = file.with_extension("part");
    let result = std::fs::write(&part, bytes).and_then(|()| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&part, file)
    });
    result.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("The new version could not be saved next to the old one ({e}).")
    })
}

/// Where a system cannot open an AppImage directly, it unpacks itself into the
/// temporary folder (almost 300 MB) and stays there. All such copies of this app.
pub fn unpacked_copies() -> Vec<PathBuf> {
    copies_in(&std::env::temp_dir())
}

fn copies_in(folder: &Path) -> Vec<PathBuf> {
    let ours = |dir: &std::fs::DirEntry| {
        let named = dir.file_name().to_string_lossy().starts_with("appimage_extracted_");
        // (what a link leads to is none of our business)
        named && dir.file_type().is_ok_and(|t| t.is_dir()) && dir.path().join("usr/bin").join(PACKAGE).is_file()
    };
    std::fs::read_dir(folder).map(|all| all.flatten().filter(ours).map(|dir| dir.path()).collect()).unwrap_or_default()
}

/// Whether a program is running out of this folder.
fn in_use(folder: &Path) -> bool {
    let Ok(all) = std::fs::read_dir("/proc") else { return true };
    all.flatten().any(|process| std::fs::read_link(process.path().join("exe")).is_ok_and(|exe| exe.starts_with(folder)))
}

/// Takes away the unpacked copies of versions before.
pub fn remove_old_copies() {
    for copy in unpacked_copies() {
        if !in_use(&copy) {
            let _ = std::fs::remove_dir_all(copy);
        }
    }
}

/// Starts a program that outlives this one.
pub fn start(program: &Path) -> Result<(), String> {
    let mut command = std::process::Command::new(program);
    without_our_libraries(&mut command)
        .env_remove("APPDIR")
        .env_remove("APPIMAGE")
        .env_remove("NTL_RESTARTED")
        .env_remove("NTL_PRETEND_VERSION")
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Updated, but the new version could not be started ({e}). Start it yourself."))
}

/// The browser component writes its last things only while the window closes. So
/// somebody waits until this program is gone and removes the same folders once more.
pub fn remove_again_later(folders: &[&PathBuf]) {
    const SCRIPT: &str = "n=0; while kill -0 \"$0\" 2>/dev/null && [ $n -lt 150 ]; do sleep 0.2; n=$((n+1)); done; sleep 1; rm -rf -- \"$@\"; sleep 3; rm -rf -- \"$@\"";
    let mut command = std::process::Command::new("sh");
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let quiet = std::process::Stdio::null;
    let _ = without_our_libraries(&mut command)
        .args(["-c", SCRIPT, &std::process::id().to_string()])
        .args(folders)
        .current_dir("/")
        .stdin(quiet())
        .stdout(quiet())
        .stderr(quiet())
        .spawn();
}

pub fn install_package(file: &Path) -> Result<(), String> {
    // (the build installs an older one over a newer one to try this out)
    as_administrator(&["apt-get", "install", "-y", "--allow-downgrades", &file.display().to_string()])
}

pub fn remove_package() -> Result<(), String> {
    as_administrator(&["apt-get", "remove", "-y", PACKAGE])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_that_came_to_nothing_makes_the_next_one_safer() {
        let first = Start::default().next(false, "1");
        assert_eq!((first.mode, first.waiting), (0, true));
        // it worked: the next one is the same
        assert_eq!(Start { waiting: false, ..first.clone() }.next(false, "1").mode, 0);
        // it did not: step by step, until only the browser is left
        let mut start = first;
        for mode in 1..=TAB_ONLY {
            start = start.next(false, "1");
            assert_eq!(start.mode, mode);
        }
        assert!(!start.waiting);
        assert_eq!(start.next(false, "1").mode, TAB_ONLY);
        assert_eq!(start.next(false, "2").mode, 1, "a new version tries the window again");
        assert_eq!(Start::default().next(true, "1").mode, 1, "asked for by the user");
    }

    #[test]
    fn switches_get_stronger() {
        assert_eq!(switches(0, false, false), []);
        assert_eq!(switches(0, true, true), [("GDK_BACKEND", "x11"), ("WEBKIT_DISABLE_DMABUF_RENDERER", "1")]);
        assert!(switches(3, false, true).len() == 4);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn finds_unpacked_copies_of_this_app_only() {
        let tmp = std::env::temp_dir().join(format!("ntl-unpacked-{}", std::process::id()));
        for (folder, program) in [("appimage_extracted_a", PACKAGE), ("appimage_extracted_b", "another-app"), ("something", PACKAGE)] {
            std::fs::create_dir_all(tmp.join(folder).join("usr/bin")).unwrap();
            std::fs::write(tmp.join(folder).join("usr/bin").join(program), "").unwrap();
        }
        assert_eq!(copies_in(&tmp), [tmp.join("appimage_extracted_a")]);
        assert!(!in_use(&tmp.join("appimage_extracted_a")));
        assert!(in_use(std::env::current_exe().unwrap().parent().unwrap()), "this test runs from there");
        std::fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn other_programs_do_not_get_our_libraries() {
        assert_eq!(clean("/tmp/.mount_x/usr/lib:/usr/lib", "/tmp/.mount_x").unwrap(), "/usr/lib");
        assert_eq!(clean("/tmp/.mount_x/usr/lib", "/tmp/.mount_x").unwrap(), "");
        assert_eq!(clean("/usr/lib", "/tmp/.mount_x"), None);
    }

    #[test]
    #[cfg(unix)]
    fn a_new_image_takes_the_place_of_the_old_one() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ntl-image-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("App.AppImage");
        std::fs::write(&file, "old").unwrap();
        replace_image(&file, b"new").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o755);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
