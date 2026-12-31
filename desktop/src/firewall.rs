//! A firewall keeps other devices away from a program until somebody allows them.
//!
//! On Windows the app asks once, with Windows' own question, and adds one entry:
//! this program, its few ports, and only devices in the same local network. The
//! entry disappears again when the app is uninstalled from its settings.
//! Without administrator rights nothing is changed; then Windows shows its own
//! dialog as soon as the page opens, and "Allow" there does the same.
//!
//! On Linux the app cannot know how the firewall is run, so it only says what to do.

use ntl_engine::serve::PORTS;

/// The page's ports, the way Windows' firewall wants to read them.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn ports() -> String {
    PORTS.map(|(first, last)| format!("{first}-{last}")).join(",")
}

/// One entry of Windows' firewall, as it stands in the registry:
/// "v2.31|Action=Allow|Active=TRUE|Dir=In|LPort=8112|App=C:\x\y.exe|Name=...|".
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
struct Entry(String);

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
impl Entry {
    fn get(&self, what: &str) -> &str {
        self.0.split('|').find_map(|part| part.split_once('=').filter(|(name, _)| *name == what)).map_or("", |(_, value)| value)
    }
    fn is_for(&self, program: &str) -> bool {
        self.get("App").to_lowercase() == program.to_lowercase()
    }
}

/// Whether these entries let the local network reach this program.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn allowed(entries: &[Entry], program: &str, rule: &str) -> bool {
    let about = |e: &&Entry| e.is_for(program) && e.get("Dir") == "In" && e.get("Active") == "TRUE";
    // whoever clicked "Cancel" in Windows' own dialog once has entries that forbid it, and those win
    entries.iter().filter(about).any(|e| e.get("Name") == rule && e.get("Action") == "Allow") && !entries.iter().filter(about).any(|e| e.get("Action") == "Block")
}

#[cfg(target_os = "windows")]
mod system {
    use super::{allowed, ports, Entry};
    use windows::core::{w, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA};
    use windows::Win32::System::Registry::{RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    const RULE: &str = "Nuclear Thunder Live (phones in the home network)";
    const PLACE: PCWSTR = w!(r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules");

    /// All entries. Everybody may read them, and this is much faster than asking
    /// "netsh", which also answers in the language of the system.
    fn entries() -> Vec<Entry> {
        let mut found = Vec::new();
        let (mut name, mut data) = (vec![0u16; 16_384], vec![0u16; 32_768]);
        let mut key = HKEY::default();
        // SAFETY: both buffers outlive the calls and are announced with their real size,
        // and the key is closed before the function ends.
        unsafe {
            if RegOpenKeyExW(HKEY_LOCAL_MACHINE, PLACE, None, KEY_READ, &mut key).is_err() {
                return found;
            }
            for index in 0.. {
                let (mut name_length, mut bytes) = (name.len() as u32, (data.len() * 2) as u32);
                let result = RegEnumValueW(key, index, Some(PWSTR(name.as_mut_ptr())), &mut name_length, None, None, Some(data.as_mut_ptr().cast()), Some(&mut bytes));
                if result == ERROR_MORE_DATA {
                    continue;
                }
                if result.is_err() {
                    break;
                }
                found.push(Entry(String::from_utf16_lossy(&data[..bytes as usize / 2]).trim_end_matches('\0').to_string()));
            }
            let _ = RegCloseKey(key);
        }
        found
    }

    fn program() -> String {
        std::env::current_exe().map(|exe| exe.display().to_string()).unwrap_or_default()
    }

    /// Copies of the app that are not there any more, but still have an entry.
    fn orphans(entries: &[Entry]) -> Vec<String> {
        entries.iter().filter(|e| e.get("Name") == RULE).map(|e| e.get("App").to_string()).filter(|app| !std::path::Path::new(app).exists()).collect()
    }

    pub fn is_open() -> bool {
        allowed(&entries(), &program(), RULE)
    }

    /// Ours, or one Windows has made for this program after its own question.
    pub fn has_any_entry() -> bool {
        let (entries, exe) = (entries(), program());
        entries.iter().any(|e| e.is_for(&exe)) || !orphans(&entries).is_empty()
    }

    /// Takes away every entry this program has, and what an earlier copy has left behind.
    fn delete_command() -> String {
        let gone: String = orphans(&entries()).iter().map(|app| format!(" & netsh advfirewall firewall delete rule name=\"{RULE}\" program=\"{app}\"")).collect();
        format!("netsh advfirewall firewall delete rule name=all program=\"{}\"{gone}", program())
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
        as_administrator(&format!(
            "{} & netsh advfirewall firewall add rule name=\"{RULE}\" dir=in action=allow program=\"{}\" protocol=TCP localport={} remoteip=localsubnet profile=any",
            delete_command(),
            program(),
            ports(),
        ))
    }

    pub fn forget() -> Result<(), String> {
        // the last command decides whether it worked; what counts is whether anything is left
        as_administrator(&format!("{} & ver > nul", delete_command()))?;
        if has_any_entry() { Err("The entry is still there.".into()) } else { Ok(()) }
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
    if system::is_open() || system::allow().is_ok() {
        return None;
    }
    Some("Windows' firewall may keep your phone out. If Windows asks whether this app may use the network, choose Allow. If nothing asks and the phone does not connect, switch the connection off and on again here and answer Yes.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn prepare() -> Option<String> {
    let active = |service: &str| std::process::Command::new("systemctl").args(["is-active", "--quiet", service]).status().is_ok_and(|s| s.success());
    let (first, last) = PORTS[0];
    if active("firewalld") {
        return Some(format!("A firewall (firewalld) runs on this computer and may keep your phone out. This lets it in: sudo firewall-cmd --add-port={first}-{last}/tcp"));
    }
    let on = std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|text| text.lines().any(|l| l.trim().eq_ignore_ascii_case("enabled=yes")));
    on.then(|| format!("A firewall (ufw) runs on this computer and may keep your phone out. This lets it in: sudo ufw allow {first}:{last}/tcp"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_entries_of_windows() {
        const RULE: &str = "Nuclear Thunder Live (phones in the home network)";
        let exe = r"C:\Users\Łucja\AppData\Local\Nuclear Thunder Live\nuclear-thunder-live.exe";
        let entry = |action: &str, app: &str, name: &str| Entry(format!("v2.31|Action={action}|Active=TRUE|Dir=In|Protocol=6|LPort2_10=8112-8119|App={app}|Name={name}|RA4=LocalSubnet|"));
        assert_eq!(entry("Allow", exe, RULE).get("Name"), RULE);
        assert!(allowed(&[entry("Allow", &exe.to_uppercase(), RULE)], exe, RULE));
        assert!(!allowed(&[entry("Allow", r"D:\other\nuclear-thunder-live.exe", RULE)], exe, RULE), "another copy's");
        assert!(!allowed(&[entry("Allow", exe, "nuclear-thunder-live.exe")], exe, RULE), "Windows' own may only be for some networks");
        assert!(!allowed(&[entry("Allow", exe, RULE), entry("Block", exe, "nuclear-thunder-live.exe")], exe, RULE));
        assert!(!allowed(&[], exe, RULE));
    }

    #[test]
    fn names_the_ports_the_way_windows_reads_them() {
        assert_eq!(ports(), "8112-8119,18112-18115");
    }
}
