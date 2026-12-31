//! The app's windows, and what happens when one of them fails.
//!
//! What a window shows is drawn by WebView2, a browser component of Windows that
//! runs in processes of its own. When one of them ends (the graphics driver
//! restarts, memory runs out next to the game), the window would stay black or
//! white for good. So:
//!
//! * graphics process gone: the page is told to draw everything again;
//! * page gone:             the page is loaded again;
//! * browser gone:          the window is opened again in the same place.
//!
//! Windows reports most of these. For the rest the page gives a sign of life
//! every two seconds, and a window that stops doing so is helped as well. The
//! battle is not affected by any of this: the engine runs in the app itself.
//!
//! This may happen in the middle of a fight, so a window that comes back never
//! takes the focus away from the game and stays behind it if it was behind it.

use crate::App;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// All windows share one browser, so all of them need the same switches. The
/// first three and the last are Tauri's own. `CalculateNativeWinOcclusion` makes
/// the browser throw away a window's content while the game covers it, and what
/// comes back afterwards is sometimes only a white or black window.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --autoplay-policy=no-user-gesture-required";
/// Colour of a window before anything is drawn: the app's own background, not white.
const BACKGROUND: Color = Color(16, 16, 18, 255);
const TITLE: &str = "Nuclear Thunder Live";
pub const MINI_MAP: &str = "overlay";
/// Set for a copy that restarted itself because its window could not be helped.
const RESTARTED: &str = "NTL_RESTARTED";
const LOG_LIMIT: u64 = 48 * 1024;

/// How long the first sign of life may take: a cold start next to a running game ...
const COLD_START: Duration = Duration::from_secs(45);
/// ... and a window that was opened or loaded again.
const WARM_START: Duration = Duration::from_secs(20);

pub struct Windows {
    /// Where the browser keeps its data (portable copies only).
    data_dir: Option<PathBuf>,
    log: PathBuf,
    writing: Mutex<()>,
    state: Mutex<State>,
    /// Windows refused our switches (see [`build`]).
    plain: AtomicBool,
    /// The mini map lets clicks through.
    pub mini_map_locked: AtomicBool,
    /// A window that replaced a maximized one waits for the user before it is maximized too.
    maximize_later: AtomicBool,
    /// The processes of the browser component that have drawn our windows (Windows only).
    browsers: Mutex<Vec<u32>>,
}

struct State {
    /// Label of the main window in use. A window that takes its place gets a new one.
    main: String,
    opened: u32,
    /// When the page last said that it works, and whether it has since it was opened.
    sign: Instant,
    heard: bool,
    /// How long to wait for the first sign.
    grace: Duration,
    /// The window is being helped right now; when that last happened; how often since it last worked.
    helping: bool,
    helped: Option<Instant>,
    tries: u32,
}

/// What is wrong with a window.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Failure {
    Graphics,
    Page,
    Browser,
    /// Nobody reported anything, but the page does not answer any more.
    Silent,
}

/// What to do about it.
#[derive(Debug, PartialEq)]
enum Remedy {
    Reload,
    Replace,
    RestartApp,
    /// Trying again would only make it worse.
    Nothing,
}

/// `tries`: how often the window was helped since it last worked.
fn remedy(failure: Failure, tries: u32, restarted_before: bool) -> Remedy {
    match (failure, tries) {
        (Failure::Page | Failure::Silent, 0) => Remedy::Reload,
        (_, 0 | 1) => Remedy::Replace,
        (_, 2) if !restarted_before => Remedy::RestartApp,
        _ => Remedy::Nothing,
    }
}

impl Windows {
    pub fn new(data_dir: Option<PathBuf>, data_root: &Path) -> Self {
        Windows {
            data_dir,
            log: data_root.join("problems.log"),
            writing: Mutex::new(()),
            state: Mutex::new(State {
                main: "main".into(),
                opened: 0,
                sign: Instant::now(),
                heard: false,
                grace: COLD_START,
                helping: false,
                helped: None,
                tries: 0,
            }),
            plain: AtomicBool::new(false),
            mini_map_locked: AtomicBool::new(false),
            maximize_later: AtomicBool::new(false),
            browsers: Mutex::new(Vec::new()),
        }
    }

