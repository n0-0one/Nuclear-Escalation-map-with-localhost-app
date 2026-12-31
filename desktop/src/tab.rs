//! The app without a window of its own: it runs quietly and shows itself in a tab
//! of the user's browser. For `--browser`, and for systems where no window works.
//! It ends by itself some time after the last tab (or phone) has been closed.

use crate::{appupdate, share, Program};
use std::time::Duration;

const FIRST: Duration = Duration::from_secs(5 * 60);
const LATER: Duration = Duration::from_secs(10 * 60);

/// A copy that already runs only has to be shown.
fn already_there() -> Option<String> {
    let ask = |port: u16| {
        std::thread::spawn(move || {
            let address = format!("http://localhost:{port}/");
            let hello = ureq::AgentBuilder::new().timeout(Duration::from_millis(700)).build().get(&format!("{address}api/hello")).call().ok()?.into_string().ok()?;
            (hello.contains("\"version\"") && hello.contains("\"guest\":false")).then_some(address)
        })
    };
    // all at once: Windows takes its time to say that nobody is there
    let asked: Vec<_> = ntl_engine::serve::ports().map(ask).collect();
    asked.into_iter().find_map(|thread| thread.join().ok().flatten())
}

pub fn run(program: Program) {
    if let Some(address) = already_there() {
        println!("It is already running: {address}");
        let _ = appupdate::open_path(&address);
        return;
    }
    let context: &'static tauri::Context<tauri::Wry> = Box::leak(Box::new(program.context));
    let files = Box::new(|name: &str| {
        let bytes = context.assets().get(&name.into())?;
        Some((bytes.into_owned(), ntl_engine::serve::mime(name).to_string()))
    });
    let (host, reporter) = program.parts.start(|_| {});
    let doors = share::start(files, host.clone(), &program.parts.pack_dir, &program.parts.data_root, reporter);
    let port = match doors.open(false, None) {
        Ok(port) => port,
        Err(problem) => return crate::complain(&problem),
    };
    let address = format!("http://localhost:{port}/");
    println!("Nuclear Thunder Live runs in your browser: {address}\nIt ends by itself after the tab is closed. Ctrl+C ends it now.");
    if appupdate::open_path(&address).is_err() {
        crate::complain(&format!("Open this address in your browser: {address}"));
    }
    let mut most = FIRST;
    loop {
        std::thread::sleep(Duration::from_secs(5));
        let quiet = doors.quiet_for();
        if quiet < Duration::from_secs(30) {
            most = LATER;
        }
        if quiet > most {
            break;
        }
    }
    doors.stop();
    host.stop();
}
