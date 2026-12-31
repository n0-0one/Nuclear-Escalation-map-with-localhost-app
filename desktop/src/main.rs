//! Nuclear Thunder Live - desktop shell.
//!
//! A thin window around the engine: it starts the engine, forwards its
//! snapshots to the interface, serves the data pack to the interface and
//! owns the small always-on-top mini map window.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appupdate;
mod firewall;
mod linux;
mod share;
mod system;
mod tab;
mod uninstall;
mod update;
mod window;

use ntl_engine::host::Host;
use ntl_engine::report::Reporter;
use ntl_engine::serve::Doors;
use ntl_engine::Pack;
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use tauri::http::{Response, StatusCode};
use tauri::{Emitter, Manager};
use window::Windows;

struct App {
    host: Host,
    /// The page for browser tabs and phones.
    doors: Doors,
    windows: Windows,
    portable: bool,
    pack_dir: PathBuf,
    /// Writable folder for downloaded data, settings and recordings.
    data_root: PathBuf,
    pack_source: &'static str,
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "json" => "application/json",
        "webp" => "image/webp",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn respond(status: StatusCode, content_type: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", content_type)
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "no-cache")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

/// Serves one file of the data pack; never anything outside it.
fn serve_pack(pack_dir: &Path, uri_path: &str) -> Response<Vec<u8>> {
    let relative = Path::new(uri_path.trim_start_matches('/'));
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return respond(StatusCode::BAD_REQUEST, "text/plain", Vec::new());
    }
    let file = pack_dir.join(relative);
    match std::fs::read(&file) {
        Ok(bytes) => respond(StatusCode::OK, mime(&file), bytes),
        Err(_) => respond(StatusCode::NOT_FOUND, "text/plain", Vec::new()),
    }
}

// Commands are marked `(async)` so that they run on a worker thread. Plain ones
// run on the thread that draws the window, which then stands still for as long
// as they take; creating a window from one can even lock up the app on Windows.

/// Everything the interface asks of the engine goes through here.
#[tauri::command(async)]
fn engine(state: tauri::State<'_, App>, cmd: String, args: Value) -> Result<Value, String> {
    state.doors.command(&cmd, args)
}

/// Shows the app in a tab of the user's own browser.
#[tauri::command(async)]
fn open_in_browser(window: tauri::WebviewWindow, state: tauri::State<'_, App>) -> Result<String, String> {
    if !state.windows.is_main(window.label()) {
        return Err("Only the main window opens pages.".into());
    }
    let address = share::address(state.doors.open(false, None)?);
    appupdate::open_path(&address)?;
    Ok(address)
}

#[tauri::command(async)]
fn app_info(state: tauri::State<'_, App>) -> Value {
    let program = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.display().to_string()));
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "pack_source": state.pack_source,
        "portable": state.portable,
        "program_folder": program,
        "data_folder": state.data_root.display().to_string(),
    })
}