    /// Process ids of the browsers behind our windows. One can outlive the app by a
    /// minute and keeps its files to itself for so long.
    pub fn browsers(&self) -> Vec<u32> {
        self.browsers.lock().unwrap().clone()
    }

    pub fn is_main(&self, label: &str) -> bool {
        self.state.lock().unwrap().main == label
    }

    pub fn sign_of_life(&self, label: &str) {
        let mut state = self.state.lock().unwrap();
        if state.main == label {
            state.sign = Instant::now();
            state.heard = true;
            if state.helped.is_none_or(|at| at.elapsed() > Duration::from_secs(30)) {
                state.tries = 0;
            }
        }
    }

    /// The user has come back to a window: now it may take its full size.
    pub fn focused(&self, window: &tauri::Window) {
        if self.is_main(window.label()) && self.maximize_later.swap(false, Relaxed) {
            let _ = window.show();
            let _ = window.maximize();
        }
    }

    /// Writes a problem down, for "Copy diagnostics". The file stays on this computer.
    pub fn note(&self, what: &str) {
        let _one_at_a_time = self.writing.try_lock();
        let old = std::fs::read_to_string(&self.log).unwrap_or_default();
        let kept = if old.len() as u64 > LOG_LIMIT {
            let half = old.lines().skip(old.lines().count() / 2);
            half.collect::<Vec<_>>().join("\n") + "\n"
        } else {
            old
        };
        let line: String = what.chars().filter(|c| !c.is_control()).take(500).collect();
        let _ = std::fs::File::create(&self.log)
            .and_then(|mut file| write!(file, "{kept}{} {} {line}\n", utc_now(), env!("CARGO_PKG_VERSION")));
    }

    pub fn recent_problems(&self) -> Vec<String> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(25)..].iter().map(|l| l.to_string()).collect()
    }
}

/// Windows, when it shuts down, and the installer of a new version ask the app to
/// close. The window library (tao) cannot do that in the moment it is opening a
/// window and would crash instead, with this message.
fn asked_to_close(crash: &str) -> bool {
    crash.contains("event handler is re-entrant")
}

/// Closes the app without tidying up, which is not possible in the middle of opening a window.
fn close_at_once() -> ! {
    #[cfg(windows)]
    // SAFETY: ends this very process
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0)
}

/// "2026-12-31 08:15:02", in UTC.
fn utc_now() -> String {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = ((seconds / 86_400) as i64, seconds % 86_400);
    // civil date from the number of days since 1970 (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

/// From now on a crash of the app itself is written down as well, with its place in the code.
pub fn write_down_crashes(app: &AppHandle) {
    let (app, usual) = (app.clone(), std::panic::take_hook());
    std::panic::set_hook(Box::new(move |crash| {
        if asked_to_close(&crash.to_string()) {
            close_at_once();
        }
        if let Some(state) = app.try_state::<App>() {
            state.windows.note(&format!("Crash: {crash}"));
        }
        usual(crash);
    }));
}

fn windows(app: &AppHandle) -> tauri::State<'_, App> {
    app.state::<App>()
}

type Builder<'a> = WebviewWindowBuilder<'a, tauri::Wry, AppHandle>;

/// Opens a window. Windows refuses while a copy of the app that uses other browser
/// switches is still open, and right after an update the old version is, for a
/// moment. So this waits for it, and does without the switches if it stays.
fn build(app: &AppHandle, label: &str, page: &str, dress: impl Fn(Builder<'_>) -> Builder<'_>) -> tauri::Result<WebviewWindow> {
    let state = windows(app);
    let mut tries = 0;
    loop {
        let plain = state.windows.plain.load(Relaxed);
        let mut builder = dress(WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into())));
        if !plain {
            builder = builder.additional_browser_args(BROWSER_ARGS);
        }
        if let Some(dir) = &state.windows.data_dir {
            builder = builder.data_directory(dir.clone());
        }
        match builder.build() {
            Ok(window) => {
                guard(&window);
                return Ok(window);
            }
            Err(_) if tries < 15 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(600));
            }
            Err(error) if !plain => {
                state.windows.note(&format!("Opened a window without the usual switches ({error})"));
                state.windows.plain.store(true, Relaxed);
            }
            Err(error) => return Err(error),
        }
    }
}

