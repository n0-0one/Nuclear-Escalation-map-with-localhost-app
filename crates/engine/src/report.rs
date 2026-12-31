//! A problem report: one ZIP file with everything that is needed to find out
//! what went wrong, made on this computer and sent by nobody but the user.
//!
//! * `report.json`: what the user wrote, the app, the system, what the app
//!   thought of the battle.
//! * `battle.jsonl`: what the game reported in the last minutes (see
//!   `blackbox.rs`), to play the same battle back.
//! * `problems.log`: what the app itself noticed.
//! * The pictures the user added.

use crate::host::Host;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::path::PathBuf;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// GitHub takes files up to 25 MB.
const MOST_BYTES: usize = 24 * 1024 * 1024;
const MOST_PICTURES: usize = 8;

pub struct Reporter {
    pub host: Host,
    /// Where the finished report goes, the first folder that can be written to.
    pub folders: Vec<PathBuf>,
    /// The app and the system, for `report.json`.
    pub about: Box<dyn Fn() -> Value + Send + Sync>,
    /// Files of the app that belong in a report.
    pub files: Vec<PathBuf>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Told {
    kind: String,
    text: String,
    /// What the window knows: its size, the graphics card, recent problems.
    page: Value,
    pictures: Vec<Picture>,
}

#[derive(Deserialize)]
struct Picture {
    name: String,
    /// Base64, as the page reads it.
    data: String,
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

/// What the picture is, by its first bytes; anything else is left out.
fn picture_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        [b'G', b'I', b'F', ..] => Some("gif"),
        _ => None,
    }
}

/// "2026-12-31-1412", for the file's name (UTC).
fn stamp() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = ((s / 86_400) as i64, s % 86_400);
    // civil date from days since 1970 (Howard Hinnant's method)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02}-{:02}{:02}", rest / 3600, rest % 3600 / 60)
}

impl Reporter {
    pub fn command(&self, name: &str, args: &Value) -> Option<Result<Value, String>> {
        (name == "report_save").then(|| self.save(Told::deserialize(args).unwrap_or_default()))
    }

    /// A report without the interface, for when no window opens.
    pub fn save_plain(&self, text: &str) -> Result<Value, String> {
        self.save(Told { kind: "start".into(), text: text.into(), ..Told::default() })
    }

    fn save(&self, told: Told) -> Result<Value, String> {
        let picture = self.host.picture();
        let snapshot = serde_json::to_value(&picture.snapshot).unwrap_or_default();
        let pick = |names: &[&str]| -> Value { names.iter().map(|n| ((*n).to_string(), snapshot[*n].clone())).collect::<serde_json::Map<_, _>>().into() };
        let counts: Value = ["contacts", "units", "convoys", "alerts", "cues", "suspects", "log"].iter().map(|n| ((*n).to_string(), json!(snapshot[*n].as_array().map_or(0, Vec::len)))).collect::<serde_json::Map<_, _>>().into();
        let report = json!({
            "report": 1,
            "kind": told.kind,
            "what_happened": told.text,
            "app": (self.about)(),
            "page": told.page,
            "battle": pick(&["link", "unknown_map", "bounds", "battle", "player", "owners", "diag", "suspects", "log", "settings"]),
            "demo": picture.demo,
            "counts": counts,
        });
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut total = 0;
        let mut names = Vec::new();
        let mut add = |name: String, bytes: &[u8]| -> Result<(), String> {
            total += bytes.len();
            zip.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())?;
            names.push(name);
            Ok(())
        };
        add("report.json".into(), serde_json::to_string_pretty(&report).unwrap_or_default().as_bytes())?;
        let battle = self.host.black_box();
        if !battle.is_empty() {
            add("battle.jsonl".into(), battle.as_bytes())?;
        }
        for file in &self.files {
            if let (Ok(bytes), Some(name)) = (std::fs::read(file), file.file_name().and_then(|n| n.to_str())) {
                add(name.to_string(), &bytes[bytes.len().saturating_sub(512 * 1024)..])?;
            }
        }
        let mut room = MOST_BYTES;
        let (mut number, mut left_out) = (0, 0);
        for picture in told.pictures.iter().take(MOST_PICTURES) {
            let Some((bytes, kind)) = decode(&picture.data).and_then(|b| picture_kind(&b).map(|k| (b, k))) else { continue };
            if bytes.len() > room {
                left_out += 1;
                continue;
            }
            room -= bytes.len();
            number += 1;
            let _ = &picture.name; // names of files can say more than the user wants to tell
            add(format!("picture-{number}.{kind}"), &bytes)?;
        }
        let bytes = zip.finish().map_err(|e| e.to_string())?.into_inner();
        let name = format!("Nuclear-Thunder-Live-report-{}.zip", stamp());
        for folder in &self.folders {
            if std::fs::create_dir_all(folder).is_ok() && std::fs::write(folder.join(&name), &bytes).is_ok() {
                return Ok(json!({ "path": folder.join(&name).display().to_string(), "folder": folder.display().to_string(), "name": name, "bytes": bytes.len(), "files": names, "left_out": left_out }));
            }
        }
        Err("The report could not be saved: no folder can be written to.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_base64_and_knows_pictures() {
        assert_eq!(decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(decode("aGVs\nbG8h").unwrap(), b"hello!");
        assert!(decode("%%").is_none());
        assert_eq!(picture_kind(&decode("iVBORw0KGgo=").unwrap()), Some("png"));
        assert_eq!(picture_kind(b"<svg onload=alert(1)>"), None);
    }

    #[test]
    fn the_name_carries_the_date() {
        let name = stamp();
        assert!(name.len() == 15 && name[..4].parse::<u32>().unwrap() >= 2026, "{name}");
    }
}
