//! The app without a window of its own: it runs quietly and shows itself in a tab
//! of the user's browser. For `--browser`, and for systems where no window works.
//! It ends by itself some time after the last tab (or phone) has been closed.

use crate::{appupdate, share, Program};
use std::time::Duration;

const FIRST: Duration = Duration::from_secs(5 * 60);
const LATER: Duration = Duration::from_secs(10 * 60);

/// A copy that already runs only has to be shown.
fn already_there() -> Option<String> {
    use ntl_engine::serve::{PORT, PORTS};
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_millis(400)).build();
    (PORT..PORT + PORTS).map(|port| format!("http://localhost:{port}/")).find(|address| {
        let hello = agent.get(&format!("{address}api/hello")).call().ok().and_then(|r| r.into_string().ok());
        hello.is_some_and(|text| text.contains("\"version\"") && text.contains("\"guest\":false"))
    })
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
        Err(problem) => return eprintln!("{problem}"),
    };
    let address = format!("http://localhost:{port}/");
    println!("Nuclear Thunder Live runs in your browser: {address}\nIt ends by itself after the tab is closed. Ctrl+C ends it now.");
    if let Err(problem) = appupdate::open_path(&address) {
        println!("{problem} Open the address yourself.");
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