fn main_window(builder: Builder<'_>) -> Builder<'_> {
    builder
        .title(TITLE)
        .inner_size(1500.0, 920.0)
        .min_inner_size(980.0, 600.0)
        .background_color(BACKGROUND)
        // pictures dragged into a problem report belong to the page, not to the window
        .disable_drag_drop_handler()
}

/// Opens the main window when the app starts.
pub fn open_main(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    // a copy that had to restart itself does not know what the user is doing now
    let focus = std::env::var_os(RESTARTED).is_none();
    build(app, "main", "index.html", |builder| main_window(builder).focused(focus))
}

/// Opens the mini map window.
pub fn open_mini_map(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = build(app, MINI_MAP, "index.html?overlay=1", |builder| {
        builder
            .title("Nuclear Thunder Live - mini map")
            .inner_size(300.0, 340.0)
            .min_inner_size(200.0, 230.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
    })?;
    if windows(app).windows.mini_map_locked.load(Relaxed) {
        let _ = window.set_ignore_cursor_events(true);
    }
    Ok(window)
}

/// Asks Windows to report when something behind this window ends.
#[cfg(windows)]
fn guard(window: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    };
    let (app, label) = (window.app_handle().clone(), window.label().to_string());
    let owner = app.clone();
    let _ = window.with_webview(move |view| {
        let handler = webview2_com::ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(args) = args {
                // SAFETY: plain call into WebView2 with a place for its answer
                unsafe { args.ProcessFailedKind(&mut kind)? };
            }
            // Others are helpers the browser starts again by itself, or a page that is
            // only slow: the signs of life tell when it is more than that.
            let failure = match kind {
                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Failure::Browser,
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Failure::Page,
                COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => Failure::Graphics,
                _ => return Ok(()),
            };
            let (app, label) = (app.clone(), label.clone());
            // not here: this is the thread that draws the windows
            std::thread::spawn(move || help(&app, &label, failure));
            Ok(())
        }));
        let (mut token, mut browser) = (0, 0);
        // SAFETY: the handler is kept alive by WebView2 for as long as the window exists
        unsafe {
            if let Ok(core) = view.controller().CoreWebView2() {
                let _ = core.add_ProcessFailed(&handler, &mut token);
                let _ = core.BrowserProcessId(&mut browser);
            }
        }
        if let Some(state) = owner.try_state::<App>().filter(|_| browser != 0) {
            let mut known = state.windows.browsers.lock().unwrap();
            if !known.contains(&browser) {
                known.push(browser);
            }
        }
    });
}
#[cfg(not(windows))]
fn guard(_: &WebviewWindow) {}

/// Gets a window going again.
fn help(app: &AppHandle, label: &str, failure: Failure) {
    let state = windows(app);
    if failure == Failure::Graphics {
        // The page notices by itself as a rule; this is for when it does not.
        std::thread::sleep(Duration::from_millis(1200));
        let _ = app.emit("graphics-lost", ());
        return;
    }
    if label == MINI_MAP {
        state.windows.note(&format!("Mini map: {failure:?} failed"));
        if let Some(window) = app.get_webview_window(label) {
            if failure == Failure::Browser || window.reload().is_err() {
                let _ = reopen_mini_map(app, &window);
            }
        }
        return;
    }
    let tries = {
        let mut state = state.windows.state.lock().unwrap();
        if state.main != label || state.helping {
            return; // a window that has already been replaced, or is about to be
        }
        state.helping = true;
        state.helped = Some(Instant::now());
        state.tries += 1;
        state.tries - 1
    };
    let what = remedy(failure, tries, std::env::var_os(RESTARTED).is_some());
    if what != Remedy::Nothing || tries < 4 {
        state.windows.note(&format!("Main window: {failure:?} failed (try {}): {what:?}", tries + 1));
    }
    let result = match (what, app.get_webview_window(label)) {
        (Remedy::Reload, Some(window)) => window.reload().or_else(|_| replace_main(app, &window)),
        (Remedy::Replace, Some(window)) => replace_main(app, &window),
        (Remedy::RestartApp, _) => {
            std::env::set_var(RESTARTED, "1");
            app.restart();
        }
        _ => Ok(()),
    };
    if let Err(error) = result {
        state.windows.note(&format!("The window could not be opened again: {error}"));
    }
    let mut state = state.windows.state.lock().unwrap();
    state.helping = false;
    // the page gets its time to come back before it is missed again
    state.sign = Instant::now();
    state.heard = false;
    state.grace = WARM_START;
}

