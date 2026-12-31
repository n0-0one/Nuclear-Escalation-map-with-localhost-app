//! The app outside its own window: in a browser tab on this computer, and on
//! phones and tablets in the same Wi-Fi (see the engine's `serve.rs`).

use crate::firewall;
use ntl_engine::host::Host;
use ntl_engine::report::Reporter;
use ntl_engine::serve::{Around, Doors, Files, Memory};
use std::path::Path;

const FILE: &str = "share.json";

/// The page on this computer. Not "localhost": browsers first look for that in the
/// newer kind of network, where nobody answers, and on Windows that takes a while.
pub fn address(port: u16) -> String {
    format!("http://127.0.0.1:{port}/")
}

/// `files` hands out the interface that is built into the program.
pub fn start(files: Files, host: Host, pack_dir: &Path, data_root: &Path, reporter: Reporter) -> Doors {
    let file = data_root.join(FILE);
    let memory: Memory = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let around = Around {
        prepare: Box::new(firewall::prepare),
        remember: Box::new(move |memory| {
            let _ = std::fs::write(&file, serde_json::to_vec_pretty(memory).unwrap_or_default());
        }),
        more: Box::new(move |name, args| reporter.command(name, args)),
    };
    let doors = Doors::new(host, files, pack_dir.to_path_buf(), env!("CARGO_PKG_VERSION"), Some(memory.key), around);
    if memory.open {
        // The phone of the last time finds the app where it was.
        let doors = doors.clone();
        std::thread::spawn(move || doors.open(true, (memory.port > 0).then_some(memory.port)));
    }
    doors
}