/// Size of everything in the app's windows; 1 is normal.
#[tauri::command(async)]
fn set_scale(app: tauri::AppHandle, scale: f64) -> Result<(), String> {
    let scale = if scale.is_finite() { scale.clamp(0.5, 3.0) } else { 1.0 };
    for window in app.webview_windows().values() {
        window.set_zoom(scale).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Everything this copy of the app has put on the computer.
fn places(app: &tauri::AppHandle, state: &App) -> Result<uninstall::Places, String> {
    let paths = app.path();
    let portable = appupdate::is_portable();
    // Next to an installed copy a portable one leaves the shared places alone.
    let alone = !portable || !uninstall::installed_copy_exists();
    let link = "Nuclear Thunder Live.lnk";
    let mut shortcuts = Vec::new();
    let mut profile = Vec::new();
    if alone {
        if let Ok(dir) = paths.desktop_dir() {
            shortcuts.push(dir.join(link));
        }
        if let Some(dir) = std::env::var_os("APPDATA") {
            shortcuts.push(PathBuf::from(dir).join(r"Microsoft\Windows\Start Menu\Programs").join(link));
        }
        profile.extend(paths.app_data_dir());
        profile.extend(paths.app_local_data_dir());
        profile.dedup();
    }
    // The browser component of a Linux system names its folders after the program.
    if cfg!(target_os = "linux") {
        profile.extend(paths.app_cache_dir());
        for base in [paths.data_dir(), paths.cache_dir(), paths.config_dir()].into_iter().flatten() {
            profile.push(base.join(linux::PACKAGE));
        }
        profile.retain(|folder| *folder != state.data_root);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let pins = std::env::var_os("APPDATA").map_or(Vec::new(), |dir| {
        let pinned = PathBuf::from(dir).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned");
        ["TaskBar", "StartMenu"].iter().flat_map(|name| uninstall::shortcuts_to(&exe, &pinned.join(name))).collect()
    });
    Ok(uninstall::Places {
        exe,
        portable,
        pins,
        data: state.data_root.clone(),
        profile,
        shortcuts,
        updates: appupdate::download_dir(),
        linux: cfg!(target_os = "linux").then(linux::this_copy),
        browsers: state.windows.browsers(),
    })
}

/// What "Uninstall" would remove, for the user to read first.
#[tauri::command(async)]
fn uninstall_plan(
    app: tauri::AppHandle,
    state: tauri::State<'_, App>,
) -> Result<Vec<uninstall::Item>, String> {
    Ok(uninstall::plan(&places(&app, &state)?))
}

/// Removes the app and everything it ever stored, then closes it.
#[tauri::command(async)]
fn uninstall_everything(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, App>,
) -> Result<(), String> {
    if !state.windows.is_main(window.label()) {
        return Err("Only the main window can uninstall the app.".into());
    }
    let places = places(&app, &state)?;
    // The engine only stops once nothing can go wrong any more: after a failure the app stays usable.
    uninstall::run(&places)?;
    state.host.write_nothing();
    state.host.stop();
    app.exit(0);
    Ok(())
}

/// Opens the program's folder or its data folder in Explorer.
#[tauri::command(async)]
fn open_folder(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, App>,
    which: String,
) -> Result<(), String> {
    if !state.windows.is_main(window.label()) {
        return Err("Only the main window opens folders.".into());
    }
    let folder = match which.as_str() {
        "program" => std::env::current_exe()
            .map_err(|e| e.to_string())?
            .parent()
            .ok_or("Unknown folder")?
            .to_path_buf(),
        "data" => state.data_root.clone(),
        "recordings" => {
            let dir = state.data_root.join("recordings");
            let _ = std::fs::create_dir_all(&dir);
            dir
        }
        _ => return Err("Unknown folder.".into()),
    };
    appupdate::open_path(&folder.display().to_string())
}

fn run_update(pack_dir: &Path, data_root: &Path) -> Result<String, String> {
    match update::update(pack_dir, data_root)? {
        update::Outcome::UpToDate => Ok("Map data is up to date.".into()),
        update::Outcome::NeedsNewerApp => Ok("Newer map data exists but needs a newer version of the app.".into()),
        update::Outcome::Downloaded { game_version } => Ok(format!("New map data for game version {game_version} was downloaded. Restart the app to use it.")),
    }
}

#[tauri::command]
async fn update_data(state: tauri::State<'_, App>) -> Result<String, String> {
    let (pack_dir, data_root) = (state.pack_dir.clone(), state.data_root.clone());
    tauri::async_runtime::spawn_blocking(move || run_update(&pack_dir, &data_root))
        .await
        .map_err(|e| e.to_string())?
}

/// Starts the app again, for example to use freshly downloaded map data.
#[tauri::command(async)]
fn restart_app(window: tauri::WebviewWindow, app: tauri::AppHandle, state: tauri::State<'_, App>) {
    if state.windows.is_main(window.label()) {
        app.restart();
    }
}

#[tauri::command]
async fn app_update_check(window: tauri::WebviewWindow, state: tauri::State<'_, App>) -> Result<appupdate::Check, String> {
    if !state.windows.is_main(window.label()) {
        return Err("Only the main window checks for updates.".into());
    }
    let data_root = state.data_root.clone();
    tauri::async_runtime::spawn_blocking(move || appupdate::check(&data_root))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn app_update_install(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, App>,
) -> Result<String, String> {
    if !state.windows.is_main(window.label()) {
        return Err("Only the main window installs updates.".into());
    }
    let (data_root, teller) = (state.data_root.clone(), app.clone());
    let message = tauri::async_runtime::spawn_blocking(move || {
        appupdate::install(&data_root, &|percent| {
            let _ = teller.emit("app-update-progress", percent);
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Err(problem) = &message {
        state.windows.note(&format!("Update: {problem}"));
        return message;
    }
    // Give the window a moment to show the message, then make way for the installer.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1200));
        app.exit(0);
    });
    message
}

/// Opens the form for problem reports, with what the user has written already in it.
#[tauri::command(async)]
fn open_report_form(window: tauri::WebviewWindow, state: tauri::State<'_, App>, title: String, details: String) -> Result<(), String> {
    if !state.windows.is_main(window.label()) {
        return Err("Only the main window opens pages.".into());
    }
    appupdate::open_report_form(&title, &details)
}

/// Shows a finished report in its folder.
#[tauri::command(async)]
fn show_report(window: tauri::WebviewWindow, state: tauri::State<'_, App>, path: String) -> Result<(), String> {
    let file = Path::new(&path);
    let ours = file.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("Nuclear-Thunder-Live-report-") && n.ends_with(".zip"));
    if !state.windows.is_main(window.label()) || !ours || !file.is_file() {
        return Err("There is no such report.".into());
    }
    appupdate::show_file(file)
}

/// Opens the page of the newest version, for when the app cannot install it itself.
#[tauri::command(async)]
fn open_release_page(window: tauri::WebviewWindow, state: tauri::State<'_, App>) -> Result<(), String> {
    if !state.windows.is_main(window.label()) {
        return Err("Only the main window opens pages.".into());
    }
    appupdate::open_release_page()
}

/// The page's sign of life (see `window.rs`).
#[tauri::command(async)]
fn alive(window: tauri::WebviewWindow, state: tauri::State<'_, App>) {
    state.windows.sign_of_life(window.label());
    if cfg!(target_os = "linux") {
        linux::alive(&state.data_root);
    }
}

#[tauri::command(async)]
fn report_problem(state: tauri::State<'_, App>, what: String) {
    state.windows.note(&what);
}

#[tauri::command(async)]
fn recent_problems(state: tauri::State<'_, App>) -> Vec<String> {
    state.windows.recent_problems()
}

/// Shows, hides or (un)locks the mini map window. Only the main window may ask.
#[tauri::command(async)]
fn overlay(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, App>,
    action: String,
) -> Result<(), String> {
    if !state.windows.is_main(window.label()) {
        return Err("Only the main window controls the mini map.".into());
    }
    match action.as_str() {
        "locked" => state.windows.mini_map_locked.store(true, Relaxed),
        "show" | "unlocked" => state.windows.mini_map_locked.store(false, Relaxed),
        _ => {}
    }
    let existing = app.get_webview_window(window::MINI_MAP);
    match (action.as_str(), existing) {
        ("show", Some(overlay)) => {
            overlay
                .set_ignore_cursor_events(false)
                .map_err(|e| e.to_string())?;
            overlay.show().map_err(|e| e.to_string())
        }
        ("show", None) => window::open_mini_map(&app).map(|_| ()).map_err(|e| e.to_string()),
        ("hide", Some(overlay)) => overlay.hide().map_err(|e| e.to_string()),
        ("locked", Some(overlay)) => overlay
            .set_ignore_cursor_events(true)
            .map_err(|e| e.to_string()),
        ("unlocked", Some(overlay)) => overlay
            .set_ignore_cursor_events(false)
            .map_err(|e| e.to_string()),
        (_, None) => Ok(()),
        _ => Err("Unknown mini map action.".into()),
    }
}

/// Picks the data pack to use: a downloaded one when it is valid and newer
/// than the one that shipped with the app, otherwise the shipped one.
fn choose_pack(
    bundled: &Path,
    data_root: &Path,
) -> Result<(Arc<Pack>, PathBuf, &'static str), String> {
    let downloaded = data_root.join("pack");
    let newer = match (
        update::read_manifest(&downloaded),
        update::read_manifest(bundled),
    ) {
        (Some(d), Some(b)) => d.generated > b.generated,
        (Some(_), None) => true,
        _ => false,
    };
    if newer {
        if let Ok(pack) = Pack::load(&downloaded) {
            return Ok((Arc::new(pack), downloaded, "downloaded"));
        }
    }
    let pack = Pack::load(bundled).map_err(|e| e.to_string())?;
    Ok((Arc::new(pack), bundled.to_path_buf(), "built-in"))
}

/// A portable copy keeps everything in a `user-data` folder next to the
/// program, so the whole app lives in one folder. Installed copies (and a
/// portable copy in a folder it cannot write to) use the usual AppData folder.
fn portable_root() -> Option<PathBuf> {
    if cfg!(debug_assertions) || !appupdate::is_portable() || cfg!(target_os = "linux") {
        return None;
    }
    let dir = std::env::current_exe().ok()?.parent()?.join("user-data");
    std::fs::create_dir_all(&dir).ok()?;
    let probe = dir.join(".write-test");
    std::fs::write(&probe, b"ok").ok()?;
    let _ = std::fs::remove_file(&probe);
    Some(dir)
}

/// The app without its window: where its things are.
struct Parts {
    pack: Arc<Pack>,
    pack_dir: PathBuf,
    pack_source: &'static str,
    /// Writable folder for downloaded data, settings and recordings.
    data_root: PathBuf,
    /// Everything stays in the program's own folder.
    portable: bool,
}

impl Parts {
    fn find(context: &tauri::Context) -> Result<Parts, String> {
        let resources = tauri::utils::platform::resource_dir(context.package_info(), &tauri::Env::default()).unwrap_or_default();
        // Development runs keep the pack at the repository root.
        let bundled = [resources.join("data"), PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data")]
            .into_iter()
            .find(|dir| dir.join("core.json").exists())
            .ok_or("The app's map data is missing. Please reinstall.")?;
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let profile = if cfg!(target_os = "windows") {
            std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
        } else {
            std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".local/share"))
        };
        let appdata = profile.join(&context.config().identifier);
        let own_folder = portable_root();
        let data_root = own_folder.clone().unwrap_or_else(|| appdata.clone());
        let _ = std::fs::create_dir_all(&data_root);
        appupdate::cleanup_previous(&data_root);
        update::activate(&data_root);
        // Moving from the installed version: bring the settings along once.
        if own_folder.is_some() && !data_root.join("settings.json").exists() {
            let _ = std::fs::copy(appdata.join("settings.json"), data_root.join("settings.json"));
        }
        let (pack, pack_dir, pack_source) = choose_pack(&bundled, &data_root)?;
        Ok(Parts { pack, pack_dir, pack_source, data_root, portable: own_folder.is_some() })
    }

    /// Starts following the game.
    fn start(&self, on_snapshot: impl Fn(&str) + Send + 'static) -> (Host, Reporter) {
        let root = &self.data_root;
        let host = Host::start(self.pack.clone(), Some(root.join("settings.json")), Some(root.join("recordings")), None, on_snapshot);
        let (portable, source, about_root) = (self.portable, self.pack_source, root.clone());
        let home = std::env::var_os(if cfg!(target_os = "windows") { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        let folders: Vec<PathBuf> = home.iter().flat_map(|h| [h.join("Downloads"), h.join("Desktop")]).filter(|f| f.is_dir()).chain([root.join("reports")]).collect();
        let reporter = Reporter {
            host: host.clone(),
            home,
            folders,
            about: Box::new(move || system::about(portable, &about_root, source)),
            files: vec![root.join("problems.log"), root.join("app.log"), root.join("start.json")],
        };
        (host, reporter)
    }
}

struct Program {
    context: tauri::Context,
    parts: Parts,
}

const HELP: &str = "Nuclear Thunder Live - live map for War Thunder's Nuclear Escalation

  --browser         no window: open the map in a tab of your browser
  --safe            Linux: start in a safer way if the window stays white or crashes
  --window          Linux: forget that and start as usual
  --report [text]   write a problem report into your Downloads folder, without opening anything
  --update          install the newest version, for when no window opens
  --version         say which version this is";

/// A problem report without any window, for when none opens.
fn report(parts: &Parts, text: &str) {
    let (host, reporter) = parts.start(|_| {});
    // a moment to look at the game, if it runs
    std::thread::sleep(std::time::Duration::from_secs(4));
    match reporter.save_plain(if text.is_empty() { "Made with --report." } else { text }) {
        Ok(done) => {
            println!("The report is here: {}", done["path"].as_str().unwrap_or(""));
            println!("Drag it into a new issue: https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/issues/new?template=problem.yml");
            let _ = appupdate::show_file(Path::new(done["path"].as_str().unwrap_or("")));
        }
        Err(problem) => eprintln!("{problem}"),
    }
    host.stop();
}

/// Says why nothing opens. On Windows there is no console that would show it.
fn complain(problem: &str) {
    #[cfg(target_os = "windows")]
    {
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
        // SAFETY: the text lives until the user has closed the message.
        unsafe { MessageBoxW(None, &HSTRING::from(problem), w!("Nuclear Thunder Live"), MB_ICONERROR) };
    }
    eprintln!("{problem}");
}

/// The Update button for the terminal. Returns the program's exit code.
fn update(data_root: &Path) -> i32 {
    let found = match appupdate::check(data_root) {
        Ok(found) => found,
        Err(problem) => {
            eprintln!("{problem}");
            return 1;
        }
    };
    if !found.newer {
        println!("{} is the newest version.", found.current);
        return 0;
    }
    println!("This is {}, the newest version is {}. Downloading it...", found.current, found.latest);
    match appupdate::install(data_root, &|_| {}) {
        Ok(done) => {
            println!("{done}");
            0
        }
        Err(problem) => {
            eprintln!("{problem}");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    if has("--version") {
        return println!("{}", env!("CARGO_PKG_VERSION"));
    }
    if has("--help") || has("-h") {
        return println!("{HELP}");
    }
    let context = tauri::generate_context!();
    let parts = match Parts::find(&context) {
        Ok(parts) => parts,
        Err(problem) => {
            complain(&problem);
            std::process::exit(1);
        }
    };
    if let Some(at) = args.iter().position(|a| a == "--report") {
        return report(&parts, &args[at + 1..].join(" "));
    }
    if has("--update") {
        std::process::exit(update(&parts.data_root));
    }
    let program = Program { context, parts };
    // Without Windows' browser component there can be no window, but the user has a browser.
    if has("--browser") || (cfg!(target_os = "windows") && tauri::webview_version().is_err()) {
        return tab::run(program);
    }
    #[cfg(target_os = "linux")]
    {
        let root = &program.parts.data_root;
        if has("--window") {
            linux::forget(root);
        }
        let screen = ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|n| std::env::var_os(n).is_some_and(|v| !v.is_empty()));
        if !screen || linux::prepare(root, has("--safe")) == linux::TAB_ONLY {
            return tab::run(program);
        }
    }
    if let Err(problem) = window(program) {
        eprintln!("The app window could not be created: {problem}");
        #[cfg(target_os = "linux")]
        {
            // the browser component is missing or broken: the user's own browser can do it too
            let context = tauri::generate_context!();
            if let Ok(parts) = Parts::find(&context) {
                return tab::run(Program { context, parts });
            }
        }
        std::process::exit(1);
    }
}

/// The app in its own window.
fn window(program: Program) -> tauri::Result<()> {
    let Program { context, parts } = program;
    let opened = std::time::Instant::now();
    let root = parts.data_root.clone();
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("pack", |context, request, responder| {
            let pack_dir = context.app_handle().try_state::<App>().map(|state| state.pack_dir.clone());
            // The map pictures are several megabytes: read them off the window's thread.
            std::thread::spawn(move || {
                responder.respond(match pack_dir {
                    Some(dir) => serve_pack(&dir, request.uri().path()),
                    None => respond(StatusCode::SERVICE_UNAVAILABLE, "text/plain", Vec::new()),
                });
            });
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let emitter = handle.clone();
            let (host, mut reporter) = parts.start(move |snapshot| {
                let _ = emitter.emit("snapshot", snapshot);
            });
            // where the system says that downloads go
            reporter.folders.splice(0..0, app.path().download_dir());
            // Test hook: start in the demo battle (used by the automated start-up check).
            if let Ok(level) = std::env::var("NTL_DEMO") {
                let _ = host.command("demo_start", json!({ "level": level, "speed": 10.0 }));
            }
            let Parts { pack_dir, data_root, portable, pack_source, .. } = parts;
            let assets = handle.clone();
            let files = Box::new(move |name: &str| assets.asset_resolver().get(name.to_string()).map(|asset| (asset.bytes, asset.mime_type)));
            let doors = share::start(files, host.clone(), &pack_dir, &data_root, reporter);
            app.manage(App {
                host,
                doors,
                windows: Windows::new(portable.then(|| data_root.join("webview")), &data_root),
                portable,
                pack_dir: pack_dir.clone(),
                data_root: data_root.clone(),
                pack_source,
            });

            // The main window is created here (not in tauri.conf.json) so a
            // portable copy can keep its browser data in its own folder too.
            window::write_down_crashes(&handle);
            window::open_main(&handle)?;
            window::watch(handle.clone());
            appupdate::watch(handle, pack_dir, data_root);
            Ok(())
        })
        .on_window_event(move |window, event| {
            // Closing the main window ends the app, mini map included.
            let Some(state) = window.app_handle().try_state::<App>() else { return };
            match event {
                tauri::WindowEvent::Destroyed if state.windows.is_main(window.label()) => {
                    linux::closed(&root, opened.elapsed());
                    state.doors.stop();
                    state.host.stop();
                    window.app_handle().exit(0);
                }
                tauri::WindowEvent::Focused(true) => state.windows.focused(window),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            engine,
            open_in_browser,
            app_info,
            update_data,
            overlay,
            restart_app,
            set_scale,
            uninstall_plan,
            uninstall_everything,
            app_update_check,
            app_update_install,
            open_release_page,
            open_report_form,
            show_report,
            alive,
            report_problem,
            recent_problems,
            open_folder
        ])
        .run(context)
}