/// Opens a new main window where the old one is, then closes the old one.
fn replace_main(app: &AppHandle, old: &WebviewWindow) -> tauri::Result<()> {
    let state = windows(app);
    while old.is_minimized().unwrap_or(false) {
        // nobody is looking; and a minimized window does not know its place
        std::thread::sleep(Duration::from_millis(300));
    }
    let label = {
        let mut state = state.windows.state.lock().unwrap();
        state.opened += 1;
        format!("main-{}", state.opened)
    };
    let (focused, maximized) = (old.is_focused().unwrap_or(false), old.is_maximized().unwrap_or(false));
    let (place, size) = (old.outer_position(), old.inner_size());
    // unseen until it is exactly where the old one is
    let window = build(app, &label, "index.html", |builder| main_window(builder).focused(focused).visible(false))?;
    if let (Ok(place), Ok(size)) = (place, size) {
        if size.width > 300 && size.height > 200 {
            // the screen first (it may be scaled differently), then the size
            let _ = window.set_position(place);
            let _ = window.set_size(size);
            let _ = window.set_position(place);
        }
    }
    if focused {
        if maximized {
            let _ = window.maximize();
        }
        let _ = window.show();
        let _ = window.set_focus();
    } else {
        // Somebody is playing. Maximizing would bring it to the front, so that waits until they come back.
        state.windows.maximize_later.store(maximized, Relaxed);
        show_behind(&window, old);
    }
    // From now on the old window may close without ending the app.
    state.windows.state.lock().unwrap().main = label;
    old.destroy()
}

/// Shows a window right behind another one, without touching the focus.
#[cfg(windows)]
fn show_behind(window: &WebviewWindow, front: &WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW};
    let shown = match (window.hwnd(), front.hwnd()) {
        // SAFETY: both handles belong to windows of this app that still exist
        (Ok(window), Ok(front)) => unsafe {
            SetWindowPos(window, Some(front), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW).is_ok()
        },
        _ => false,
    };
    if !shown {
        let _ = window.show();
    }
}
#[cfg(not(windows))]
fn show_behind(window: &WebviewWindow, _: &WebviewWindow) {
    let _ = window.show();
}

