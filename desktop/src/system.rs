//! What a problem report says about the computer: enough to find out why
//! something does not work there, nothing about who it belongs to.

use serde_json::{json, Value};
use std::path::Path;

/// A path without the user's name in it.
pub fn without_name(path: &Path) -> String {
    let text = path.display().to_string();
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| Path::new(&h).display().to_string());
    match home {
        Some(home) if home.len() > 3 && text.starts_with(&home) => format!("~{}", &text[home.len()..]),
        _ => text,
    }
}

#[cfg(target_os = "windows")]
fn computer() -> Value {
    use std::os::windows::process::CommandExt;
    let version = std::process::Command::new("cmd.exe").args(["/D", "/C", "ver"]).creation_flags(0x0800_0000).output();
    json!({
        "os": version.map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string()).unwrap_or_else(|_| "Windows".into()),
        "processors": std::thread::available_parallelism().map_or(0, usize::from),
    })
}

#[cfg(not(target_os = "windows"))]
fn computer() -> Value {
    let read = |path: &str| std::fs::read_to_string(path).map(|t| t.trim().to_string()).unwrap_or_default();
    let release = read("/etc/os-release");
    let name = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("Linux").trim_matches('"').to_string();
    let memory: Vec<String> = read("/proc/meminfo").lines().take(3).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    let graphics: Vec<Value> = std::fs::read_dir("/sys/class/drm")
        .map(|cards| {
            cards
                .flatten()
                .filter(|c| c.file_name().to_str().is_some_and(|n| n.starts_with("card") && !n.contains('-')))
                .map(|c| {
                    let device = c.path().join("device");
                    let of = |file: &str| std::fs::read_to_string(device.join(file)).unwrap_or_default().trim().to_string();
                    let driver = std::fs::read_link(device.join("driver")).ok().and_then(|p| Some(p.file_name()?.to_str()?.to_string()));
                    json!({ "vendor": of("vendor"), "device": of("device"), "driver": driver })
                })
                .collect()
        })
        .unwrap_or_default();
    // only what decides how a window is drawn
    let names = ["XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "GDK_BACKEND", "GDK_SCALE", "GTK_THEME", "GTK_IM_MODULE", "WEBKIT_DISABLE_DMABUF_RENDERER", "WEBKIT_DISABLE_COMPOSITING_MODE", "LIBGL_ALWAYS_SOFTWARE", "LANG"];
    let env: serde_json::Map<String, Value> = names.iter().filter_map(|n| Some(((*n).to_string(), json!(std::env::var(n).ok()?)))).collect();
    let library = std::process::Command::new("ldd").arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string()).unwrap_or_default();
    json!({
        "os": name,
        "kernel": read("/proc/sys/kernel/osrelease"),
        "libc": library,
        "nvidia": read("/proc/driver/nvidia/version").lines().next(),
        "graphics": graphics,
        "wayland": std::env::var_os("WAYLAND_DISPLAY").is_some(),
        "x11": std::env::var_os("DISPLAY").is_some(),
        "env": env,
        "memory": memory,
        "processors": std::thread::available_parallelism().map_or(0, usize::from),
        "packed_as": if std::env::var_os("APPIMAGE").is_some() { "AppImage" } else { "package" },
        "flatpak_or_snap": std::env::var_os("FLATPAK_ID").is_some() || std::env::var_os("SNAP").is_some(),
    })
}

pub fn about(portable: bool, data_root: &Path, pack_source: &str) -> Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "target": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        "portable": portable,
        "program": std::env::current_exe().map(|p| without_name(&p)).unwrap_or_default(),
        "data": without_name(data_root),
        "map_data": pack_source,
        "webview": tauri::webview_version().unwrap_or_else(|e| format!("not found: {e}")),
        "computer": computer(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_needed_and_not_who_it_is() {
        let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| "/home/somebody".into());
        assert_eq!(without_name(&Path::new(&home).join("app")), Path::new("~").join("app").display().to_string());
        assert_eq!(without_name(Path::new("/opt/app")), "/opt/app");
        let about = about(false, Path::new(&home), "built-in");
        assert!(!about["computer"]["os"].as_str().unwrap().is_empty());
        if home.len() > 6 {
            assert!(!about.to_string().contains(&home), "{about}");
        }
    }
}
