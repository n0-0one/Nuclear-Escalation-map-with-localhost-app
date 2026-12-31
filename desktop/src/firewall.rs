//! A firewall keeps other devices away from a program until somebody allows them.
//!
//! On Windows the app asks once, with Windows' own question, and adds one entry:
//! this program, its few ports, and only devices in the same local network. The
//! entry disappears again when the app is uninstalled from its settings.
//! Without administrator rights nothing is changed; then Windows shows its own
//! dialog as soon as the page opens, and "Allow" there does the same.
//!
//! On Linux the app cannot know how the firewall is run, so it only says what to do.

use ntl_engine::serve::{PORT, PORTS};

#[cfg(target_os = "windows")]
mod system {
    use super::{PORT, PORTS};
    use std::os::windows::process::CommandExt;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    const RULE: &str = "Nuclear Thunder Live (phones in the home network)";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    pub fn has_entry() -> bool {
        std::process::Command::new("netsh.exe")
            .args(["advfirewall", "firewall", "show", "rule", &format!("name={RULE}")])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|out| out.status.success())
    }

    /// Ours, or one Windows has made for this program after its own question.
    pub fn has_any_entry() -> bool {
        let Ok(exe) = std::env::current_exe() else { return has_entry() };
        let exe = exe.display().to_string().to_lowercase();
        has_entry()
            || std::process::Command::new("netsh.exe")
                .args(["advfirewall", "firewall", "show", "rule", "name=all", "dir=in", "verbose"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).to_lowercase().contains(&exe))
    }

    /// Runs a command with administrator rights; Windows asks the user first.
    fn as_administrator(command: &str) -> Result<(), String> {
        let line = HSTRING::from(format!("/d /s /c \"{command}\""));
        let mut run = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: w!("cmd.exe"),
            lpParameters: PCWSTR(line.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        // SAFETY: `run` and the text it points to live until the call returns, and
        // the handle it hands out is closed here.
        unsafe {
            ShellExecuteExW(&mut run).map_err(|_| "Windows was not allowed to do it.".to_string())?;
            let mut code = 1;
            WaitForSingleObject(run.hProcess, 30_000);
            let known = GetExitCodeProcess(run.hProcess, &mut code);
            let _ = CloseHandle(run.hProcess);
            if known.is_ok() && code == 0 { Ok(()) } else { Err("Windows' firewall did not accept the entry.".into()) }
        }
    }

    pub fn allow() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe = exe.display();
        // Whoever clicked "Cancel" in Windows' own dialog once has entries that forbid it: they go first.
        as_administrator(&format!(
            "netsh advfirewall firewall delete rule name=all dir=in program=\"{exe}\" & netsh advfirewall firewall delete rule name=\"{RULE}\" & \
             netsh advfirewall firewall add rule name=\"{RULE}\" dir=in action=allow program=\"{exe}\" protocol=TCP localport={PORT}-{last} remoteip=localsubnet profile=any",
            last = PORT + PORTS - 1
        ))
    }

    pub fn forget() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // the last command decides whether it worked, so it only looks whether ours is gone
        as_administrator(&format!(
            "netsh advfirewall firewall delete rule name=all dir=in program=\"{}\" & netsh advfirewall firewall delete rule name=\"{RULE}\" & ver > nul",
            exe.display()
        ))?;
        if has_entry() { Err("The entry is still there.".into()) } else { Ok(()) }
    }
}

#[cfg(not(target_os = "windows"))]
mod system {
    pub fn has_any_entry() -> bool {
        false
    }
    pub fn forget() -> Result<(), String> {
        Ok(())
    }
}

pub use system::{forget, has_any_entry};

/// Lets devices of the local network reach the app's page. Returns what may
/// still keep them out.
#[cfg(target_os = "windows")]
pub fn prepare() -> Option<String> {
    if system::has_entry() || system::allow().is_ok() {
        return None;
    }
    Some("Windows' firewall may keep your phone out. If Windows asks whether this app may use the network, choose Allow. If nothing asks and the phone does not connect, switch the connection off and on again here and answer Yes.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn prepare() -> Option<String> {
    let active = |service: &str| std::process::Command::new("systemctl").args(["is-active", "--quiet", service]).status().is_ok_and(|s| s.success());
    let last = PORT + PORTS - 1;
    if active("firewalld") {
        return Some(format!("A firewall (firewalld) runs on this computer and may keep your phone out. This lets it in: sudo firewall-cmd --add-port={PORT}-{last}/tcp"));
    }
    let on = std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|text| text.lines().any(|l| l.trim().eq_ignore_ascii_case("enabled=yes")));
    on.then(|| format!("A firewall (ufw) runs on this computer and may keep your phone out. This lets it in: sudo ufw allow {PORT}:{last}/tcp"))
}