fn reopen_mini_map(app: &AppHandle, old: &WebviewWindow) -> tauri::Result<()> {
    let (visible, place, size) = (old.is_visible().unwrap_or(false), old.outer_position(), old.inner_size());
    old.destroy()?;
    for _ in 0..30 {
        if app.get_webview_window(MINI_MAP).is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if visible {
        let window = open_mini_map(app)?;
        if let (Ok(place), Ok(size)) = (place, size) {
            let _ = window.set_position(place);
            let _ = window.set_size(size);
        }
    }
    Ok(())
}

/// How long the main window may be silent before it is helped.
/// `may_be_hidden`: the browser may take a covered window for a hidden one, and
/// lets hidden pages do something only once a minute (see [`BROWSER_ARGS`]).
fn patience(focused: bool, may_be_hidden: bool) -> Duration {
    Duration::from_secs(match (focused, may_be_hidden) {
        (true, _) => 12,
        // on the second screen, while the game takes all it can get
        (false, false) => 30,
        (false, true) => 200,
    })
}

/// Watches the signs of life for as long as the app runs.
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        const EVERY: Duration = Duration::from_secs(2);
        loop {
            let before = Instant::now();
            std::thread::sleep(EVERY);
            let state = windows(&app);
            if before.elapsed() > EVERY * 4 {
                // the computer was asleep, and so was the page
                state.windows.state.lock().unwrap().sign = Instant::now();
                continue;
            }
            let (label, silent, heard, grace) = {
                let state = state.windows.state.lock().unwrap();
                (state.main.clone(), state.sign.elapsed(), state.heard, state.grace)
            };
            if silent < patience(true, false) {
                continue;
            }
            let Some(window) = app.get_webview_window(&label) else { continue };
            if window.is_minimized().unwrap_or(false) {
                // nobody is looking, and the page hardly gets to do anything
                state.windows.state.lock().unwrap().sign = Instant::now();
                continue;
            }
            let allowed = if heard {
                patience(window.is_focused().unwrap_or(false), state.windows.plain.load(Relaxed))
            } else {
                grace
            };
            if silent > allowed {
                help(&app, &label, Failure::Silent);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_problems_down_and_keeps_the_file_small() {
        let root = std::env::temp_dir().join(format!("ntl-problems-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let windows = Windows::new(None, &root);
        assert!(windows.recent_problems().is_empty());
        for n in 0..400 {
            windows.note(&format!("problem {n} {}\nsecond line", "x".repeat(300)));
        }
        let recent = windows.recent_problems();
        assert_eq!(recent.len(), 25);
        assert!(recent[24].contains("problem 399") && recent[24].contains("second line"), "one line each");
        assert!(std::fs::metadata(root.join("problems.log")).unwrap().len() < LOG_LIMIT * 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_the_window_in_use_counts() {
        let windows = Windows::new(None, Path::new("."));
        assert!(windows.is_main("main") && !windows.is_main("main-1"));
        windows.sign_of_life("main-1");
        assert!(!windows.state.lock().unwrap().heard);
        windows.sign_of_life("main");
        assert!(windows.state.lock().unwrap().heard);
    }

    #[test]
    fn waits_longer_when_the_page_may_not_answer() {
        let (front, second_screen, hidden) = (patience(true, false), patience(false, false), patience(false, true));
        assert!(front < second_screen && second_screen < hidden);
        assert_eq!(patience(true, true), front, "the window in front is never hidden");
        assert!(hidden > Duration::from_secs(120), "a hidden page answers once a minute");
        assert!(front < WARM_START && WARM_START < COLD_START);
    }

    #[test]
    fn helps_in_small_steps_and_stops_in_the_end() {
        let steps = |failure, before| [0, 1, 2, 3, 50].map(|tries| remedy(failure, tries, before));
        use Remedy::*;
        assert_eq!(steps(Failure::Page, false), [Reload, Replace, RestartApp, Nothing, Nothing]);
        assert_eq!(steps(Failure::Silent, true), [Reload, Replace, Nothing, Nothing, Nothing]);
        assert_eq!(steps(Failure::Browser, false), [Replace, Replace, RestartApp, Nothing, Nothing]);
    }

    #[test]
    fn a_window_that_works_again_gets_all_its_chances_back() {
        let windows = Windows::new(None, Path::new("."));
        let set = |ago: u64| {
            let mut state = windows.state.lock().unwrap();
            state.tries = 2;
            state.helped = Instant::now().checked_sub(Duration::from_secs(ago));
        };
        set(5);
        windows.sign_of_life("main");
        assert_eq!(windows.state.lock().unwrap().tries, 2, "too early to tell");
        set(40);
        windows.sign_of_life("main");
        assert_eq!(windows.state.lock().unwrap().tries, 0);
    }

    #[test]
    fn a_request_to_close_is_not_a_crash() {
        assert!(asked_to_close("panicked at runner.rs:246:17:\neither event handler is re-entrant (likely), or no event handler is registered (very unlikely)"));
        assert!(!asked_to_close("panicked at main.rs:1:1:\ncalled `Option::unwrap()` on a `None` value"));
    }

    #[test]
    fn dates_are_right() {
        let now = utc_now();
        assert_eq!(now.len(), 19);
        assert!(now.as_str() > "2026-12-01 00:00:00", "{now}");
    }
}
